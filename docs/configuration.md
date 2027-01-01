# Configuration Reference

DayPlan is configured entirely through environment variables and mounted secret files. Secrets (WebDAV password, Sign in with Apple private key) are **never** passed as inline environment variables, logged, exposed in `Debug` output, or sent to the frontend.

Invalid or missing required configuration causes `dayplan-server` to fail fast at startup with a descriptive error naming the variable (never its secret value).

> **Verification note:** Every variable and default below matches the current `dayplan-server`, `byos-storage`, and `dayplan-auth` source code.

---

## Core server & auth settings

| Variable | Required | Default | Allowed values / format | Notes |
| --- | --- | --- | --- | --- |
| `DAYPLAN_BIND` | No | `127.0.0.1:8080` *(container image sets `0.0.0.0:8080`)* | Socket address (`ip:port`) | Address and port the HTTP server listens on. Inside Docker, bind `0.0.0.0:8080` and restrict exposure on the host via `127.0.0.1:<port>:8080`. `dayplan-server healthcheck` probes `127.0.0.1:<bind_port>/healthz`. |
| `DAYPLAN_TIMEZONE` | No | `Asia/Kolkata` | Valid IANA time zone (e.g., `UTC`, `America/New_York`, `Europe/Berlin`) | Used for computing local "today" for daily rollover (`max(scheduled_date, local_today)`). The IANA tz database is bundled inside the binary because the distroless image has no system tzdata. |
| `DAYPLAN_AUTH_DIR` | No | `./.dev/auth` *(container image sets `/data/auth`)* | Writable directory path | Stores `credentials.json` (passkeys, WebAuthn user handle, optional linked Apple `(issuer, subject)`). Must be on a **local** persistent volume — never on WebDAV/Nextcloud. Directory should be mode `0700`, owned by the runtime UID/GID (`65532:65532` by default). |
| `DAYPLAN_RP_ID` | No | `localhost` | Exact hostname (no scheme, port, or path) | WebAuthn Relying Party ID. **Must equal the exact host of `DAYPLAN_ORIGIN`.** Changing this later invalidates existing passkeys for the new hostname. |
| `DAYPLAN_ORIGIN` | No | `http://localhost:8080` | Full origin (`scheme://host[:port]`, no trailing slash) | Used for WebAuthn origin verification and `Origin` header CSRF checks on mutating `/api/*` requests. **Must use `https://`** unless `DAYPLAN_RP_ID` is `localhost` or `127.0.0.1`. |
| `DAYPLAN_APPLE_CONFIG_FILE` | No | *(unset — disabled)* | Path to env-style file (e.g., `/run/secrets/apple_auth.env`) | Optional Sign in with Apple configuration file (max 8,192 bytes). If unset, missing on disk, or `APPLE_AUTH_ENABLED=false`, Sign in with Apple is disabled. See [Sign in with Apple config file](#sign-in-with-apple-config-file) below. |
| `DAYPLAN_LOG` | No | `info` | `tracing_subscriber::EnvFilter` directive (e.g., `info`, `warn`, `debug`, `dayplan_server=debug`) | Controls log verbosity. Task titles, notes, secrets, and session tokens are never logged. Color output is automatically disabled when stdout is not a TTY. |

---

## Storage backend settings

| Variable | Required | Default | Allowed values / format | Notes |
| --- | --- | --- | --- | --- |
| `DAYPLAN_STORAGE` | No | `local` | `local` \| `webdav` | Selects the storage backend. Unknown values are rejected at startup. |
| `DAYPLAN_LOCAL_DIR` | No | `./.dev/storage` *(container image sets `/data/storage`)* | Writable directory path | Used when `DAYPLAN_STORAGE=local`. Must be persistent across container restarts and writable by the runtime UID/GID. |
| `DAYPLAN_WEBDAV_URL` | When `webdav` | *(none)* | Full HTTPS URL (e.g., `https://storage.example.com/remote.php/dav/files/dayplan-svc/DayPlan/`) | Root WebDAV collection URL dedicated to DayPlan. Use a dedicated service account and isolated folder — not personal files. |
| `DAYPLAN_WEBDAV_USER` | When `webdav` | *(none)* | Non-empty username | WebDAV account username (e.g., Nextcloud service account). |
| `DAYPLAN_WEBDAV_PASSWORD_FILE` | When `webdav` | *(none)* | Path to readable secret file (max 4,096 bytes) | File containing the WebDAV app password (trailing `\n`/`\r` is trimmed). Mount read-only with mode `0600` or `0400`. Never commit to Git. |
| `DAYPLAN_PERSISTENCE` | No | `mutable` | `mutable` \| `immutable_revisions` | `mutable` overwrites objects in place using `If-Match` (requires unique ETags and atomic CAS). `immutable_revisions` writes append-only revision snapshots using `If-None-Match: *` (safer on WebDAV servers with coarse ETag granularity such as 1-second timestamp reuse). |
| `DAYPLAN_CONSISTENCY_MODE` | No | `strict_remote` | `strict_remote` \| `durable_buffered` \| `local_first` | Production uses **`strict_remote`** (primary storage is authoritative; writes are acknowledged only after persistence succeeds). `durable_buffered` and `local_first` are architectural modes accepted by config parsing for planned/future runtime phases — do not rely on them for production buffering or offline-first replication unless explicitly documented as implemented. |

---

## WebDAV conditional-write verification flags

By default, DayPlan treats third-party WebDAV servers conservatively as **unverified**. Never set these to `true` or `verified` until you have tested your exact WebDAV server version and configuration.

| Variable | Required | Default | Allowed values | Notes |
| --- | --- | --- | --- | --- |
| `DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED` | No | `false` | `true`/`1`/`yes` \| `false`/`0`/`no` | Set `true` only after verifying atomic `If-None-Match: *` conditional creation on your target WebDAV server. |
| `DAYPLAN_WEBDAV_CONDITIONAL_VERIFIED` | No | `false` | `true`/`1`/`yes` \| `false`/`0`/`no` | Set `true` only after verifying conditional `If-Match` writes on your target WebDAV server. |
| `DAYPLAN_WEBDAV_ETAG_UNIQUE` | No | `unverified` | `unverified` \| `advertised` \| `verified` \| `not_guaranteed` | Whether the server guarantees a unique ETag on every write (even within the same second). |
| `DAYPLAN_WEBDAV_MUTABLE_CAS` | No | `unverified` | `unverified` \| `advertised` \| `verified` \| `not_guaranteed` | Whether mutable compare-and-swap (`PUT` with `If-Match`) is atomic on the server. |
| `DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL` | No | `false` | `true`/`1`/`yes` \| `false`/`0`/`no` | When `true`, refuses to run against storage that lacks verified conditional-write guarantees for the active persistence mode. |

---

## Storage resilience settings

`ResilientStorage` wraps both `local` and `webdav` backends with timeouts, a circuit breaker, and bounded retries for **safe** (read/list/head/health/`create_dir`) operations. **Mutations (`put`, `delete`) are never retried blindly**; timeouts surface as ambiguous write errors so the caller can re-read and reconcile.

| Variable | Required | Default | Type / constraint | Notes |
| --- | --- | --- | --- | --- |
| `DAYPLAN_STORAGE_CONNECT_TIMEOUT_MS` | No | `2000` | Positive integer (ms, `> 0`) | Connection timeout passed to remote WebDAV HTTP client. |
| `DAYPLAN_STORAGE_REQUEST_TIMEOUT_MS` | No | `10000` | Positive integer (ms, `> 0`) | Per-attempt async request timeout. |
| `DAYPLAN_STORAGE_CB_FAILURE_THRESHOLD` | No | `3` | Positive integer (`> 0`) | Consecutive transient/ambiguous failures before the circuit breaker opens. Permanent errors (`401`, `403`, `404`, `412`, `507`) never trip the breaker. |
| `DAYPLAN_STORAGE_CB_COOLDOWN_MS` | No | `15000` | Positive integer (ms, `> 0`, `<= max_backoff`) | Initial cooldown before transitioning from `OPEN` to `HALF_OPEN` to allow a recovery probe. |
| `DAYPLAN_STORAGE_CB_MAX_BACKOFF_MS` | No | `300000` | Positive integer (ms, `>= cooldown`) | Cap for exponential backoff when repeated `HALF_OPEN` probes fail (5 minutes by default). |
| `DAYPLAN_STORAGE_MAX_ATTEMPTS` | No | `3` | Positive integer (`> 0`) | Total attempts (including the first) for safe operations only. |

**Compiled-in resilience defaults (not configurable via env vars):**

- `max_half_open_probes`: `1`
- `retry_base_delay`: `200 ms` (doubles per attempt)
- `retry_max_delay`: `2000 ms` (also caps honored `Retry-After` headers on safe retries)
- `jitter`: enabled (`0–25%` randomized addition to cooldowns and retry delays)

---

## Sign in with Apple config file

Sign in with Apple is an **optional second login method for the same single-owner account**. It never creates accounts and never matches users by email — only by the linked `(issuer, subject)` pair stored inside `DAYPLAN_AUTH_DIR/credentials.json`.

Point `DAYPLAN_APPLE_CONFIG_FILE` to a protected `KEY=VALUE` file (comments starting with `#` and optional single/double quotes are supported; max size `8192` bytes), for example `/run/secrets/apple_auth.env` mounted read-only from `/etc/dayplan/secrets/apple_auth.env`:

```ini
# /etc/dayplan/secrets/apple_auth.env (chmod 0600, owned by runtime UID/GID)
APPLE_AUTH_ENABLED=true
APPLE_TEAM_ID=ABCDE12345
APPLE_CLIENT_ID=com.example.dayplan.web
APPLE_KEY_ID=FGHIJ67890
APPLE_REDIRECT_URI=https://dayplan.example.com/api/auth/apple/callback
APPLE_PRIVATE_KEY_FILE=/run/secrets/apple_signin.p8
```

### Keys supported in `DAYPLAN_APPLE_CONFIG_FILE`

| Key | Required | Default | Notes |
| --- | --- | --- | --- |
| `APPLE_AUTH_ENABLED` | No | `false` | `true`/`1`/`yes` enables the provider; `false`/`0`/`no` or empty disables it cleanly. |
| `APPLE_TEAM_ID` | When enabled | *(none)* | 10-character Apple Developer Team ID. |
| `APPLE_CLIENT_ID` | When enabled | *(none)* | Apple Services ID (e.g., `com.example.dayplan.web`), **not** the App ID. |
| `APPLE_KEY_ID` | When enabled | *(none)* | 10-character Key ID for the Sign in with Apple `.p8` key. |
| `APPLE_REDIRECT_URI` | When enabled | *(none)* | Must be an exact HTTPS URL matching the Services ID Return URL registered in Apple Developer Portal: `https://dayplan.example.com/api/auth/apple/callback`. |
| `APPLE_PRIVATE_KEY_FILE` | When enabled | *(none)* | Path **inside the container** (e.g., `/run/secrets/apple_signin.p8`) to the PKCS#8 PEM `.p8` private key (max 8,192 bytes). |
| `APPLE_AUTH_URL` | No | `https://appleid.apple.com/auth/authorize` | Must be HTTPS without embedded credentials. Override only for testing/advanced setups. |
| `APPLE_TOKEN_URL` | No | `https://appleid.apple.com/auth/token` | Must be HTTPS without embedded credentials. |
| `APPLE_JWKS_URL` | No | `https://appleid.apple.com/auth/keys` | Must be HTTPS without embedded credentials. |

### Operational requirements for Sign in with Apple

- **Publicly reachable hostname? No — browser-reachable is required.** Your server does not need inbound connections from Apple for the `form_post` callback (the user's browser submits the POST to `APPLE_REDIRECT_URI`), so private tailnet HTTPS works if your browser can reach `https://dayplan.example.com`. However, the DayPlan server must be able to make **outbound HTTPS** calls to `appleid.apple.com` (token exchange and JWKS fetch).
- **Accurate system clock:** Generating the dynamic ES256 client-secret JWT (5-minute TTL) requires the host clock to be synchronized via NTP (dates before `2025-01-01` are rejected).
- **Secret file permissions:** Keep both `apple_auth.env` and `apple_signin.p8` at mode `0600` inside a `0700` directory, readable by the container UID/GID, mounted read-only at `/run/secrets`.
- **Passkey linking rule:** Linking and unlinking Apple auth require an active session plus fresh passkey reauthentication. DayPlan refuses to unlink Apple auth if `passkey_count == 0`.
- **Backup note:** Back up `DAYPLAN_AUTH_DIR/credentials.json` separately from `.p8` signing keys. Keeping `.p8` strictly host-local reduces blast radius; if lost, generate a new key in Apple Developer Portal under the same Team ID and Services ID, update `APPLE_KEY_ID`, and restart DayPlan. Existing `(issuer, subject)` links remain valid.

---

## See also

- [auth.md](auth.md) — Authentication contract and HTTP endpoints
- [deployment/docker-compose.md](deployment/docker-compose.md) — Example Compose configs using these variables
- [deployment/caddy.md](deployment/caddy.md) — HTTPS reverse proxy setup matching `DAYPLAN_RP_ID` / `DAYPLAN_ORIGIN`
