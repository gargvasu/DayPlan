# Changelog

All notable changes to DayPlan are documented in this file.
Versioning follows Semantic Versioning once tagged releases begin.

## Unreleased (pre-1.0)

### Added
- **Rolling daily planner:** task creation, editing, deletion, completion/reopening, rescheduling, reordering, notes, Today/Tomorrow and multi-day horizons, progress tracking, history view, configurable timezone, and read-time rollover (`max(scheduled_date, local_today)`).
- **Bring Your Own Storage (`byos-storage`):**
  - Local filesystem provider (atomic write + rename, `fsync`).
  - Generic WebDAV provider (HTTPS, bounded reads, `PROPFIND` collection detection, conditional writes).
  - Immutable revision storage (`RevisionStore<S>`) using `If-None-Match: *` for safe Nextcloud persistence against same-second ETag reuse.
  - Resilience wrapper (`ResilientStorage<S>`) with circuit breaker (`CLOSED`/`OPEN`/`HALF_OPEN`), error classification, and read-only degraded fallback.
  - Authenticated `GET /api/storage/health` endpoint and subtle frontend storage status indicators.
- **Authentication (`dayplan-auth`):**
  - Passkey-only default authentication via `webauthn-rs` with first-run bootstrap setup code and multiple passkey support.
  - Optional Sign in with Apple (authorization code flow, dynamic ES256 client-secret JWT, RS256 JWKS verification, cross-site `form_post` transaction binding, passkey-reauth-gated single-user account linking/unlinking).
- **PWA & Safari 15.8 compatibility:**
  - Installable standalone web app manifest (`orientation: any`), icons (192, 512, maskable 512, apple-touch-icon, favicon), dynamic `theme-color` syncing, and pre-paint theme initialization fix.
  - Build-stamped service worker with conservative static-shell caching, explicit `/api/*` and auth callback exclusions, non-disruptive update prompt, and offline notice.
  - Explicit `rgba()` fallbacks + `@supports (color: color-mix(...))` progressive enhancement fixing Tailwind v4 invisible destructive buttons, overdue badges, and sheet backdrop on Safari 15.8 (iOS 15.8.8).
- **Governance, licensing & public docs:**
  - Adopted PolyForm Noncommercial License 1.0.0 (`LICENSE`, `NOTICE`, `THIRD_PARTY_NOTICES.md`, `docs/licensing.md`).
  - Added self-hosting guides (Docker Compose, Raspberry Pi, DigitalOcean, Tailscale, Caddy, Cloudflare DNS, WebDAV/Nextcloud, Apple Developer setup), generic templates under `examples/`, and GitHub Actions CI.
