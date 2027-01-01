# Local Development Setup

DayPlan develops natively on macOS or Linux with local filesystem storage — **Docker is not required for day-to-day development**.

## Prerequisites

1. **Rust** — exact version pinned in [`../../rust-toolchain.toml`](../../rust-toolchain.toml) (currently `1.100.0`, with `clippy` and `rustfmt` components). Using `rustup` picks this up automatically inside the repository.
2. **Node.js 24+** — major version pinned in `.node-version` (`24`).
3. **pnpm 11** — pinned via `packageManager` in `web/package.json` (`pnpm@11.10.0`). Enable via `corepack enable`.
4. **GNU Make** — compatible with macOS default GNU Make 3.81 and newer.

Optional tools:
- `gitleaks` (enhances `make secrets-check` when installed)
- Docker with BuildKit (only needed for `make docker-build` / `make docker-run`)
- Chromium/Chrome + Playwright/CDP tooling (only needed for `make test-e2e`; see `tests/e2e/README.md`)

## First-Time Setup

```sh
git clone <your-repo-url> DayPlan
cd DayPlan
make setup
```

`make setup` runs `pnpm --dir web install --frozen-lockfile` and is idempotent (tracks state via `web/node_modules/.stamp`).

## Running Locally

Start both the Rust backend (`http://127.0.0.1:8080`) and the Vite dev server (`http://localhost:5173`, proxying `/api` and `/healthz` to `:8080`):

```sh
make dev
```

Or run them in separate terminals:

```sh
make dev-backend
make dev-frontend
```

On first run (no passkey enrolled yet), the backend prints a one-time setup code (`XXXXX-XXXXX`) in its `warn` log output. Open `http://localhost:5173` (or `http://localhost:8080` after `make build`) and enter the setup code to enroll a local development passkey.

## `.dev/` Isolation

By default (when `DAYPLAN_STORAGE` is unset or `local`), the server stores local dev state inside `./.dev/`:

- `./.dev/storage` — `DAYPLAN_LOCAL_DIR` (task and settings JSON files)
- `./.dev/auth` — `DAYPLAN_AUTH_DIR` (`credentials.json`, mode `0600`)

`./.dev/` is git-ignored so development data and passkeys never pollute Git or mix with integration/production instances. To reset your local dev state from scratch, stop the server and remove `./.dev/`.

Default local auth configuration:
- `DAYPLAN_BIND=127.0.0.1:8080`
- `DAYPLAN_RP_ID=localhost`
- `DAYPLAN_ORIGIN=http://localhost:8080` (plain HTTP is allowed **only** on loopback)
- `DAYPLAN_TIMEZONE=Asia/Kolkata` (override in your shell if desired)

## Useful Make Targets

Run `make help` for the full list:

| Target | Purpose |
| --- | --- |
| `make fmt` | Format Rust (`cargo fmt`) and frontend (`prettier`) |
| `make lint` | `clippy -D warnings`, `eslint --max-warnings 0`, `tsc -b` |
| `make test` | `cargo test --workspace --locked` and `vitest run` |
| `make secrets-check` | Redacted scan of tracked files, staged changes, history, and `.dockerignore` |
| `make check` | Full local gate: `fmt-check` + `lint` + `test` + `secrets-check` |
| `make build` | Build frontend (`web/dist`) and release binary with embedded UI |
| `make smoke` | Start release binary, verify endpoints, print startup/RSS |
| `make e2e-smoke` | Fresh-install smoke check of SPA, PWA assets, and auth wall |
| `make docker-build` | Build distroless production image locally |
| `make docker-run` | Run the image locally on `127.0.0.1:8080` with throwaway tmpfs `/data` |

## Secret Scanning (`make secrets-check`)

Run `make secrets-check` before committing. It runs `scripts/secrets-check.sh` and fails (without printing matched secret values) if:

- `.dockerignore` is missing required exclusions (`secrets`, `*.p8`, `AuthKey_*.p8`, `*.pem`, `*.key`, `apple_auth.env`, `credentials.json`, `.env`).
- Forbidden secret file paths are tracked or staged.
- Known secret patterns (private keys, JWTs, etc.) appear in tracked files, staged diffs, or reachable Git history.
- If `gitleaks` is installed, it runs an additional redacted scan.
