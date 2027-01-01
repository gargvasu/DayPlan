# ADR-0002: Nextcloud WebDAV is the authoritative store behind `byos-storage`

Status: accepted · Date: 2027-01-01

**Context.** The owner already runs Nextcloud (backups, versioning, access). No database is allowed.

**Decision.** Application data lives in `AppStorage/DayPlan/` of a dedicated Nextcloud service account, accessed
with an app password by the backend only. `byos-storage` exposes a small provider contract; providers: local
filesystem (development, tests, integration) and Nextcloud WebDAV (production). The WebDAV client uses only
`GET/PUT/HEAD/MKCOL` over rustls — no `PROPFIND`, so no XML parsing. Credentials for the app itself (passkeys,
sessions) are *not* stored in Nextcloud.

**Alternatives rejected.** SQLite/Postgres (forbidden, extra moving part); local-only JSON (loses Nextcloud's
backup/versioning); WebDAV LOCK (poor support, distributed locking is out of scope).

**Consequences.** Latency and availability depend on Nextcloud, so the snapshot is disposable and failures are
explicit. Nextcloud's conditional-write behaviour is **unverified** until tested in an approved isolated namespace;
until then only mock/local-FS behaviour is claimed (see architecture §11).
