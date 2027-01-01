# Implementation plan

Rules: scope of each milestone is binding (no early work, no restarts); "done" requires the exit criteria and the
listed validation, not just written code. Architecture: [`architecture.md`](architecture.md).
Workflow: [`development-workflow.md`](development-workflow.md).

## Status ledger (update in the change that completes work)

| | |
|---|---|
| **Current milestone** | Phase 3 complete: production migrated to Nextcloud WebDAV using provider-independent immutable revision storage (`RevisionStore`, `strict_remote`). Phase 4 (`durable_buffered`) designed. |
| **Branch** | `dev` |
| **Validation evidence** | **Mac (`d43d36e`):** `clippy`, `byos-storage` (unit 15/15, `local` 15/15, `resilience` 6/6, `revisions` 4/4, `webdav_failures` 30/30, `webdav_mock` 13/13), `dayplan-server` (unit 21/21, `api` 6/6, `auth_flow` 11/11), `web` (41/41). **Real NC (`35.0.4.3` behind Caddy, `byos-it-m1/`):** `immutable_revisions_live_suite` **PASS** (`4.57s`), `collection_detection_and_namespace_mapping` **PASS**, `conditional_write_probe` **PASS**; `shared_contract::overwrite` remains failing on Nextcloud's 1s `mtime` ETag reuse (documented, not weakened). **Pi (aarch64, containers):** `make pi-check` & `make pi-test` **PASS** at `d43d36e`. |
| **Running now** | Reference deployment: single container on loopback behind HTTPS reverse proxy (`https://dayplan.example.com`), `webdav` + `immutable_revisions` + `strict_remote` → `https://storage.example.com/remote.php/dav/files/<user>/DayPlan/`. |
| **Open blockers (production)** | None for Phase 3. Owner should verify passkey sign-in + create/edit/complete task in browser, and revoke the temporary `DayPlan-Integration` app password. |
| **Next** | Phase 4 durable buffered writes (`docs/phase4-durable-buffered-writes.md`); retention/checkpointing once revision growth is measured; optional Phase 5 SQLite `local_first`. |

Validation key: **Mac** = native macOS arm64 · **Pi** = Linux ARM64 in containers on a remote host · **Mock** = local FS /
mock WebDAV · **Real NC** = real Nextcloud (needs approved isolated namespace) · **WebKit** = automated ·
**Device** = real Safari/iPhone. Report each separately.

| Milestone | Mac | Pi | Status |
|---|---|---|---|
| M0 Foundation | required | connectivity + environment (+ build/test, done) | **done** |
| M1 BYOS storage | required | required | **done** (Mock + local FS only; real Nextcloud unverified) |
| M2 Task engine and API | required | required | implemented (rapid mode); Pi validation pending |
| M3 Passkey authentication | required | required | implemented (rapid mode); Pi + hardening pending |
| M4 Frontend | required | when relevant | implemented (rapid mode); device checks pending |
| M5 PWA and Safari | required | integration | PWA shell implemented (rapid mode); real Safari/iPhone pending (`docs/hardening-checklist.md`) |
| M6 Docker and performance | required | required | image + `pi-run` integration container implemented (rapid mode, not yet run on Pi); benchmarks pending |
| M7 Release review | required | required | not started |

## M0 — Foundation

Scope: repository, Rust workspace (4 crates) and frontend skeleton, docs/ADRs, quality gates, Makefile, Mac↔GitHub↔Pi
workflow, walking skeleton (`/healthz` + embedded UI), Dockerfile.
Exit criteria: `make check` green on the Mac; release binary serves the embedded UI (`make smoke`); image builds and
runs hardened; `make pi-validate` green on the Pi at an exact pushed SHA; docs complete.
Completed: workspace + lints, server skeleton (9 tests), web skeleton (1 test), Makefile (Make 3.81 compatible),
Dockerfile, `scripts/{smoke,pi,pi-remote}.sh`, `dev` branch pushed. Pi evidence: validation log below.
Remaining: none. Not covered by M0 (by design): Linux AMD64 build (M6), real Nextcloud, Device.

## M1 — BYOS storage (`byos-storage`)

Scope: storage contract (get with ETag, conditional put, ensure-dir; typed errors: not-found, precondition-failed,
unavailable/timeout, unauthorized, too-large); local FS provider (atomic temp+fsync+rename, content-hash ETag);
Nextcloud WebDAV provider (`GET/PUT/HEAD/MKCOL`, rustls, timeouts, bounded bodies, ETag normalisation, redacting
secret type); one conformance suite run against every provider; mock WebDAV server and failure injection (412, 5xx,
timeouts, truncated bodies, 401).
Out of scope: task schema, caching, auth. ADRs: HTTP client/TLS crate choice.
Exit: conformance suite green on local FS and mock WebDAV (Mac + Pi); `cargo audit` reviewed; ledger states plainly
that Nextcloud conditional-write behaviour is **unverified** until an approved Real-NC run.

## M2 — Task engine and API (`dayplan-core`, server)

Scope: task/document/settings models + `schema_version`; time handling and rollover (effective date, carry-over,
overdue days); commands (create, edit, delete, complete, reopen, reorder, reschedule, notes) as pure functions;
queries (N-day plan, per-day progress, history); server task service (bounded snapshot, serialized writer, ack after
persistence, ambiguous-write handling), config, error model, limits, JSON API, graceful shutdown.
Constraint: the planner router is **not mounted by the binary** until M3 supplies real authentication; tests use a
test-only authenticated harness. No data route is ever served unauthenticated.
ADRs: time crate, IDs, ordering key, limits. Exit: deterministic unit/property tests incl. timezone and midnight
edges; fault-injection tests (storage down, 412, ambiguous write, restart durability, concurrent mutations); Mac + Pi.

