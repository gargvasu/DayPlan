# DayPlan

A lightweight, self-hosted single-owner daily planner rebuilt natively on [FoundryKit](https://github.com/gargvasu/FoundryKit).

**License:** [PolyForm Noncommercial License 1.0.0](LICENSE) (see [NOTICE](NOTICE)).

## Architecture (SQLite-First on FoundryKit)

- **`crates/dayplan-core`** — Pure domain model, validation, read-time overdue-task carry-forward (`max(scheduled_date, local_today)`), `sort_key` reordering, and history pagination (zero I/O).
- **`crates/dayplan-server`** — Single binary serving `/api/v1/*`, auth-protected OpenAPI (`/api/v1/openapi.json`), embedded React/Vite SPA (`web/dist`), and `healthcheck`, backed by authoritative local SQLite (`rusqlite` bundled WAL).
- **`crates/dayplan-cli`** — Authenticated `dayplan` CLI built on `foundry-client` (browser PKCE + headless RFC 8628 device login, plan, tasks CRUD, history, `--json` output).
- **`web/`** — Mobile-first React 19 / TypeScript / Tailwind v4 PWA with Safari 15.8 fallbacks, integrating FoundryKit's passkey/Apple/session/API-key/CLI-approval/audit security screens.

## API & Scopes

All versioned endpoints live under `/api/v1/*`:
- `GET /api/v1/plan?start=YYYY-MM-DD&days=N` (`tasks:read`)
- `GET /api/v1/history?limit=50&offset=0` (`tasks:read`)
- `GET /api/v1/tasks` (`tasks:read`), `POST /api/v1/tasks`, `PATCH|DELETE /api/v1/tasks/{id}`, `POST /api/v1/tasks/{id}/{complete,reopen,reschedule}`, `POST /api/v1/reorder` (`tasks:write`)
- `GET /api/v1/settings` (`settings:read`), `PUT /api/v1/settings` (`settings:write`)
- `/api/v1/auth/*` — FoundryKit authentication, passkeys, Apple linking, sessions, API keys, device auth, audit log.

Browser cookie mutations enforce strict exact `Origin` validation; headless `Authorization: Bearer ...` API/CLI requests work without an artificial `Origin` header. Mixed `Cookie` + `Authorization: Bearer` requests are rejected with `400 ambiguous_auth`.

## Backups & Recovery

- **Encrypted Git backups:** `scripts/backup.sh` uses SQLite's Online Backup API, integrity checks, gzip compression, and `age` public-key encryption into a dedicated private Git repository.
- **Restore:** `scripts/restore.sh` decrypts, verifies, restores, and revokes all sessions, API keys, and CLI credentials automatically.
- **Emergency recovery:** Host-only `sudo foundry-admin <app.db> auth emergency-reset` (never exposed over HTTP/CLI/MCP).

## Local Development

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
pnpm --dir web typecheck && pnpm --dir web lint && pnpm --dir web test && pnpm --dir web build
```

FoundryKit crates are pinned by explicit commit SHA in `Cargo.toml`. To develop against a local FoundryKit checkout, place an untracked `.cargo/config.toml` with `[patch."https://github.com/gargvasu/FoundryKit.git"]`.

## Deployment

Single multi-stage distroless non-root container (`Dockerfile`) supporting Linux ARM64 (Raspberry Pi 5) and AMD64 behind Tailscale/Caddy HTTPS with read-only rootfs and `/data` persistent SQLite storage.
