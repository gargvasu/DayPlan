# DayPlan

A lightweight, self-hosted daily planner built with Rust and React.

**Plan your day. Host it yourself. Own your data.**

DayPlan is a lightweight, single-owner, self-hosted daily planner built around **Bring Your Own Storage (BYOS)**. It separates compute from storage so you can run the app on hardware you own or cloud infrastructure you rent, choose where your data lives, and keep full control of your planner.

## Key features

- **Daily planning & automatic rollover:** Incomplete tasks carry forward automatically at read time (`max(scheduled_date, local_today)`) without rewriting files at midnight, while preserving original scheduled dates and actual completion timestamps.
- **Bring Your Own Storage (BYOS):** Local filesystem storage and WebDAV storage (including Nextcloud via immutable revisions) behind a capability-aware storage layer with circuit breakers and read-only degraded fallback during storage outages.
- **Passkey-first authentication:** WebAuthn passkeys only by default, backed by `webauthn-rs`, with optional **Sign in with Apple** linked explicitly to the same single-user account.
- **Single binary, single container:** Rust (Axum/Tokio) backend with the React 19 + TypeScript + Vite + Tailwind CSS frontend embedded inside one container image — no external database, no Redis, no cron jobs, and no Node.js runtime required.
- **Mobile-first installable PWA:** Standalone Home Screen installation, light/dark themes, conservative static-shell service worker (never caches API data or auth callbacks), safe versioned updates, and **Safari 15.8 (iOS 15.8.8)** compatibility.

## Why self-hosting & BYOS?

Most daily planners lock your routine inside a proprietary SaaS database. DayPlan runs as a small container you control, stores your tasks and settings as plain JSON documents (or immutable JSON revisions on WebDAV/Nextcloud), and keeps authentication credentials strictly in a separate protected local volume.

## Architecture overview

```text
Browser / Installed PWA (iOS, Android, Desktop)
                  │
        HTTPS reverse proxy (e.g. Caddy)
                  │  (optional private Tailscale network)
                  ▼
      DayPlan (single container, port 8080)
       ├── Embedded React UI + static shell SW
       ├── Authentication (passkeys + optional Apple) ──► local auth volume
       └── Storage layer (resilience + capabilities)  ──► local FS or WebDAV/Nextcloud
```

See [docs/architecture.md](docs/architecture.md) for Mermaid diagrams, domain boundaries, and ADRs ([docs/adr/](docs/adr/README.md)).

## Storage providers

| Provider | Status | Notes |
|---|---|---|
| Local filesystem | **Supported** | Atomic write + rename with `fsync`; single-host only |
| WebDAV (generic) | **Supported** | Strict HTTPS, bounded responses, `PROPFIND` collection detection, conditional writes |
| Nextcloud (via WebDAV) | **Supported** | Uses `immutable_revisions` (`If-None-Match: *`) to avoid Nextcloud same-second ETag reuse |
| SQLite, S3/MinIO/R2, SFTP, PostgreSQL | *Planned* | Architectural extension points only — not yet implemented |

See [docs/storage/](docs/storage/README.md) for consistency guarantees, outage handling, and backup guidance.

## Authentication

- **Passkeys (default, no external account needed):** WebAuthn login on HTTPS (or `http://localhost` for local evaluation). First run prints a one-time setup code to register the single owner account. See [docs/authentication/passkeys.md](docs/authentication/passkeys.md).
- **Sign in with Apple (optional, disabled by default):** Requires your own Apple Developer Program configuration, server-side secrets mounted read-only at runtime, and explicit account linking after fresh passkey verification. See [docs/authentication/sign-in-with-apple.md](docs/authentication/sign-in-with-apple.md).

Multi-user / multi-tenant accounts are **not** supported.

## Quick start (local evaluation)

Prerequisites: Rust (pinned in `rust-toolchain.toml`), Node 24 (`.node-version`), pnpm 11, GNU Make.

```sh
git clone <repository-url> dayplan
cd dayplan
make setup   # install frontend dependencies
make dev     # backend :8080 + Vite dev server :5173
```

