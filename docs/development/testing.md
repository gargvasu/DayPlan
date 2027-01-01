# Testing Strategy & Evidence Categories

DayPlan separates test results by category and environment. **Never claim a check passed unless it actually ran on that exact category and commit SHA.**

## Test Categories

### 1. Rust Unit & Integration Tests
- Command: `cargo test --workspace --locked` (part of `make test` / `make check`).
- Covers:
  - `dayplan-core`: pure domain logic (task lifecycle, rollover calculation, history pagination, time zones, validation; no I/O or clock reads).
  - `byos-storage`: local FS conditional writes, immutable revision store, resilience/circuit breaker, error classification, and mock WebDAV contract behavior.
  - `dayplan-auth`: WebAuthn ceremonies, setup-code lockout, sessions, credential store permissions, and Sign in with Apple JWT/callback validation.
  - `dayplan-server`: config parsing, secret redaction, embedded asset headers, healthcheck probe, API routes, origin checks, and auth middleware.

### 2. Frontend Unit & Component Tests
- Command: `pnpm --dir web test` (Vitest + Testing Library + jsdom, part of `make test` / `make check`).
- Also run type-checking (`pnpm --dir web typecheck`) and linting (`pnpm --dir web lint`) with zero warnings allowed.
- Covers: PWA theme-color sync, offline banner behavior, API client error handling, and planner UI components.

### 3. Build & Fresh-Install Smoke Checks
- `make smoke`: builds the release binary with embedded `web/dist`, starts it against temporary storage, verifies endpoints, and reports startup/RSS.
- `make e2e-smoke`: verifies fresh-install SPA fallback, PWA assets (`/sw.js`, `/manifest.webmanifest`, `/theme-init.js`), headers, and unauthenticated API `401` wall.

### 4. Browser End-to-End Tests (`make test-e2e`)
- Real Chromium/Chrome driven against the release binary with a **virtual passkey authenticator** (see `tests/e2e/README.md`).
- Covers full enrollment, login, task creation/editing/completion/deletion, rollover, and sign-out flows.
- Does **not** substitute for real iOS Safari / WebKit hardware passkey testing.

### 5. WebDAV Contract Testing: Mock vs. Real Nextcloud
- **Mock WebDAV:** Default in automated tests. Verifies HTTP precondition handling (`If-Match`, `If-None-Match`), `412`/`423`/`401`/`507` mapping, circuit breaker behavior, and `immutable_revisions` reconciliation logic deterministically.
- **Real Nextcloud:** **Off-limits without explicit owner approval and an isolated test namespace** (never personal credentials). Do not claim conditional-write guarantees on real Nextcloud until contract tests pass against the target Nextcloud instance and version. See [../nextcloud-integration-testing.md](../nextcloud-integration-testing.md).

### 6. Architecture & Platform Categories
Report results separately for each category:

| Category | Notes |
| --- | --- |
| Native macOS (dev machine) | Fast iteration, `make check`, `make build`, `make smoke` |
| Linux ARM64 | Containerized build/check/test/docker smoke for ARM64 deployments |
| Linux AMD64 build | Separate cross/native AMD64 Docker build if targeting x86_64 servers |
| Mock WebDAV | Deterministic contract tests in Rust suite |
| Real Nextcloud | Verified only against an approved isolated test namespace |
| Automated WebKit / Chromium | Headless/automated browser runs (virtual authenticator where supported) |
| Real Safari / iPhone | Manual checks on iOS 15.8.8 and modern iOS Safari (see [../safari-compatibility.md](../safari-compatibility.md)) |

### 7. Static & Secret Hygiene
- `make fmt-check` (`cargo fmt --all --check` + `prettier --check .`)
- `make lint` (`clippy --workspace --all-targets --locked -- -D warnings`, `eslint`, `tsc -b`)
- `make secrets-check` (`scripts/secrets-check.sh`)

## Honesty & Evidence Policy

- Report **passed**, **failed**, **skipped**, and **blocked** checks explicitly.
- Label measurements (startup time, RSS, storage latency) with the **machine** and **storage backend** used.
- Never delete, weaken, or bypass security/integrity tests to make a suite pass.
- Do not extrapolate Android, Windows, or Linux desktop browser verification from macOS/iOS runs — label unverified platforms as *expected compatibility*.
- Do not claim offline mutation support or background sync; DayPlan intentionally fails writes when offline.
