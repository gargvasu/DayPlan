# Monitoring & Health Checks

DayPlan exposes two complementary health surfaces with distinct trust boundaries: an unauthenticated liveness probe and an authenticated storage health endpoint.

## `/healthz` (Unauthenticated Liveness)

- Returns HTTP `200` with plain-text body `ok` when the HTTP server is accepting requests.
- Does **not** touch WebDAV, disclose storage status, expose versions, or check authentication.
- Used by Docker's container healthcheck via the server binary itself (the distroless image has no shell or `curl`):
  ```yaml
  healthcheck:
    test: ["CMD", "/usr/local/bin/dayplan-server", "healthcheck"]
    interval: 30s
    timeout: 5s
    retries: 3
    start_period: 10s
  ```
- External probe from the host:
  ```sh
  curl -fsS http://127.0.0.1:8080/healthz
  ```

## `GET /api/storage/health` (Authenticated Storage Health)

Requires a valid session cookie (`401 unauthorized` otherwise) and returns `Cache-Control: no-store`. Contains **no credentials, URLs, or host paths**.

Fields returned in the JSON report:

| Field | Meaning |
| --- | --- |
| `provider` | Active storage backend identifier (`local`, `webdav`, etc.) |
| `persistence_mode` | `mutable` or `immutable_revisions` |
| `consistency_mode` | `strict_remote` |
| `conditional_guarantee` | Effective guarantee status for the active persistence mode (`verified`, `advertised`, `unverified`, `not_guaranteed`) |
| `healthy` | `true` when storage is healthy and reads are not degraded |
| `read_only` | `true` when degraded or unhealthy |
| `status` | `synced`, `unavailable`, `read_only`, `auth_required`, or `quota_exceeded` |
| `circuit_state` | `closed`, `open`, or `half_open` |
| `consecutive_failures` | Count of consecutive transient/ambiguous failures |
| `retry_after_ms` | Remaining cooldown in ms when the circuit breaker is open |
| `last_read_ok_ms`, `last_write_ok_ms`, `last_sync_ok_ms` | Epoch millisecond timestamps of last successful operations |
| `local_revision`, `remote_revision` | Current known task revision |
| `pending_ops`, `oldest_pending_age_ms`, `replication_lag_ms` | Replication/queue counters (currently `0` / `null` in `strict_remote`) |
| `conflict_count` | Observed write conflicts since startup |
| `last_backup_at_ms` | Reserved metadata field (currently `null`) |
| `last_error_class` | Machine-readable class of the last error (e.g., `unauthorized`, `quota_exceeded`, `locked`, `timeout`, `conflict`) |

The frontend polls `GET /api/storage/health` every 30 seconds (and on tab visibility changes) to drive the sidebar status indicator and top warning banner.

## Circuit Breaker States

Storage operations pass through `ResilientStorage`, which isolates transient backend failures without blindly retrying mutations:

- **`closed`:** Normal operation; requests proceed to the storage backend.
- **`open`:** Entered after `failure_threshold` (default `3`) consecutive transient or ambiguous failures. Requests fail fast during the cooldown period (`initial_cooldown` default `15s`, exponential backoff with 0–25% jitter up to `max_backoff` default `300s`).
- **`half_open`:** After cooldown expires, bounded probe request(s) test backend recovery. A successful probe closes the circuit; failure re-opens it with increased backoff.

Permanent errors (`401 Unauthorized`, `507 Quota Exceeded`, conflicts, and `423 Locked`) are classified distinctly and handled without blind retries.

## Logging

- Controlled via `DAYPLAN_LOG` (default `info`; standard `tracing_subscriber::EnvFilter` directives such as `info,dayplan_server=debug`).
- ANSI color is automatically disabled when stdout is not a terminal (e.g., `docker logs`).
- **Redaction rules enforced in code:**
  - Secrets (`DAYPLAN_WEBDAV_PASSWORD_FILE` contents, Apple `.p8` key, dynamic ES256 client-secret JWTs, session tokens) are never logged or printed in `Debug` output.
  - Task titles, notes, and user content are never logged.
  - Startup logs record only non-sensitive metadata (`addr`, `origin`, `version`, `apple_configured`, `apple_enabled`, `apple_linked`).
  - **One-time setup code:** On first run only (when no passkey exists), a `warn` log prints the enrollment setup code once; it disappears once the first passkey is registered.
  - Apple auth failures log only a short machine-readable `reason` code.

## Container Resource Inspection

Check runtime health and resource footprint on the server:

```sh
docker compose ps
docker stats --no-stream dayplan
docker compose logs --tail=100 dayplan
```

Also monitor disk usage on the host volumes (`/var/lib/dayplan`, and your WebDAV/Nextcloud quota if using `DAYPLAN_STORAGE=webdav`).
