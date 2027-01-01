# Troubleshooting

Common DayPlan failure modes, root causes, and checks.

## Passkey / Origin / RP ID Mismatch

**Symptoms:** Server refuses to start with an origin/RP ID error, browser rejects passkey registration/sign-in, or mutating API requests return `403 origin_not_allowed`.

- **Exact match required:** `DAYPLAN_RP_ID` must equal the exact hostname in `DAYPLAN_ORIGIN` (no scheme, no port).
  - Correct: `DAYPLAN_RP_ID=dayplan.example.com` and `DAYPLAN_ORIGIN=https://dayplan.example.com`
  - Incorrect: `DAYPLAN_RP_ID=example.com` with `DAYPLAN_ORIGIN=https://dayplan.example.com`
- **HTTPS required outside loopback:** Non-loopback origins must use `https://`. Plain `http://` is permitted only for `localhost` / `127.0.0.1`.
- **Reverse proxy host header:** Ensure Caddy/proxy forwards the public `Host` header unchanged and clients access the exact configured origin (no trailing slash mismatch, no alternate alias hostname).
- **Cookie mismatch:** On HTTPS, sessions use `__Host-dayplan_session` (`Secure; HttpOnly; SameSite=Lax; Path=/`). Accessing via an alternate hostname or plain HTTP drops the cookie.

## Sign in with Apple Errors

**Symptoms:** Startup fails reading `apple_auth.env`, Apple button is hidden, or callback returns `401 apple_auth_failed`.

- **Button missing:** Verify `DAYPLAN_APPLE_CONFIG_FILE=/run/secrets/apple_auth.env` is set, the file is mounted read-only at `/run/secrets/apple_auth.env`, and `APPLE_AUTH_ENABLED=true`. Check startup logs for `apple_configured`, `apple_enabled`, and `apple_linked`.
- **Startup config error:** Confirm all required keys exist in `apple_auth.env` (`APPLE_TEAM_ID`, `APPLE_CLIENT_ID`, `APPLE_KEY_ID`, `APPLE_REDIRECT_URI`, `APPLE_PRIVATE_KEY_FILE`) and that the `.p8` file is a valid ES256 PKCS#8 PEM readable by the container UID/GID (`0600`).
- **Redirect URI mismatch:** `APPLE_REDIRECT_URI` must match both your Apple Developer Services ID configuration and `https://dayplan.example.com/api/auth/apple/callback`.
- **Clock skew:** Apple dynamic client-secret JWT generation and ID-token verification require an accurate server clock (and reject timestamps before `2025-01-01`). Check NTP sync (`timedatectl status`).
- **Cross-site cookie blocked:** Check container logs for `apple authentication failed` with its `reason` field. The callback requires the short-lived `__Host-dayplan_apple_tx` cookie (`SameSite=None; Secure`). Strict browser privacy modes or non-HTTPS testing can block it; passkey login remains available.
- **Unlinking blocked (`409 last_auth_method`):** DayPlan refuses to unlink Apple if zero passkeys remain enrolled. Enroll a passkey first, then reauthenticate and unlink.
- **Lost access to Apple account or signing key:** Rotate the `.p8` key and `APPLE_KEY_ID` in Apple Developer Portal and `/etc/dayplan/secrets/apple_auth.env`, then restart DayPlan. Existing linked `(issuer, subject)` records remain valid.

## WebDAV Errors (`401`, `412`, `423`, `507`)

Check `GET /api/storage/health` (or container logs) for `last_error_class` and `circuit_state`:

- **`401 Unauthorized` (`auth_required`):** Wrong `DAYPLAN_WEBDAV_USER`, rotated/revoked app password, or trailing whitespace/unreadable `DAYPLAN_WEBDAV_PASSWORD_FILE`. Verify the file is mounted at `/run/secrets/...` and readable by the container UID/GID. Never retried automatically.
- **`412 Precondition Failed` (`conflict`):** Another writer modified the object or head pointer concurrently, or the target already existed on conditional create. In `immutable_revisions` mode, DayPlan reconciles by reading the current head before failing cleanly; persistent `412` errors warrant checking that no other client writes into DayPlan's WebDAV namespace.
- **`423 Locked` (`locked`):** Temporary server-side lock (common in Nextcloud during concurrent writes or background scans). DayPlan reconciles safely in `immutable_revisions` mode and does not trip the circuit breaker solely on `423`, but repeated locks indicate contention or stuck locks in Nextcloud.
- **`507 Insufficient Storage` (`quota_exceeded`):** The Nextcloud account or backing filesystem ran out of quota. Free space or raise the service account quota. Never retried automatically.
- **Startup rejected due to unverified conditional guarantees:** If `DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL=true`, DayPlan refuses to start unless the relevant verification flags match the chosen persistence mode. Do **not** blindly set verification flags to `true`; test your server in an isolated namespace first.

## Stale Service Worker / Cached UI

**Symptoms:** Browser continues showing an older UI after a deploy.

- DayPlan serves `/`, `/sw.js`, `/manifest.webmanifest`, and `/theme-init.js` with `Cache-Control: no-cache`, and registers `/sw.js` with `{ updateViaCache: 'none' }`.
- Reopen the app or switch tabs to trigger a foreground update check (throttled to every 5 minutes).
- When **"A new version of DayPlan is ready."** appears, tap **Refresh** to activate the waiting worker and clear obsolete `dayplan-shell-*` caches.
- If a reverse proxy or CDN overrides `Cache-Control` on `/sw.js` or `/index.html`, remove that override so those paths always revalidate.
- As a last resort in DevTools / Safari website data settings, unregister the service worker and clear site data for `dayplan.example.com` (server-side tasks and credentials are unaffected).

## Safari 15.8 CSS Issues

If destructive buttons, overdue badges, or sheet backdrops appear solid/unreadable on iOS 15.8:

- Verify you are running a build containing the explicit `rgba()` custom-property fallbacks with `@supports (color: color-mix(in lab, red, red))` upgrades.
- Confirm the browser is not serving an old cached CSS/HTML bundle from a stale service worker.
- Review [../safari-compatibility.md](../safari-compatibility.md) for the exact CSS checklist and contrast verification steps.

## Reverse Proxy, Private Network & DNS Checks

If `https://dayplan.example.com` is unreachable:

1. **Local container listener:** `curl -fsS http://127.0.0.1:8080/healthz` on the server.
2. **Container status & ports:** Verify `docker compose ps` shows the container healthy and bound to `127.0.0.1:8080`.
3. **DNS resolution:** Check that `dayplan.example.com` resolves to your intended server or private VPN/overlay IP (`dig dayplan.example.com`).
4. **TLS / reverse proxy:** Inspect Caddy logs (`docker logs caddy` or `journalctl -u caddy`) for ACME/DNS-01 errors (e.g., missing `CLOUDFLARE_API_TOKEN`) or upstream connection refused errors.
5. **Private overlay / VPN:** If using a private mesh VPN (such as Tailscale or WireGuard), verify both the client device and `your-server` are connected and that DNS/ACL rules allow HTTPS traffic on port `443`.
6. **Forwarded protocol / headers:** Ensure the reverse proxy terminates TLS and proxies cleanly to `127.0.0.1:8080` without altering `Origin` headers or caching `/api/*`.