## M3 — Passkey authentication (`dayplan-auth`)

Scope: `webauthn-rs` registration/authentication, one-time setup code enrollment, additional-passkey flow with
re-verification, credential store (0600, atomic writes), sessions (hashed tokens, expiry), CSRF/`Origin` checks,
security headers/CSP, bounded challenges, minimal enroll/sign-in screens; per-environment RP ID/origin config;
planner router mounted behind auth. Tests: negative ceremonies (replay, wrong origin/RP, expired challenge, unknown
credential), route-enumeration test (every non-auth `/api` route requires a session), automated virtual authenticator
(WebKit/Chromium). Exit: Mac + Pi green; **Device** passkey test remains an explicit manual gate.

## M4 — Frontend

Scope: mobile-first UI for every product requirement (horizon: today/tomorrow/3/7/14/30/custom N; task CRUD, notes,
complete/reopen, reorder with keyboard-accessible alternative, reschedule, carried-over badge + overdue days,
progress, history), midnight/visibility refresh, error and pending states (no optimistic claim of persistence),
shadcn components added only when used, Playwright E2E (`make test-e2e`). Exit: Mac green (Chromium + WebKit);
Pi when embedding/Linux behaviour is affected; bundle size recorded.

## M5 — PWA and Safari

Scope: manifest, icons, installability, safe-area/viewport polish, service-worker decision (ADR), Safari-specific
fixes. Exit: installable on iPhone/iPad/macOS Safari and desktop Chromium; **Device** results recorded honestly
(automated WebKit ≠ real Safari).

## M6 — Docker and performance

Scope: harden image (healthcheck, non-root, read-only FS), Compose project (separate names/ports/volumes for
integration vs production), `linux/amd64` image build verification, benchmark suite (`make benchmark`) with
100 / 1,000 / (10,000 if supported) tasks: idle RSS, container memory, idle CPU, CPU under operations, cached API
latency, mutation latency (local FS vs real NC, labelled), startup and hydration time, binary/image/asset sizes; archival
ADR only if data requires. Exit: Mac + Pi measurements recorded in `benchmarks/`, no invented numbers.

## M7 — Release review

Scope: security review against the architecture threat list, `cargo audit`/`pnpm audit`, dependency and licence
review, failure drills (Nextcloud down/revoked app password/quota), log-leak review, backup/restore drill, runbook,
real-Nextcloud conditional-write verification in an approved namespace, `make release-check`. Exit: all gates pass,
manual **Device** checks signed off by the owner; merge to `main`, tags and production deployment only on explicit approval.

## Validation log

| Date | Milestone | SHA | Scope | Result |
|---|---|---|---|---|
| 2027-01-01 | M0 | `ccd87af` | Pi `validate` | **failed**: script bug (`check}` action), fixed in `15c8b41` |
| 2027-01-01 | M0 | `15c8b41` | Pi `validate` | `check` PASS; `test` **blocked**: pnpm store created in checkout (dirty-tree guard), fixed in `c489d38` |
| 2027-01-01 | M0 | `c489d38` | Pi `validate` (Linux ARM64, container) | `check` PASS · `test` PASS (9 Rust + 1 web) · `build` + smoke PASS |
| 2027-01-01 | M0 | `c489d38` | Pi `docker` (Linux ARM64) | PASS: image 9,913,047 B; idle 896 KiB, 0.00% CPU; graceful stop exit 0 |
| 2027-01-01 | M0 | `c489d38` | Mac native | `make check`, `make smoke`, docker build + hardened run PASS (docs commit after this SHA is docs-only) |

## SHA mapping after the attribution cleanup (2027-01-01)

History was rewritten once (metadata only: AI co-author trailers removed, three literal-`\n` messages fixed; trees, authors,
committers and dates identical; verified per commit). Evidence above predates it and was **not** re-run; it refers to the
same trees. Old → new: `ccd87af`→`1055c73`, `15c8b41`→`2a0bdd1`, `c489d38`→`1a34fc0`, `4544aa0`→`e0f82cc`, `4706f61`→`d5556fb`,
`f5392d5`→`59318ad`, `1e3e6dc`→`9d9b1a0`, `532d466`→`2f8e6fb`, `00a3d40`→`ac5bb53`, `a35f5e6`→`f7c7241`,
`535da53`→`2779908`, `2f57005`→`7ab305f`. Full list and a git bundle of the original history are kept outside the repo
(`~/DayPlan-backups/`); local ref `backup/pre-attribution-cleanup-dev` (Mac and Pi).

## Production blockers (not done; nothing here is claimed as passed)

1. Real-Nextcloud conditional-write verification (`scripts/nextcloud-live-test.sh`, owner-approved isolated namespace); the
   WebDAV backend has only been tested against mocks.
2. Real HTTPS hostname (Caddy), separate production RP ID/origin, `__Host-` cookie path, then Safari/iPhone passkey and
   installed-PWA testing (the integration container is `http://localhost` via SSH tunnel only).
3. Production deployment preparation: separate Compose project/directory, credentials volume, Nextcloud service account,
   restart policy, backups and recovery drill.
4. Auth hardening review (rate limits, fresh assertion before adding a passkey, passkey list/revoke, in-memory sessions
   vs restart, setup code in the log) and a concurrency/data-integrity review of the task service.
5. Dependency/container audits (`cargo audit`, `pnpm audit`, image scan), Linux AMD64 build, benchmarks with the real app.
6. E2E gaps: session expiry, two-tab write conflicts, midnight rollover with an open page, service worker/PWA install.
