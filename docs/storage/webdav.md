# Generic WebDAV Storage

The WebDAV provider (`WebDavStorage`) stores DayPlan objects on any standards-compliant HTTP/WebDAV server using only `GET`, `PUT`, `DELETE`, `MKCOL`, and `PROPFIND`.

For Nextcloud-specific setup and the verified same-second ETag reuse issue, see [Nextcloud Storage](nextcloud.md).

## Configuration

| Environment Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `DAYPLAN_STORAGE` | Yes | `local` | Set to `webdav`. |
| `DAYPLAN_WEBDAV_URL` | Yes | — | Base HTTPS URL of the dedicated WebDAV directory, e.g. `https://storage.example.com/dav/dayplan/`. |
| `DAYPLAN_WEBDAV_USER` | Yes | — | WebDAV username (HTTP Basic Auth). |
| `DAYPLAN_WEBDAV_PASSWORD_FILE` | Yes | — | Path to a protected file (max 4,096 bytes) containing the password/token. Never passed in env vars directly. |
| `DAYPLAN_PERSISTENCE` | No | `mutable` | `mutable` or `immutable_revisions`. Use `immutable_revisions` unless `If-Match` CAS is proven safe on your server. |
| `DAYPLAN_CONSISTENCY_MODE` | No | `strict_remote` | Only `strict_remote` is currently active. |
| `DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL` | No | `false` | If `true`, refuses to start unless required conditional guarantees are explicitly marked verified. |

### Capability Verification Flags

Because real-world WebDAV servers and reverse proxies vary widely in how they implement RFC 7232/4918 preconditions, `WebDavStorage` treats conditional guarantees as **`unverified` by default** and lets operators assert verified probe results explicitly:

| Environment Variable | Default | Allowed Values | Meaning |
| --- | --- | --- | --- |
| `DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED` | `false` | `true` / `false` | Asserts `If-None-Match: *` atomic creation passed live verification against the target server. |
| `DAYPLAN_WEBDAV_CONDITIONAL_VERIFIED` | `false` | `true` / `false` | Asserts broad conditional-write verification passed against the target server. |
| `DAYPLAN_WEBDAV_ETAG_UNIQUE` | `unverified` | `advertised`, `verified`, `unverified`, `not_guaranteed` | Whether content changes produce a unique ETag even for rapid writes within the same second. |
| `DAYPLAN_WEBDAV_MUTABLE_CAS` | `unverified` | `advertised`, `verified`, `unverified`, `not_guaranteed` | Whether `If-Match` updates enforce true atomic compare-and-swap on the server. |

When `DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL=true`:
- In **`immutable_revisions`** mode, startup requires `DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED=true`.
- In **`mutable`** mode, startup requires `DAYPLAN_WEBDAV_CONDITIONAL_VERIFIED=true`, `DAYPLAN_WEBDAV_ETAG_UNIQUE=verified`, **and** `DAYPLAN_WEBDAV_MUTABLE_CAS=verified`.

DayPlan never silently downgrades a requested guarantee.

## Transport Security & Hardening

- **Strict HTTPS**: Plain `http://` is rejected outside explicit mock/loopback test configurations. TLS certificate verification uses `rustls` with standard trust roots.
- **No redirects**: The HTTP client refuses to follow redirects so Basic Auth credentials cannot be leaked to another host.
- **Secret redaction**: The password is read from `DAYPLAN_WEBDAV_PASSWORD_FILE` (max 4,096 bytes), wrapped in a redacting `Secret` type, sent only in a sensitive `Authorization` header, and excluded from `Debug` output and logs.
- **Header hygiene**: `Accept-Encoding: identity` is always sent so reverse proxies such as Apache `mod_deflate` cannot rewrite ETags (for example appending `-gzip`).

## Bounded Reads & Listings

- **Object size limit**: Reads and writes are bounded to the configured limit (default **16 MiB**).
- **Multistatus XML limit**: `PROPFIND` XML responses are capped independently at **4 MiB** (`MAX_MULTISTATUS_BYTES`).
- **Directory listing limit**: Listings are capped at **10,000 entries** by default.

## `PROPFIND` Collection Detection & Delete Safety

- **`head`**: Always issues `PROPFIND` (`DAV:getetag`, `DAV:getcontentlength`, `DAV:resourcetype`) for exact metadata.
- **`get`**: If a server responds `405 Method Not Allowed` or `501 Not Implemented`, `WebDavStorage` follows up with `PROPFIND` to inspect `DAV:resourcetype`. Only a confirmed collection maps to `Error::IsDirectory`; other responses remain protocol or availability errors. Note that if a misconfigured server returns HTTP `200` with an HTML index page for a `GET` on a collection, callers must ensure they only `get` file paths.
- **`delete`**: Performs a preliminary `PROPFIND` to confirm the target is a file before issuing WebDAV `DELETE` (because WebDAV `DELETE` on a collection is recursive).

## Precondition & Outcome Classification

| HTTP Response / Event | `byos-storage` Outcome | Mutating Retry? |
| --- | --- | --- |
| `412 Precondition Failed` | `Error::PreconditionFailed` (definitive) | Never blind; caller reconciles |
| `423 Locked` | `Error::Locked` (definitive contention; does **not** trip breaker) | Never blind |
| `401 Unauthorized` / `403 Forbidden` | `Error::Unauthorized` / `Error::Forbidden` | Never (avoids brute-force lockouts) |
| `507 Insufficient Storage` | `Error::QuotaExceeded` (definitive permanent) | Never |
| `429 Too Many Requests` / `503 Service Unavailable` | `Error::RateLimited` / `Error::Unavailable` (definitive) | Safe reads only |
| `201 Created` on `If-Match` or `200`/`204` on `If-None-Match: *` | `Error::PreconditionNotHonored` (integrity alarm) | Never |
| Timeout, connection drop, or other `5xx` after sending a mutation | `Error::Ambiguous` | Never; caller re-reads to reconcile |

## Namespace Isolation

Always point `DAYPLAN_WEBDAV_URL` to a **dedicated, empty directory** reserved exclusively for DayPlan (for example `https://storage.example.com/dav/dayplan/`). Do not share the directory with personal files, desktop sync clients, or other DayPlan instances. Keep separate namespaces for development, staging/integration, and production.

## Official References

- [RFC 4918 — WebDAV](https://www.rfc-editor.org/rfc/rfc4918) (verified 2027-01-01)
- [RFC 9110 — HTTP Conditional Requests](https://www.rfc-editor.org/rfc/rfc9110#section-13) (verified 2027-01-01)
