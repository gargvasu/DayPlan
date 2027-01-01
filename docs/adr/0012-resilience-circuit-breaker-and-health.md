# ADR-0012: Provider-independent resilience, circuit breaker and health separation

Status: accepted · Date: 2027-01-01 · Refines ADR-0003 and ADR-0010

**Context.** Remote storage (Nextcloud WebDAV, future S3/SFTP/cloud providers) experiences transient outages,
maintenance windows, DNS blips, rate limits and timeouts. Retrying mutations blindly risks duplicate or
clobbered writes, and tying process liveness to remote storage causes unnecessary restart loops.

**Decision.**
- **Provider-independent wrapper (`ResilientStorage<S>`):** wraps any `Storage` with a scoped
  `CircuitBreaker`, async `tokio::time::timeout`, bounded safe retries, and health snapshots.
- **Circuit breaker states:** `CLOSED` → `OPEN` → `HALF_OPEN` → `CLOSED`.
  - Defaults: `connect_timeout = 2s`, `request_timeout = 10s`, `failure_threshold = 3`,
    `initial_cooldown = 15s`, `max_backoff = 5m`, exponential backoff + 0–25% jitter,
    `max_half_open_probes = 1`, `max_attempts = 3`.
  - RAII `ProbeGuard` decrements the active-probe count even on task cancellation so `HALF_OPEN` cannot wedge.
  - Permanent errors (`401`, `403`, `404`, `412`, `507` quota, config, validation) never open the breaker and
    are never retried. From `HALF_OPEN`, a definitive response closes the breaker so callers see the real
    error instead of `CircuitOpen`.
  - `Retry-After` is honoured within the retry/backoff caps.
- **Mutation safety:** `put` and `delete` are **never** retried inside `ResilientStorage`. Timeouts map to
  `Error::Ambiguous` and count toward the breaker; `TaskService` re-reads and reconciles idempotently.
  `WebDavConfig.max_attempts` is set to `1` when wrapped so retries do not multiply.
- **Error classification (`ErrorClass`):** maps failures to stable, secret-free labels (`timeout`,
  `dns_failure`, `connection_failed`, `maintenance`, `server_error`, `rate_limited`, `unauthorized`,
  `forbidden`, `quota_exceeded`, `conflict`, `ambiguous`, `circuit_open`, etc.). HTTP `507` maps to
  `Error::QuotaExceeded`. Storage `401` maps to API `503 storage_auth_required` (not HTTP `401`) so the
  owner's passkey session is not logged out by a revoked storage app password.
- **Liveness vs storage health:** `/healthz` remains pure process liveness (never touches storage).
  Authenticated `GET /api/storage/health` reports provider, consistency mode, conditional-write guarantee
  status, circuit state, timestamps, revisions, conflict count, degraded read-only flag and last error class.
- **Degraded reads in `strict_remote`:** if a cached snapshot exists and a refresh hits an outage, reads
  continue serving the snapshot with `read_only: true` and `status: "read_only"`. Writes always fail safely.

**Consequences.** Remote outages degrade gracefully without Docker restart loops, retry storms or silent
fallback to local storage.
