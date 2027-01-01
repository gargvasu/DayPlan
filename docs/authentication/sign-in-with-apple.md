# Sign in with Apple (Optional)

Sign in with Apple is an **optional, disabled-by-default** convenience sign-in method for DayPlan's single owner. Passkeys remain mandatory as the primary authentication method and are required to link or unlink an Apple Account.

For step-by-step Apple Developer Portal configuration, see [Apple Developer Setup](apple-developer-setup.md).

## Server Configuration

Enable Sign in with Apple by setting `DAYPLAN_APPLE_CONFIG_FILE` in the DayPlan server environment to point to a protected env file (for example `/run/secrets/apple_auth.env`):

```bash
DAYPLAN_APPLE_CONFIG_FILE=/run/secrets/apple_auth.env
```

If `DAYPLAN_APPLE_CONFIG_FILE` is unset, points to a nonexistent file, or has `APPLE_AUTH_ENABLED=false`, Sign in with Apple stays cleanly disabled.

### `apple_auth.env` Variables

Maximum file size: **8,192 bytes**. Comments (`#`) and blank lines are allowed.

```bash
APPLE_AUTH_ENABLED=true
APPLE_TEAM_ID=ABCDE12345
APPLE_CLIENT_ID=com.example.dayplan.web
APPLE_KEY_ID=XYZ1234567
APPLE_REDIRECT_URI=https://dayplan.example.com/api/auth/apple/callback
APPLE_PRIVATE_KEY_FILE=/run/secrets/apple_signin.p8
```

| Variable | Required | Description |
| --- | --- | --- |
| `APPLE_AUTH_ENABLED` | Yes | `true` (`1`, `yes`) to enable; `false` (`0`, `no`) to disable. |
| `APPLE_TEAM_ID` | When enabled | Your 10-character Apple Developer Team ID. |
| `APPLE_CLIENT_ID` | When enabled | Your Services ID identifier (e.g. `com.example.dayplan.web`). |
| `APPLE_KEY_ID` | When enabled | The 10-character Key ID for your Sign in with Apple `.p8` key. |
| `APPLE_REDIRECT_URI` | When enabled | Must be `https://` matching your registered Return URL exactly (e.g. `https://dayplan.example.com/api/auth/apple/callback`). |
| `APPLE_PRIVATE_KEY_FILE` | When enabled | Path to the PKCS#8 ES256 `.p8` private key file (max 8,192 bytes). |
| `APPLE_AUTH_URL` / `APPLE_TOKEN_URL` / `APPLE_JWKS_URL` | Optional | Defaults to Apple's official endpoints (`https://appleid.apple.com/auth/{authorize,token,keys}`). Must be `https://` outside explicit test configs. |

## Secure Secret Placement & Read-Only Mounts

- Keep `apple_auth.env` and `apple_signin.p8` on the host in a protected directory (e.g. `/etc/dayplan/secrets/`, mode `0700`, files mode `0600`).
- Mount them **read-only** into the container (e.g. under `/run/secrets/apple_auth.env:ro` and `/run/secrets/apple_signin.p8:ro`).
- Never place `.p8` keys or `apple_auth.env` in Git, Nextcloud, task backups, or frontend `import.meta.env`.
- Both files are read into memory at startup; `AppleSigningKey` and `AppleConfig` redact secret values in `Debug` output.

## Cryptographic & Protocol Protections

- **Dynamic ES256 client-secret JWT**: Generated in memory per token exchange with a **5-minute TTL** (`300s`), never persisted or logged. Checks system clock sanity (`>= 2025-01-01T00:00:00Z`).
- **Single-use bounded transactions**: Up to **16** concurrent transactions (`MAX_APPLE_TXS`), **5-minute TTL** (`APPLE_TX_TTL`), CSPRNG `state` and `nonce`, bound to the browser via `__Host-dayplan_apple_tx`.
- **ID token verification**: Fetches Apple's public RSA keys from JWKS (cached **1 hour**, refreshed immediately on unknown `kid` for key rotation). Verifies `RS256` signature, `iss` (`https://appleid.apple.com`), `aud` (`APPLE_CLIENT_ID`), `exp` (30s skew allowance), `iat` (60s future allowance), non-empty `sub` (<= 256 chars), constant-time `nonce`, and bounded replay cache (128 hashes).
- **No email-based auth**: Authorization matches the persisted linked **`(issuer, subject)`** pair in constant time—**never** email address (which may be a private relay address or change).
- **Discarded OAuth tokens**: Apple access and refresh tokens are discarded immediately and never stored.
- **Hardened outbound HTTP**: Uses `rustls`, TLS-only, no redirects, no proxy, 3s connect timeout, 10s request timeout, and 64 KiB max response size.

## Cross-Site `form_post` & Cookie Behavior

Apple sends authorization callbacks as a cross-site `POST application/x-www-form-urlencoded` (`response_mode=form_post`) from `https://appleid.apple.com` to `/api/auth/apple/callback`.

