# Nextcloud Storage (via WebDAV)

Nextcloud is a supported remote BYOS backend for DayPlan using `WebDavStorage` with **`DAYPLAN_PERSISTENCE=immutable_revisions`**.

> [!IMPORTANT]
> Always set `DAYPLAN_PERSISTENCE=immutable_revisions` when using Nextcloud. Verified testing against **Nextcloud 35.0.4.3** proved a same-second ETag reuse / lost-update hazard on mutable `If-Match` overwrites. Do not use `DAYPLAN_PERSISTENCE=mutable` with Nextcloud.

## Why `immutable_revisions` Is Required (Same-Second ETag Reuse)

During live conditional-write verification against **Nextcloud 35.0.4.3**, rapid back-to-back updates to the same mutable file within the same second were observed to reuse the same `ETag` value (1-second ETag granularity). When a server reuses an `ETag` across distinct writes:

- Writer A reads `tasks.json` at `ETag: "abc"`.
- Writer B overwrites `tasks.json` within the same second; the server assigns the same `ETag: "abc"`.
- Writer A sends `PUT tasks.json` with `If-Match: "abc"` — the server accepts it and **silently overwrites Writer B's update** (lost update).

Because of this verified server behavior, DayPlan's `immutable_revisions` persistence strategy eliminates mutable authoritative overwrites altogether:

```text
<namespace>/
  manifest.json                  # non-authoritative hint (rebuildable from revisions/)
  revisions/
    000000000001.json            # immutable snapshot created with If-None-Match: *
    000000000002.json
  exports/                       # best-effort human-readable copies (non-authoritative)
    tasks.json
    settings.json
```

- **Commit point**: Atomic creation of `revisions/{n:012}.json` using `If-None-Match: *` (`Precondition::IfAbsent`). Existing revisions are never overwritten.
- **Integrity**: Every `RevisionEnvelope` carries `revision`, `parent_revision`, `parent_checksum`, `op_id`, `created_at_ms`, and a SHA-256 `content_checksum` covering the UTF-8 payload.
- **Non-authoritative files**: `manifest.json` is only a fast-start hint rebuildable from `revisions/`. If writing `manifest.json` or `exports/*` fails, the committed revision remains valid.

## Recommended Configuration

Create a dedicated empty directory inside Nextcloud (for example `DayPlan/`) and obtain the WebDAV base URL from Nextcloud's Files settings:

```text
https://storage.example.com/remote.php/dav/files/<nextcloud-user>/DayPlan/
```

Store a Nextcloud **app password** (never your account login password) in a protected file readable only by the DayPlan container/user (mode `0600`), for example `/etc/dayplan/secrets/nextcloud_app_password`:

```bash
DAYPLAN_STORAGE=webdav
DAYPLAN_WEBDAV_URL=https://storage.example.com/remote.php/dav/files/dayplan-svc/DayPlan/
DAYPLAN_WEBDAV_USER=dayplan-svc
DAYPLAN_WEBDAV_PASSWORD_FILE=/etc/dayplan/secrets/nextcloud_app_password

DAYPLAN_PERSISTENCE=immutable_revisions
DAYPLAN_CONSISTENCY_MODE=strict_remote
DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL=true
DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED=true
DAYPLAN_WEBDAV_ETAG_UNIQUE=not_guaranteed
DAYPLAN_WEBDAV_MUTABLE_CAS=unverified
```

> [!NOTE]
> Only set `DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED=true` after verifying `If-None-Match: *` behavior against your own Nextcloud deployment and reverse proxy.

## Dedicated Service Account & Least-Privilege Caveat

- **Use an optional dedicated service account** (e.g., `dayplan-svc`) when possible so DayPlan does not hold credentials to your personal Nextcloud account.
- **Use an app password**, generated under **Settings → Security → Devices & sessions**, so it can be revoked independently and works even when 2FA is enabled.
- **Least-privilege caveat**: Nextcloud app passwords are **account-wide**, not folder-scoped. Any app password grants full WebDAV access to every file owned by or shared with that Nextcloud account. A dedicated service account with minimal quota and no personal shares is the best way to bound blast radius.
- **Never store DayPlan secrets in Nextcloud**: Passkey credentials (`credentials.json`), app passwords, and Apple signing keys (`.p8`) must stay in local protected volumes, never inside the Nextcloud folder.

## Exports Are Read-Only Views

The files under `exports/tasks.json` and `exports/settings.json` are best-effort, human-readable exports written after a revision commits.

- They are **not authoritative**.
- **Editing `exports/tasks.json` or `exports/settings.json` in Nextcloud does not edit DayPlan.** Your changes will be ignored and overwritten on the next export.
- Do not edit or delete files inside `revisions/` manually.

## Operational Warnings

- **Same-host redundancy warning**: If DayPlan and Nextcloud run on the **same physical server or SD/SSD drive**, Nextcloud does **not** protect you from hardware failure, disk corruption, or host loss. Maintain separate off-host backups.
- **Never open a live SQLite database inside WebDAV or desktop sync folders**: Even if you experiment with external tools, never place a live SQLite database inside a Nextcloud folder or desktop-synced directory; file locking, partial uploads, and conflict copies will corrupt it.
- **HTTP `423 Locked` is normal contention**: Nextcloud uses transactional file locking (`oc_file_locks`). Temporary `423 Locked` responses are classified as contention—DayPlan reconciles safely without tripping the circuit breaker.
- **Maintenance mode (`503`)**: During Nextcloud upgrades, DayPlan enters degraded read-only mode (serving its bounded cached snapshot) and resumes writes once the circuit breaker probe succeeds after Nextcloud exits maintenance.

## Official References

- [Nextcloud Server Documentation — Accessing Files using WebDAV](https://docs.nextcloud.com/server/latest/user_manual/en/files/access_webdav.html) (verified 2027-01-01)
- [Nextcloud Server Documentation — Managing App Passwords / Devices](https://docs.nextcloud.com/server/latest/user_manual/en/session_management.html) (verified 2027-01-01)
- [Nextcloud Server Documentation — Transactional File Locking](https://docs.nextcloud.com/server/latest/admin_manual/configuration_files/files_locking_transactional.html) (verified 2027-01-01)
- [Nextcloud Developer Manual — WebDAV API](https://docs.nextcloud.com/server/latest/developer_manual/client_apis/WebDAV/index.html) (verified 2027-01-01)