Open `http://localhost:5173`, check the backend log for the one-time setup code, and register a passkey. See [docs/getting-started.md](docs/getting-started.md) and [docs/configuration.md](docs/configuration.md).

## Deployment guides

DayPlan runs on ARM64 and AMD64 Linux using the same hardened non-root, read-only container image:

- [Deployment overview](docs/deployment/README.md) — topologies & compute/storage separation
- [Docker Compose](docs/deployment/docker-compose.md) — generic local & WebDAV stacks ([templates](examples/docker-compose/))
- [Raspberry Pi / ARM64](docs/deployment/raspberry-pi.md) — step-by-step home server setup
- [DigitalOcean / Linux VPS](docs/deployment/digitalocean.md) — private Tailscale (recommended) or optional public HTTPS
- [Tailscale](docs/deployment/tailscale.md) — private remote access without exposing public ports
- [Caddy HTTPS](docs/deployment/caddy.md) — reverse proxy, standard TLS, and Cloudflare DNS-01
- [Cloudflare DNS](docs/deployment/cloudflare-dns.md) — DNS-only private records, proxying, and CT log trade-offs
- [Public vs. private access](docs/deployment/public-vs-private.md) — threat model & trade-offs

## Mobile & PWA installation

Install DayPlan directly to your Home Screen from Safari on iPhone/iPad, or compatible Android/desktop browsers. Offline task editing and background sync are **not** implemented; when unreachable, DayPlan clearly displays an offline notice rather than falsely reporting persistence.

- [iOS (Safari 15.8+ & modern iOS)](docs/clients/ios.md)
- [Android](docs/clients/android.md) · [Desktop](docs/clients/desktop.md) · [PWA & caching policy](docs/clients/pwa.md)
- [Safari 15.8 technical compatibility guide](docs/safari-compatibility.md)

## Backups, upgrades & security

- [Backup and recovery](docs/storage/backup-and-recovery.md) — keep task storage backups separate from passkey auth backups; never include signing keys in ordinary backups or synced cloud folders.
- [Upgrades & rollback](docs/operations/upgrades.md) · [Monitoring](docs/operations/monitoring.md) · [Troubleshooting](docs/operations/troubleshooting.md) · [Security hardening](docs/operations/security-hardening.md)
- To report a security vulnerability privately, see [SECURITY.md](SECURITY.md).

## Development

```sh
make check          # fmt, clippy (-D warnings), eslint, tsc, tests, secrets-check
make build          # release binary with embedded UI
make secrets-check  # redacted secret & .dockerignore verification
```

See [docs/development/setup.md](docs/development/setup.md), [docs/development/testing.md](docs/development/testing.md), and [CONTRIBUTING.md](CONTRIBUTING.md).

## Repository layout

| Path | Purpose |
|---|---|
| `crates/dayplan-core` | Pure domain logic (tasks, rollover, formats; no I/O or clock reads) |
| `crates/byos-storage` | Reusable BYOS contracts, local FS, WebDAV, circuit breaker, immutable revisions |
| `crates/dayplan-auth` | Passkey (WebAuthn), sessions, and optional Sign in with Apple |
| `crates/dayplan-server` | Axum HTTP server, API routes, security middleware, embedded UI |
| `web/` | React 19 + TypeScript + Vite + Tailwind CSS + shadcn/ui PWA |
| `examples/` | Generic Compose, Caddy, env, and secret-file templates |
| `docs/` | Architecture, deployment, storage, auth, client, operations, and ADR guides |

## Licensing

DayPlan is source-available under the PolyForm Noncommercial License 1.0.0.

You can self-host DayPlan and modify it for permitted non-commercial purposes, subject to the license terms. Renting a VPS or cloud server solely for personal self-hosting does not by itself constitute commercial use.

Commercial use requires separate permission from the copyright holder unless expressly permitted by the license. DayPlan is not OSI-approved open-source software.

See [LICENSE](LICENSE) for the complete terms, [NOTICE](NOTICE) for copyright attribution, [docs/licensing.md](docs/licensing.md) for usage guidance, and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party dependency notices.
