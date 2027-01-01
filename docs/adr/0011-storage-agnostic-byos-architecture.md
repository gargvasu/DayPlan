# ADR-0011: Storage-agnostic BYOS architecture, roles and consistency modes

Status: accepted · Date: 2027-01-01 · Supersedes Nextcloud-only assumptions in ADR-0002

**Context.** DayPlan originally assumed Nextcloud WebDAV would always be the authoritative store with no
database. The owner wants a genuinely storage-agnostic foundation (*compute anywhere, store anywhere, own
your data*) reusable across future personal productivity apps (`BYOSKit` candidate), treating Nextcloud as
one WebDAV-compatible provider rather than a hard dependency.

**Decision.**
- **Four layers with one-way boundaries:**
  1. Application domain (`dayplan-core`): pure rules, no storage/DB/path/auth deps.
  2. Application repository (`TaskService` in `dayplan-server`): serialization, revisions, conflict policy,
     schema evolution.
  3. BYOS runtime (`byos-storage`): provider selection (`AnyStorage`), capability validation, resilience,
     health reporting, future journal/replication/migration.
  4. Providers (`LocalStorage`, `WebDavStorage`, future SQLite/S3/SFTP/Postgres): opaque bytes/records and
     provider auth only; zero DayPlan logic.
- **Capabilities vs verified guarantees:** `Capabilities` declares `atomic_replace`, `conditional_create`,
  `conditional_update`, `conditional_guarantee` (`Advertised` / `Verified` / `Unverified`), `transactional`,
  `concurrent_writers`, `range_reads`, `versioning`, `streaming`, `durable_writes`, `ambiguous_outcomes`,
  and `max_object_size`. `Capabilities::validate_for_mode` fails fast at startup and never silently downgrades.
- **Logical roles:** `Primary`, `Cache`, `Journal`, `Replica`, `Backup`, `Export` (`StorageRole`). One
  provider may fill multiple roles.
- **Explicit consistency modes (`ConsistencyMode`):**
  - `strict_remote` (active): primary is authoritative; ack only after primary persistence; cached reads may
    serve during outages marked `read_only`; writes fail safely.
  - `durable_buffered` (Phase 4): remote remains authoritative; local durable journal buffers mutations
    across outages with explicit sync/conflict state (rejected at startup until Phase 4 exists).
  - `local_first` (Phase 5): local durable storage (e.g. SQLite) is authoritative; remote gets async
    replicas/backups (rejected at startup until Phase 5 exists).
- **Extraction boundary:** `byos-storage` stays zero-workspace-dep so extracting `BYOSKit` later requires no
  domain surgery; do not extract prematurely.
- **Production namespace:** Nextcloud WebDAV targets `/remote.php/dav/files/<user>/DayPlan/` (synced to
  e.g. `<nextcloud-sync-dir>/DayPlan/`), not `AppStorage/DayPlan`. If both services share one host, they share its failure domain
  failure domain, so replication between them is **not** independent hardware redundancy.

**Consequences.** Adding SQLite, S3, SFTP or Postgres touches only `byos-storage` and configuration, not
`dayplan-core` or planner handlers. Mode changes and provider switches require explicit migration, never
automatic failover or split-brain writes.
