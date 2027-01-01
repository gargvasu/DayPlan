# Phase 4 Design — Durable Buffered Writes (`durable_buffered`)

Status: design only (not enabled in production; rejected by `Capabilities::validate_for_mode`).

## Goal

Keep DayPlan writable during temporary remote outages (e.g., Nextcloud maintenance, restart, brief network
loss) while keeping the remote primary (WebDAV / S3 / etc.) authoritative for remotely committed state, with
zero silent overwrites and full crash/restart durability.

## Assumptions & Explicit Trade-offs

- **Single writer** (one DayPlan server process per local journal file); external writers (Nextcloud desktop
  client, manual edits) may still modify remote `tasks.json`.
- **Not globally strongly consistent** while disconnected: locally accepted mutations are explicitly labelled
  `pending` / *"Saved locally — sync pending"*, distinct from remotely committed `synced`.
- **Never claim exactly-once delivery** across independent storage systems: replay relies on stable
  operation IDs, idempotent `dayplan-core::Command` semantics, remote ETag + application `revision`, and
  content checksums.

## Local Store Layout (SQLite, NOT inside Nextcloud sync dir)

Path: `/data/journal/dayplan-journal.db` (separate protected local volume, mode `0700` dir / `0600` file).
**Never** place an active SQLite database inside a Nextcloud-synchronized directory or on SMB/NFS/WebDAV.

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;

CREATE TABLE meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
); -- remote_etag, remote_revision, remote_sha256, schema_version

CREATE TABLE materialized_state (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  local_revision INTEGER NOT NULL,
  tasks_json BLOB NOT NULL,
  tasks_sha256 TEXT NOT NULL,
  updated_at_ms INTEGER NOT NULL
);

CREATE TABLE pending_ops (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  op_id TEXT NOT NULL UNIQUE,          -- client/server stable UUID/token
  base_remote_revision INTEGER,        -- revision when accepted
  base_remote_etag TEXT,
  command_json BLOB NOT NULL,          -- serialized dayplan_core::Command
  command_sha256 TEXT NOT NULL,
  created_at_ms INTEGER NOT NULL,
  attempt_count INTEGER NOT NULL DEFAULT 0,
  next_retry_at_ms INTEGER NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('pending','in_flight','acked','conflict','failed')),
  last_error_class TEXT,
  last_error_at_ms INTEGER,
  acked_at_ms INTEGER
);

CREATE TABLE conflicts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  op_id TEXT,
  detected_at_ms INTEGER NOT NULL,
  local_revision INTEGER NOT NULL,
  remote_revision INTEGER,
  remote_etag TEXT,
  local_snapshot BLOB NOT NULL,
  remote_snapshot BLOB NOT NULL,
  resolved_at_ms INTEGER
);
```

## Crash-Atomic Write Path

Inside **one SQLite transaction**:
1. Enforce bounded queue cap (e.g. `max_pending_ops = 1000`, `max_journal_bytes = 32 MiB`). If full, reject
   new writes with `503 journal_full` (backpressure).
2. Read `materialized_state`, clone `Document`, apply `dayplan_core::Command`.
3. Update `materialized_state` (`local_revision`, `tasks_json`, `tasks_sha256`).
4. Insert row into `pending_ops` (`status = 'pending'`).
5. `COMMIT`. Acknowledge HTTP request as `202 Accepted` (or `200 OK` with `sync_state: "pending"`).

Because state and journal row commit in one SQLite transaction, they can never diverge after a crash or
container restart.

## Reconciliation & Replay Worker

Single in-process async task woken by mutations or a bounded timer (respects `CircuitBreaker`):

1. **Fetch remote** `tasks.json` + ETag (`GET`) and compare `(remote_etag, remote_revision, sha256)` with
   `meta`.
2. **Case A — remote unchanged since `base_remote_etag`:**
   - Apply oldest `pending_ops` in `seq` order to the remote snapshot copy (idempotent commands).
   - Mark row `in_flight`, then `PUT` with `Precondition::IfMatch(remote_etag)`.
   - On `200/201/204`: update `meta` (`remote_etag`, `remote_revision`, `remote_sha256`) and mark op `acked`.
   - On `412 PreconditionFailed`: transition back to `pending`, re-fetch remote (Case B).
   - On `Ambiguous`: do **not** blind-retry; re-read remote, compare `op_id`/command effect against remote
     state (for `Create`, check task ID & content; for `Delete`, check absence; for `Edit`/`Complete`/
     `Reschedule`/`Reorder`, check target state). If matched, mark `acked`; else keep `pending` and retry
     within bounds.
3. **Case B — remote changed externally (desktop client / manual edit):**
   - Attempt deterministic command replay only when safe (disjoint task IDs, no conflicting edit/delete on
     same task since `base_remote_revision`).
   - Otherwise record both snapshots in `conflicts`, set op `status = 'conflict'`, expose `conflict_count > 0`
     in `GET /api/storage/health`, and surface `"Conflict requires attention"` in the UI. **Never** overwrite
     remote unconditionally or discard local changes.

## Compaction & Observability

- Compact `acked` rows older than 7 days (or beyond newest 200 acked rows) during idle flush.
- Populate `StorageHealthReport` fields already wired in Phase 2: `pending_ops`, `oldest_pending_age_ms`,
  `local_revision`, `remote_revision`, `conflict_count`, `status: "pending" | "syncing" | "conflict"`.
- Exports/backups of the SQLite DB use `VACUUM INTO` or the Online Backup API — never raw file copy of a
  live WAL DB.

## Validation Gates Before Enabling in Production

1. Kill -9 / container restart between local commit and remote push preserves op + materialized state.
2. Simulated remote outage (503 / circuit open) accepts writes, transitions to `pending`, and drains cleanly
   on recovery with `IfMatch`.
3. Simulated ambiguous PUT (timeout after server applied write) reconciles without duplication.
4. Simulated external edit on the same task records a conflict without data loss.
5. Journal full applies backpressure without corrupting state.
