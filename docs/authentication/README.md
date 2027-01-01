# Authentication Documentation

DayPlan is a **single-owner**, self-hosted planner protected by **passkeys (WebAuthn via `webauthn-rs`)** and optional **Sign in with Apple**. Passwords are never stored or accepted.

> [!NOTE]
> **Multi-user / multi-tenant accounts are not supported.** Every enrolled passkey (and an optional linked Apple Account) authenticates the same single owner identity. DayPlan is licensed under the **PolyForm Noncommercial 1.0.0** license. External documentation references were verified on **2027-01-01**.

## Authentication Architecture

```mermaid
sequenceDiagram
    participant B as Browser / PWA
    participant S as dayplan-server
    participant A as Auth Store (credentials.json)
    participant IdP as Apple ID (Optional)

    Note over B,A: Primary Flow: Passkeys (WebAuthn)
    B->>S: POST /api/auth/login/start
    S-->>B: Challenge options + single-use token (5m TTL)
    B->>B: Authenticator assertion (user verification required)
    B->>S: POST /api/auth/login/finish
    S->>A: Verify assertion & update credential counter
    S-->>B: Set __Host-dayplan_session (HttpOnly, SameSite=Lax, Secure)

    Note over B,IdP: Optional Flow: Sign in with Apple (Disabled by Default)
    B->>S: GET /api/auth/apple/login
    S-->>B: 302 to appleid.apple.com + __Host-dayplan_apple_tx (SameSite=None, Secure, 5m)
    B->>IdP: Authenticate user
    IdP->>S: POST /api/auth/apple/callback (form_post: state, code)
    S->>S: Validate tx cookie, state, nonce
    S->>IdP: Token exchange (dynamic ES256 client_secret JWT, 5m TTL)
    IdP-->>S: Signed RS256 ID token
    S->>S: Verify RS256/JWKS, iss, aud, exp, iat, sub, nonce + constant-time (iss, sub)
    S-->>B: Clear tx cookie + Set __Host-dayplan_session
```

## Endpoints Overview

All `/api/auth/*` endpoints carry a **16 KiB** body limit and share the `/api` concurrency limit (**64** in-flight requests).

| Method & Path | Auth Required | Purpose |
| --- | --- | --- |
| `GET /api/auth/status` | Public | Returns `state` (`setup_required`, `login_required`, `authenticated`), `apple_enabled`, and `apple_login_available`. |
| `POST /api/auth/register/start` | Setup code (first) or session (additional) | Starts a WebAuthn passkey registration ceremony. |
| `POST /api/auth/register/finish` | Same | Verifies attestation, persists passkey to `credentials.json`, consumes setup code on first enrollment, opens session. |
| `POST /api/auth/login/start` | Public | Starts a WebAuthn passkey authentication ceremony. |
| `POST /api/auth/login/finish` | Public | Verifies assertion, updates passkey counter/backup state (best-effort), opens session. |
| `POST /api/auth/reauth/start` | Active session | Starts fresh passkey reauthentication (step-up) bound to the session. |
| `POST /api/auth/reauth/finish` | Active session | Marks the session freshly reauthenticated (`REAUTH_TTL = 5 minutes`, single-use). |
| `POST /api/auth/logout` | Any | Revokes the active session server-side and clears the session cookie. |
| `GET /api/auth/apple/status` | Active session | Returns safe Apple status (`configured`, `enabled`, `linked`, `login_available`, `passkey_count`, `email_hint`, counters). |
| `GET /api/auth/apple/login` | Public | Redirects to Apple authorization endpoint if configured, enabled, and linked. |
| `GET /api/auth/apple/link` | Active session + fresh passkey reauth | Begins linking an Apple Account to the owner account. |
| `POST /api/auth/apple/callback` | Cross-site `form_post` | Verifies tx cookie, `state`, `nonce`, and Apple ID token. Bypasses `require_origin` **only**. |
| `POST /api/auth/apple/unlink` | Active session + fresh passkey reauth | Unlinks the Apple Account (blocked if it would leave zero usable sign-in methods). |

## Session Cookies

Sessions live strictly **in memory** inside `dayplan-server`, keyed by the **SHA-256 hash** of a 32-byte CSPRNG bearer token (raw tokens are never stored in memory or logs). Restarting the server invalidates all active sessions.

| Deployment | Cookie Name | Attributes |
| --- | --- | --- |
| **HTTPS (production / integration)** | `__Host-dayplan_session` | `Path=/; HttpOnly; SameSite=Lax; Secure; Max-Age=2592000` |
| **Loopback HTTP (local dev only)** | `dayplan_session` | `Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000` |

- **Idle timeout**: 12 hours (sliding on each authenticated request).
- **Absolute timeout**: 30 days (hard cap regardless of activity).
- **Max concurrent sessions**: 32 (least recently used is evicted beyond this limit).

## CSRF, Origin Checks, and Security Headers

- **Strict `Origin` check**: Every non-`GET`/`HEAD` request under `/api/*` must include an `Origin` header matching `DAYPLAN_ORIGIN` exactly; mismatches receive `403 origin_not_allowed`.
- **Exception**: `POST /api/auth/apple/callback` bypasses `require_origin` solely because Apple delivers `form_post` callbacks cross-site. That route enforces single-use `state`, `nonce`, the `HttpOnly` `__Host-dayplan_apple_tx` browser-binding cookie, and full RS256 ID token verification.
- **Security headers**: Every response includes `Content-Security-Policy` (`default-src 'self'`, `frame-ancestors 'none'`, `form-action 'self'`, etc.), `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`, and `X-Frame-Options: DENY`. All `/api/*` responses add `Cache-Control: no-store`.

## Guides in This Section

- [Passkeys (WebAuthn)](passkeys.md) — HTTPS and localhost rules, RP ID/origin matching, bootstrap setup code, enrolling passkeys, sessions, and hostname migration.
- [Sign in with Apple](sign-in-with-apple.md) — optional configuration via `DAYPLAN_APPLE_CONFIG_FILE`, secret mounts, linking/unlinking, `form_post` cookies, Tailscale caveats, and troubleshooting.
- [Apple Developer Portal Setup](apple-developer-setup.md) — step-by-step App ID, Services ID, Return URL, signing key (`.p8`), Team/Key IDs, and eligibility note.
- [Authentication Recovery](recovery.md) — lost passkey recovery, lost Apple signing key recovery, lockout handling, restoring `credentials.json`, and backup passkey hygiene.

## Official References

- [W3C Web Authentication (WebAuthn) Specification](https://www.w3.org/TR/webauthn-3/) (verified 2027-01-01)
- [Apple Developer — Sign in with Apple Documentation](https://developer.apple.com/documentation/signinwithapple) (verified 2027-01-01)
- [OWASP Session Management Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html) (verified 2027-01-01)