- **`__Host-dayplan_session`** stays **`SameSite=Lax; HttpOnly; Secure; Path=/`**. Browsers intentionally omit it on Apple's cross-site `POST`.
- **`__Host-dayplan_apple_tx`** uses **`SameSite=None; Secure; HttpOnly; Path=/; Max-Age=300`** on HTTPS so the browser sends *only* this single-use transaction-binding cookie during the callback. It is cleared immediately on completion or error.
- Because `POST /api/auth/apple/callback` bypasses `require_origin`, it enforces `state`, `nonce`, the transaction-binding cookie, and ID token verification before issuing or rotating any session.

## Account Linking & Unlinking Flow

### Linking

1. Sign in with an existing **passkey**.
2. Perform **fresh passkey reauthentication** (`POST /api/auth/reauth/start` → `finish`). This grants a single-use step-up flag valid for **`REAUTH_TTL = 5 minutes`**.
3. Follow `GET /api/auth/apple/link`, complete Apple sign-in, and return via `POST /api/auth/apple/callback`.
4. DayPlan persists `AppleIdentity { issuer, subject, email, linked_at_ms }` in `credentials.json`, revokes the previous session, and issues a fresh session cookie (redirecting to `/?auth=apple_linked`).

### Unlinking

1. Sign in and complete **fresh passkey reauthentication**.
2. Call `POST /api/auth/apple/unlink`.
3. DayPlan refuses to unlink if it would leave zero usable sign-in methods (`409 last_auth_method`). Because linking requires a passkey, at least one passkey normally remains.

## Private / Tailscale Compatibility Caveats

- Apple's redirect (`form_post`) happens inside your **browser**, so your browser only needs access to `https://dayplan.example.com`. However, your **DayPlan server** needs outbound HTTPS access to `https://appleid.apple.com` (for token exchange and JWKS).
- `APPLE_REDIRECT_URI` must use a publicly valid DNS name and trusted HTTPS certificate (e.g., Let's Encrypt / valid TLS) accepted by Safari and registered in the Apple Developer Portal. Private-only HTTP origins, self-signed certs, or unresolvable hostnames will fail Apple's Return URL validation or break `SameSite=None; Secure` cookies.

## Troubleshooting

| Symptom / Error | Likely Cause & Fix |
| --- | --- |
| Redirected with `apple_unavailable` | `APPLE_AUTH_ENABLED` is false, config file missing, or Apple Account is not yet linked to this DayPlan instance. |
| `invalid_client` / `token_exchange_rejected` | Mismatched `APPLE_CLIENT_ID` (Services ID, not App ID), wrong `APPLE_TEAM_ID`, wrong `APPLE_KEY_ID`, `.p8` mismatch, or `APPLE_REDIRECT_URI` does not match the exact registered Return URL (scheme, host, trailing slash). |
| Startup error: invalid ES256 key | `APPLE_PRIVATE_KEY_FILE` is unreadable, truncated, or not the PKCS#8 PEM `.p8` file downloaded from Apple. |
| `client_secret_error` / `system_clock_invalid` / `token_expired` | Host clock drift (e.g. missing NTP sync on boot). Ensure NTP is synced (`timedatectl status`). |
| `apple_expired` / `transaction_expired` / `unknown_or_replayed_state` | Flow took longer than 5 minutes, browser back button reused a callback, or cookies were blocked. Start a fresh sign-in. |
| `browser_binding_mismatch` | `__Host-dayplan_apple_tx` cookie was stripped or blocked (e.g. strict cross-site cookie blocking or non-HTTPS proxy stripping `Secure`/`SameSite=None`). |
| `apple_unlinked` | The Apple Account used is not the `(issuer, subject)` linked to this DayPlan owner account. |
| `apple_unreachable` | DayPlan host cannot reach `https://appleid.apple.com` (DNS, firewall, or Apple service outage). Use passkey sign-in instead. |
| Safari / iOS PWA standalone issues | Installed iOS PWAs can isolate cookie jars or open external domains in a separate view. Ensure `APPLE_REDIRECT_URI` matches the exact origin of the PWA and test linking directly in Safari before relying on standalone PWA Apple sign-in; passkeys work seamlessly in both. |
| Key rotation | Generate a new `.p8` key in Apple Developer Portal, update `APPLE_KEY_ID` and `APPLE_PRIVATE_KEY_FILE`, restart DayPlan, then revoke the old key. Linked users stay linked automatically. |

## Official References

- [Apple Developer — Sign in with Apple REST API](https://developer.apple.com/documentation/signinwithapplerestapi) (verified 2027-01-01)
- [Apple Developer — Generating a Client Secret JWT](https://developer.apple.com/documentation/signinwithapplerestapi/generate_and_validate_tokens) (verified 2027-01-01)
- [Apple Developer — Fetch Apple's Public Key (JWKS)](https://developer.apple.com/documentation/signinwithapplerestapi/fetch_apple_s_public_key_for_verifying_token_signature) (verified 2027-01-01)
