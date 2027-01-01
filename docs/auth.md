# Authentication (M3)

Decision record: ADR-0005. This file is the operational contract.

## Model

Single owner, passkeys only (`webauthn-rs`, no OpenSSL). The credential file (`credentials.json`: passkeys plus the
WebAuthn user handle) lives in `DAYPLAN_AUTH_DIR` (default `./.dev/auth`), a local volume that is never Nextcloud.
It is mode 0600 (directory 0700) and replaced atomically (temp file, fsync, rename, fsync dir). A corrupt or
unreadable file stops the server instead of reopening enrollment. Sessions are in memory only (a restart signs the
owner out): random 256-bit tokens, only SHA-256 hashes stored, 12 h sliding idle expiry, 30 d absolute, at most 32.
Pending ceremonies: at most 16, 5 min TTL, single use.

## First enrollment and the setup code

If no passkey exists at start, a one-time code (`XXXXX-XXXXX`, unambiguous alphabet) is generated and **logged once
at `warn` level**. Trade-off: anyone who can read the server log during the enrollment window can enroll; the
window closes as soon as the first passkey is registered. The code is compared in constant time; 10 wrong attempts
lock enrollment (HTTP 429) for 15 minutes or until restart. After the first passkey is registered the code is gone and
enrollment requires an authenticated session (adds another passkey; re-verification is not required in the MVP).

## Recovery

With host access: delete `DAYPLAN_AUTH_DIR/credentials.json` and restart. Enrollment reopens with a new setup code in
the log. There is no remote recovery and no bypass.

## HTTP contract (`/api/auth`, all errors `{"error":{"code","message"}}`)

| Request | Success | Failures |
| --- | --- | --- |
| `GET /status` | 200 `{"state":"setup_required"\|"login_required"\|"authenticated"}` | |
| `POST /register/start` `{"setup_code"?}` | 200 `{"token","options"}` (`{"publicKey":...}`) | 403 `invalid_setup_code`, 403 `enrollment_closed` (passkey exists, no session), 429 `too_many_attempts`, 409 `cannot_add` |
| `POST /register/finish` `{"token","credential"}` | 200 `{"state":"authenticated"}` + cookie | 400 `unknown_ceremony`, 401 `login_failed` (bad attestation) |
| `POST /login/start` `{}` | 200 `{"token","options"}` | 409 `setup_required` |
| `POST /login/finish` `{"token","credential"}` | 200 `{"state":"authenticated"}` + cookie | 401 `login_failed` (always generic) |
| `POST /logout` | 204 + clearing cookie (idempotent) | |

Every other `/api/*` route requires a valid session (401 `unauthorized`). Every non-GET/HEAD `/api` request must send
an `Origin` header equal to `DAYPLAN_ORIGIN` (403 `origin_not_allowed`). Cookie: `__Host-dayplan_session`
(`Secure; HttpOnly; SameSite=Lax; Path=/`) on https origins; `dayplan_session` without `Secure` only when the RP ID is
`localhost`/`127.0.0.1`. Completing registration or login issues a fresh session (a presented old one is revoked).

## Configuration

`DAYPLAN_BIND` (127.0.0.1:8080), `DAYPLAN_STORAGE` (`local`|`webdav`), `DAYPLAN_LOCAL_DIR` (./.dev/storage),
`DAYPLAN_WEBDAV_URL`, `DAYPLAN_WEBDAV_USER`, `DAYPLAN_WEBDAV_PASSWORD_FILE` (secret read from a file, never logged),
`DAYPLAN_TIMEZONE` (Asia/Kolkata), `DAYPLAN_AUTH_DIR` (./.dev/auth), `DAYPLAN_RP_ID` (localhost; must equal the
origin host exactly), `DAYPLAN_ORIGIN` (http://localhost:8080; https required unless RP ID is loopback),
`DAYPLAN_LOG`, `DAYPLAN_APPLE_CONFIG_FILE` (optional path to `/run/secrets/apple_auth.env`; unset = disabled).

## Sign in with Apple (Pi-only secret storage)

- Optional second login method for the **same single-user account**; disabled by default.
- Never creates accounts and never authorizes/links by email. Matches the linked `(issuer, subject)` pair
  stored in `DAYPLAN_AUTH_DIR/credentials.json` (never in Nextcloud, revisions, exports, or browser storage).
- Linking and unlinking require an active session **plus** fresh passkey reauthentication
  (`POST /api/auth/reauth/start` + `finish`, 5-min window, single-use step-up). Unlinking refuses to remove
  the last usable auth method (`passkey_count == 0`).
- **Host-only secrets:** `/etc/dayplan/secrets/apple_signin.p8` and
  `/etc/dayplan/secrets/apple_auth.env` (dir `0700`, files `0600`, owned by runtime uid/gid),
  mounted read-only at `/run/secrets/`. Excluded from Git, `.dockerignore`, Docker builds, frontend bundles,
  and `make prod-backup` (`tar` archives `storage auth` only — passkeys and linked `(issuer, subject)`
  metadata are backed up, **not** the Apple `.p8` signing key).
- **Durability trade-off & recovery:** because the signing key lives only on the Pi without automatic
  off-device copies, losing the Pi NVMe requires generating a replacement key in Apple Developer Portal
  (same Team ID / Services ID), installing it into `/etc/dayplan/secrets/apple_signin.p8`
  with the new `APPLE_KEY_ID`, and restarting `dayplan-prod-app`. Existing linked `(issuer, subject)`
  associations stay valid across key rotation.
- **Cross-site `form_post` callback:** `POST /api/auth/apple/callback` bypasses only `require_origin` (every
  other mutating `/api/*` route keeps exact `Origin` validation). It independently validates single-use
  CSPRNG `state`, `nonce`, short-lived HttpOnly binding cookie (`__Host-dayplan_apple_tx`,
  `SameSite=None; Secure` on HTTPS), RS256 signature against cached/rotating Apple JWKS, `iss`, `aud`,
  `exp`, `iat`, `sub`, and replay cache. Session cookie stays `SameSite=Lax; HttpOnly; Secure; Path=/`.
- **Dynamic client secret:** ES256 JWT (5-min TTL) generated dynamically in memory per token exchange; never
  persisted, logged, or returned to the frontend. Requires accurate server clock (`>= 2025-01-01`).
