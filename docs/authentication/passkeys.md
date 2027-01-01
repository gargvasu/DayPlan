# Passkeys (WebAuthn)

Passkeys are DayPlan's primary and required authentication mechanism, implemented exclusively via [`webauthn-rs`](https://docs.rs/webauthn-rs) with **user verification required**. DayPlan never implements custom authentication cryptography and contains no password fallback or debug backdoor.

## RP ID, Origin, and HTTPS Rules

DayPlan validates `DAYPLAN_RP_ID` and `DAYPLAN_ORIGIN` strictly at startup:

- **`DAYPLAN_RP_ID` must equal the exact host of `DAYPLAN_ORIGIN`** (never a parent domain). For example:
  ```bash
  DAYPLAN_RP_ID=dayplan.example.com
  DAYPLAN_ORIGIN=https://dayplan.example.com
  ```
- **HTTPS is mandatory** for every non-loopback origin.
- **No path, query, fragment, or embedded credentials** are allowed in `DAYPLAN_ORIGIN` (must be `scheme://host[:port]` only).
- **Localhost exception**: Plain `http://` is accepted **only** when `DAYPLAN_RP_ID` is `localhost` or `127.0.0.1` (for example `http://localhost:8080`). On HTTP loopback, cookies omit `Secure` and the `__Host-` prefix.

> [!IMPORTANT]
> **Hostname migration impact:** WebAuthn passkeys are cryptographically bound to `DAYPLAN_RP_ID`. Changing your domain or hostname (for example from `old.example.com` to `dayplan.example.com`) invalidates existing passkeys for the new origin. Plan hostname migrations carefully and keep a migration window or re-enroll passkeys under the new origin (see [Authentication Recovery](recovery.md)).

## Credential Storage (`DAYPLAN_AUTH_DIR`)

Enrolled passkeys are saved in `credentials.json` inside `DAYPLAN_AUTH_DIR` (default `./.dev/auth`; example production path `/var/lib/dayplan/auth`):

- Directory permissions are set to `0700` and `credentials.json` to `0600` (Unix).
- Writes are atomic: temp file (`0600`), `fsync`, `rename`, and parent directory `fsync`.
- Maximum file size is **1 MiB**; maximum enrolled passkeys is **16** (`MAX_PASSKEYS`).
- **Fail-closed startup**: If `credentials.json` exists but is unreadable, corrupt, or has an unsupported version, startup **fails with an error** rather than silently reopening enrollment.
- **Never store `credentials.json` in Nextcloud** or mix auth directories between dev, integration, and production.

## First-Run Bootstrap Setup Code

When `credentials.json` does not exist (zero credentials enrolled), DayPlan enters `setup_required` state and generates a one-time bootstrap setup code:

- **Format**: `XXXXX-XXXXX` using a 32-character unambiguous alphabet (`ABCDEFGHJKLMNPQRSTUVWXYZ23456789`, omitting `0`, `1`, `I`, `O`). Matching is case- and separator-insensitive and uses constant-time comparison.
- **Delivery**: Printed **once** in the server startup logs. Anyone who can read the startup logs while enrollment is open could enroll the first passkey, so treat startup logs with appropriate access control.
- **Rate limiting / lockout**: After **10 failed attempts**, enrollment locks for **15 minutes** (`429 too_many_attempts`). A server restart also clears the in-memory lock.
- **Consumption**: Once the first passkey finishes registration (`POST /api/auth/register/finish`), the setup code is permanently consumed and enrollment closes (`403 enrollment_closed`).

## Enrolling the First Passkey

1. Start DayPlan with an empty `DAYPLAN_AUTH_DIR` and valid `DAYPLAN_RP_ID` / `DAYPLAN_ORIGIN`.
2. Read the one-time `XXXXX-XXXXX` setup code from the server logs.
3. Open `https://dayplan.example.com` in your browser and follow the enrollment prompt (calls `POST /api/auth/register/start` with `{"setup_code": "..."}` and then `POST /api/auth/register/finish`).
4. Approve the passkey prompt on your device/password manager (biometrics, PIN, or security key).
5. You are signed in immediately and receive the `__Host-dayplan_session` cookie.

## Enrolling Additional Passkeys

Always enroll **at least one backup passkey** on a separate device or synced password manager:

1. Sign in with an existing passkey.
2. Open Account / Security settings and choose **Add passkey** (calls `POST /api/auth/register/start` with your active session cookie—no setup code needed).
3. Complete the authenticator prompt on the second device or security key.
4. DayPlan adds the new credential (up to **16** total) and rotates your session cookie. Existing credentials are passed in `excludeCredentials` to prevent duplicating the same authenticator.

## Ceremony Limits & Sessions

- **Pending WebAuthn ceremonies**: Maximum **16** concurrent ceremonies; oldest is evicted beyond this. Each ceremony is single-use and expires after **5 minutes** (`CEREMONY_TTL`).
- **Session lifetimes**: **12-hour** sliding idle timeout, **30-day** absolute cap, maximum **32** concurrent sessions (LRU eviction).
- **Revocation**: `POST /api/auth/logout` revokes the current session immediately. Restarting `dayplan-server` revokes **all** sessions because sessions are held in memory only.
- **Counter/backup updates**: On successful login or reauthentication, `webauthn-rs` credential state updates are written best-effort to `credentials.json` so a temporarily read-only volume does not lock out the owner.

## Official References

- [W3C Web Authentication (WebAuthn) Specification](https://www.w3.org/TR/webauthn-3/) (verified 2027-01-01)
- [MDN — Web Authentication API](https://developer.mozilla.org/en-US/docs/Web/API/Web_Authentication_API) (verified 2027-01-01)
- [`webauthn-rs` Documentation](https://docs.rs/webauthn-rs/latest/webauthn_rs/) (verified 2027-01-01)
