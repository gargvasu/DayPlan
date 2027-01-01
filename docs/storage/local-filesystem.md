# Local Filesystem Storage

The local filesystem provider (`LocalStorage`) stores DayPlan data directly inside a single host directory. It is supported for single-host deployments, local development, and automated integration testing.

> [!NOTE]
> `LocalStorage` is designed for **one DayPlan server process per data directory**. Do not mount the same local directory across multiple hosts or inside a desktop file-sync client (Nextcloud Desktop, Syncthing, Dropbox, iCloud Drive, etc.).

## Configuration

| Environment Variable | Default | Description |
| --- | --- | --- |
| `DAYPLAN_STORAGE` | `local` | Selects the local filesystem provider. |
| `DAYPLAN_LOCAL_DIR` | `./.dev/storage` | Root directory for DayPlan storage objects. Example production path: `/var/lib/dayplan/storage`. |
| `DAYPLAN_PERSISTENCE` | `mutable` | Either `mutable` (`tasks.json` + `settings.json` with `If-Match`) or `immutable_revisions` (append-only `revisions/{n:012}.json` with `If-None-Match`). |
| `DAYPLAN_CONSISTENCY_MODE` | `strict_remote` | Must be `strict_remote` (the active implemented mode). |

Example configuration:

```bash
DAYPLAN_STORAGE=local
DAYPLAN_LOCAL_DIR=/var/lib/dayplan/storage
DAYPLAN_PERSISTENCE=mutable
DAYPLAN_CONSISTENCY_MODE=strict_remote
```

## File Layout

With `DAYPLAN_PERSISTENCE=mutable`:

```text
/var/lib/dayplan/storage/
  manifest.json        # {"format":"dayplan","version":1}
  tasks.json           # authoritative task document
  settings.json        # authoritative settings document
```

With `DAYPLAN_PERSISTENCE=immutable_revisions`:

```text
/var/lib/dayplan/storage/
  manifest.json        # non-authoritative hint (rebuildable from revisions/)
  revisions/
    000000000001.json  # immutable snapshot created via hard-link IfAbsent
    000000000002.json
  exports/             # best-effort human-readable copies (non-authoritative)
    tasks.json
    settings.json
```

## Atomicity and Durability

- **Namespace isolation**: Every path is validated as a relative, traversal-free `StoragePath`. Any existing **symlink** along a path is rejected (`NamespaceEscape`) rather than followed.
- **Permissions (Unix)**: Directories are created with mode `0700` and files with mode `0600`.
- **Atomic replacement**: Writes go to a hidden temporary file (`.byos-tmp-*`) in the same directory and are atomically `rename(2)`d over the destination so readers see either the old or new content, never a torn file. Leftover `.byos-tmp-*` files from a crash are excluded from directory listings.
- **Durability (`fsync`)**: By default (`fsync = true`), `LocalStorage` calls `sync_all()` on the temporary file before `rename(2)`, then syncs the parent directory afterward. If a failure occurs *after* the rename, the operation is reported as `Error::Ambiguous` (visible on disk, durability uncertain).
- **Bounds**: Default maximum object size is **16 MiB** (`DEFAULT_MAX_OBJECT_SIZE`), and directory listings are capped at **10,000 entries**.
- **Disk full**: `StorageFull` I/O errors map to `Error::QuotaExceeded`, which is permanent, never retried, and does not trip the circuit breaker.

## Conditional Writes and the ABA Limitation

- **`IfAbsent` (`Precondition::IfAbsent`)**: Uses `link(2)`, which fails atomically if the destination already exists. This guarantee holds even across multiple processes sharing the filesystem. Filesystems that do not support hard links return `Error::Unsupported` rather than falling back to a weaker check.
- **`IfMatch` (`Precondition::IfMatch`) and `delete`**: Compare the current file's content hash and then rename under an **in-process mutex**. This is atomic only among tasks inside a single `dayplan-server` process—it provides **no cross-process guarantee**.
- **Content-derived ETag (ABA caveat)**: `LocalStorage` computes ETags as `"sha256-<hex>"` of the full file bytes. Because identical bytes always yield the identical ETag, an external actor modifying a file from `A → B → A` produces the same ETag as the original `A` (the ABA problem). In addition, `head` and `IfMatch` read and hash the entire file, which is fast for small planner JSON documents but unsuitable for large objects.

If you need immunity against concurrent external edits overwriting history, run `DAYPLAN_PERSISTENCE=immutable_revisions`—and never edit files inside the storage directory while DayPlan is running.

## Single-Host Limits & Backup

- **Single-host only**: No replication, distributed locking, or network failover is provided by `LocalStorage`.
- **Host ownership**: A hostile local process able to swap path components between symlink checks and `open(2)` (TOCTOU) is outside the threat model; run DayPlan under a dedicated unprivileged user account owning `/var/lib/dayplan/storage`.
- **Backups**: Stop DayPlan (or copy a consistent snapshot / use `immutable_revisions` where revision files are never mutated) and store copies off-host. Remember to back up `/var/lib/dayplan/auth` separately; see [Backup & Recovery](backup-and-recovery.md).
- **Never run on network filesystems pretending to be local**: Do not point `DAYPLAN_LOCAL_DIR` at NFS, SMB, FUSE cloud mounts, or desktop-synced folders where POSIX `rename(2)`, `link(2)`, and `fsync(2)` semantics may be degraded or silently asynchronous.
