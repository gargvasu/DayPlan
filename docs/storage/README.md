# Storage Documentation (BYOS)

DayPlan uses a **bring-your-own-storage (BYOS)** architecture designed around a strict separation between compute and persistent data. The DayPlan server process holds no embedded database (no PostgreSQL, SQLite, or Redis) and keeps only a bounded, disposable in-memory snapshot for fast reads. Your authoritative planner data lives in the storage backend you choose and control.

> [!NOTE]
> DayPlan is licensed under the **PolyForm Noncommercial 1.0.0** license. External documentation references in this section were verified on **2027-01-01**.

## Separation of Compute, Data, and Credentials

DayPlan splits state into three distinct boundaries so that task data remains portable while secrets never leave the host:

1. **Application compute (`dayplan-server`)**: Stateless Rust/Axum process with a bounded in-memory snapshot (5-second read TTL) and a single serialized writer.
2. **Task & settings storage (`byos-storage`)**: Authoritative planner data (tasks, history, settings) stored as opaque bytes with `ETag`-based preconditions. `byos-storage` knows nothing about tasks or DayPlan domain types.
3. **Authentication & secret storage (`DAYPLAN_AUTH_DIR` / secret files)**: Passkey credentials (`credentials.json`), WebDAV app passwords, and optional Sign in with Apple signing keys (`.p8`). These live on protected local host volumes (`0700` directories, `0600` files) and are **never** stored in WebDAV, Nextcloud, or task exports.

## Storage Provider Support Matrix

| Provider | Status | Persistence Mode | Notes |
| --- | --- | --- | --- |
| **Local filesystem** | **Supported** | `mutable` or `immutable_revisions` | Atomic temp-file write, `fsync`, and rename; single-host only. Content-derived ETags have an ABA caveat under external concurrent writers. |
| **WebDAV (generic)** | **Supported** | `mutable` or `immutable_revisions` | Strict HTTPS, bounded responses, `PROPFIND` collection detection, conditional writes (`If-Match` / `If-None-Match`). Conditional guarantees must be verified against the real server. |
| **Nextcloud (via WebDAV)** | **Supported** | `immutable_revisions` (required) | Uses append-only `revisions/{n:012}.json` with `If-None-Match: *`. Verified Nextcloud `35.0.4.3` same-second ETag reuse breaks mutable `If-Match` overwrites. |
| **SQLite** | Planned / Not supported yet | — | Reserved for future `local_first` architecture (Phase 5). Never open a live SQLite database inside WebDAV or desktop sync folders. |
| **S3-compatible (MinIO / R2)** | Planned / Not supported yet | — | Not implemented. |
| **SFTP** | Planned / Not supported yet | — | Not implemented. |
| **SMB / NFS** | Planned / Not supported yet | — | Not implemented. |
| **PostgreSQL / MySQL** | Planned / Not supported yet | — | Not planned for single-owner BYOS design. |
| **Google Drive / OneDrive / Dropbox** | Planned / Not supported yet | — | Not implemented. |

## Provider Selection & Outage Architecture

All configured backends are wrapped in `ResilientStorage<S>`, which enforces timeouts, safe read retries, a per-provider circuit breaker, and explicit error classification. During a remote outage in `strict_remote` mode, DayPlan stays alive, serves cached reads in read-only degraded mode, and rejects mutations cleanly rather than silently acknowledging unpersisted writes.

```mermaid
flowchart LR
    Client["Browser / PWA"] --> Server["dayplan-server (Axum)"]
    Server --> AuthVol["Local Auth Volume (/var/lib/dayplan/auth)\ncredentials.json (0600)"]
    Server --> Secrets["Protected Secret Files (/etc/dayplan/secrets)\nWebDAV password, optional .p8"]
    Server --> Cache["Bounded In-Memory Snapshot\n(read-only fallback during outages)"]
    Server --> Resilient["ResilientStorage<S>\nTimeouts + Circuit Breaker"]

    Resilient --> Local["LocalStorage\n(single-host filesystem)"]
    Resilient --> WebDAV["WebDavStorage\n(HTTPS + ETag / PROPFIND)"]
    WebDAV --> Nextcloud["Nextcloud WebDAV\n(immutable_revisions)"]

    subgraph Health["Health Surfaces"]
        Liveness["GET /healthz (public liveness)"]
        StorageHealth["GET /api/storage/health (authenticated)"]
    end
    Resilient --> StorageHealth
```

## Guides in This Section

- [Local Filesystem Storage](local-filesystem.md) — configuration, atomic write/rename, durability, backup, ABA caveat, and single-host limits.
- [Generic WebDAV Storage](webdav.md) — HTTPS enforcement, bounded reads, `PROPFIND` checks, capability verification flags, and namespace isolation.
- [Nextcloud Storage](nextcloud.md) — app passwords, dedicated directory/account, least-privilege caveats, same-second ETag reuse, `immutable_revisions`, and exports.
- [Consistency, Persistence Modes & Resilience](consistency.md) — `strict_remote` vs planned modes, `mutable` vs `immutable_revisions`, circuit breaker, error classes, and health API.
- [Backup & Recovery](backup-and-recovery.md) — backing up task data and the local auth volume, restore procedures, stale-snapshot rollback risks, and signing-key loss.

## Official References

- [Nextcloud Server Documentation — Accessing Files using WebDAV](https://docs.nextcloud.com/server/latest/user_manual/en/files/access_webdav.html) (verified 2027-01-01)
- [RFC 4918 — HTTP Extensions for Web Distributed Authoring and Versioning (WebDAV)](https://www.rfc-editor.org/rfc/rfc4918) (verified 2027-01-01)
- [RFC 9110 — HTTP Semantics (Conditional Requests, ETags)](https://www.rfc-editor.org/rfc/rfc9110#section-13) (verified 2027-01-01)
