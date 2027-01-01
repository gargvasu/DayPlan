# Consistency, Persistence Modes & Resilience

DayPlan makes durability and consistency explicit. It never silently downgrades a write guarantee or pretends an unpersisted mutation succeeded.

## Consistency Modes (`DAYPLAN_CONSISTENCY_MODE`)

| Mode | Status | Behavior |
| --- | --- | --- |
| `strict_remote` | **Implemented & active (default)** | The configured primary storage is authoritative. Mutations are acknowledged **only** after primary persistence succeeds. If the primary is unreachable, writes fail cleanly and reads fall back to the bounded cached snapshot (read-only degraded mode). |
| `durable_buffered` | Planned (not enabled yet) | Remote primary remains authoritative; mutations would buffer durably in a local operation journal during outages and reconcile later. Rejected explicitly at startup until Phase 4 journal runtime is implemented. |
| `local_first` | Planned (not enabled yet) | Local durable storage (SQLite) would be authoritative, with remote targets receiving asynchronous replicas/backups. Rejected explicitly at startup until Phase 5 local-first runtime is implemented. |

## Persistence Modes (`DAYPLAN_PERSISTENCE`)

| Mode | Precondition Required | Best Fit |
| --- | --- | --- |
| `mutable` | Atomic `If-Match` CAS + unique per-write ETags (`version_token_unique_per_write`) | `LocalStorage` (single-host) or WebDAV servers with proven unique ETags and atomic CAS. |
| `immutable_revisions` | Atomic `If-None-Match: *` creation (`conditional_create`) only | **Nextcloud** and any WebDAV server where ETag granularity may be 1 second or mutable CAS is unverified. |

In `immutable_revisions` mode:
- Commits are append-only `revisions/{n:012}.json` envelopes linked by `parent_revision` and SHA-256 `parent_checksum` / `content_checksum`.
- `manifest.json` is an advisory hint only; `exports/*` are best-effort read-only exports.
- On `Ambiguous`, `412 Precondition Failed`, or `423 Locked`, `RevisionStore` re-reads `revisions/{n:012}.json` and reconciles using `op_id` and `content_checksum` rather than blindly overwriting.

## Resilience Wrapper (`ResilientStorage<S>`)

Every storage provider is wrapped in `ResilientStorage<S>` with a thread-safe per-provider circuit breaker (`CLOSED` → `OPEN` → `HALF_OPEN` → `CLOSED`).

### Default Settings & Tuning

| Environment Variable | Default | Description |
| --- | --- | --- |
| `DAYPLAN_STORAGE_CONNECT_TIMEOUT_MS` | `2000` (2s) | Remote TCP/TLS connection establishment timeout. |
| `DAYPLAN_STORAGE_REQUEST_TIMEOUT_MS` | `10000` (10s) | Per-attempt request timeout (body included). |
| `DAYPLAN_STORAGE_CB_FAILURE_THRESHOLD` | `3` | Consecutive transient/ambiguous failures before opening the circuit. |
| `DAYPLAN_STORAGE_CB_COOLDOWN_MS` | `15000` (15s) | Initial cooldown before transitioning from `OPEN` to `HALF_OPEN`. |
| `DAYPLAN_STORAGE_CB_MAX_BACKOFF_MS` | `300000` (5m) | Cap on exponential backoff cooldown across repeated failed probes. |
| `DAYPLAN_STORAGE_MAX_ATTEMPTS` | `3` | Attempts for safe operations (`get`, `head`, `list`, `create_dir`, `health_check`), including the first. |

Additional built-in defaults in `ResilienceConfig`:
- **Half-open probes**: `1` concurrent probe allowed (`max_half_open_probes = 1`), protected by an RAII guard so cancelled requests release the slot.
- **Jitter**: Bounded randomized jitter (`0–25%`) applied to cooldowns and retry delays to avoid synchronized retry storms.
- **Safe retry backoff**: Base delay `200 ms`, capped at `2 s` (also caps honored `Retry-After` headers).
- **Mutations are never retried blindly**: `ResilientStorage<S>` **never** retries `put` or `delete`. Timeouts or dropped connections on mutations return `Error::Ambiguous` so callers re-read before deciding.

### Error Classification & Circuit Breaker Rules

| Error / HTTP Status | `ErrorClass` | Trips Circuit Breaker? | Retried by Wrapper? |
| --- | --- | --- | --- |
| Timeout / connection drop (mutation) | `ambiguous` | Yes | Never |
| Timeout / DNS / connection error (read) | `timeout` / `dns_failure` / `connection_failed` | Yes | Safe reads only |
| `503` / Maintenance mode | `maintenance` | Yes | Safe reads only |
| `429 Too Many Requests` | `rate_limited` | Yes | Safe reads only |
| Other `5xx` (read) | `server_error` | Yes | Safe reads only |
| `423 Locked` (WebDAV contention) | `locked` | **No** | No (handled by revision reconciliation) |
| `412 Precondition Failed` | `conflict` | **No** | No |
| `507 Insufficient Storage` / Disk full | `quota_exceeded` | **No** | Never |
| `401 Unauthorized` / `403 Forbidden` | `unauthorized` / `forbidden` | **No** | Never |
| `404 Not Found` | `not_found` | **No** | Never |
| Protocol / `PreconditionNotHonored` | `protocol` | **No** | Never |
| Circuit currently `OPEN` | `circuit_open` | Fast-fail | Never |

When a `HALF_OPEN` probe succeeds—or receives a definitive non-availability response such as `404` or `412`—the breaker closes immediately and resets its failure counter.

## Degraded Read-Only Behavior During Outages

When the remote primary becomes unavailable or the circuit breaker opens:
- The server process remains up and serves `/healthz` as healthy (pure process liveness).
- Reads (`GET /api/plan`, `GET /api/history`, `GET /api/settings`) fall back to the bounded in-memory snapshot if available, reporting degraded read status (`read_only: true`).
- Writes fail explicitly with an error rather than buffering silently in RAM or returning false success.

## Health Endpoints

### `GET /healthz` (Public)

Pure process liveness probe for container orchestrators and reverse proxies. It performs **no** remote storage requests, reveals no configuration or status details, and stays `200 OK` even during a remote storage outage.

### `GET /api/storage/health` (Authenticated)

Requires a valid session cookie and returns a sanitized `StorageHealthReport` containing zero credentials, URLs, or filesystem paths:

```json
{
  "provider": "webdav",
  "persistence_mode": "immutable_revisions",
  "consistency_mode": "strict_remote",
  "conditional_guarantee": "verified",
  "healthy": true,
  "read_only": false,
  "status": "healthy",
  "circuit_state": "closed",
  "consecutive_failures": 0,
  "retry_after_ms": null,
  "last_read_ok_ms": 1798788000000,
  "last_write_ok_ms": 1798787950000,
  "last_sync_ok_ms": 1798787950000,
  "local_revision": 42,
  "remote_revision": 42,
  "pending_ops": 0,
  "oldest_pending_age_ms": null,
  "replication_lag_ms": 0,
  "conflict_count": 0,
  "last_backup_at_ms": null,
  "last_error_class": null
}
```
