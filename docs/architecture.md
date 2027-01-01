# DayPlan architecture

Status: M0 (foundation). Decisions are recorded as short ADRs in [`adr/`](adr/README.md); milestone scope and
status are in [`implementation-plan.md`](implementation-plan.md); how we develop and validate is in
[`development-workflow.md`](development-workflow.md). This document describes the system and keeps a
**verification ledger** (§11) so nothing is claimed that has not been tested.

## 1. Goals and constraints

A lightweight, single-owner, self-hosted, mobile-first rolling daily planner: plan today/tomorrow/next N days,
create/edit/delete/complete/reopen/reorder/reschedule tasks with optional notes, automatic carry-over of incomplete
tasks, preserved original dates and completion timestamps, progress and history, installable PWA, passkey-only login.

Hard constraints: one Rust process in one container; no database, Redis, Node runtime, mandatory workers/cron or AI;
Nextcloud WebDAV is the authoritative store; credentials stored separately from task data; everything bounded;
runs on Raspberry Pi 5 (ARM64), Linux AMD64 and Apple Silicon macOS; Safari (iPhone, iPad, macOS) and modern desktop
browsers. Out of scope: multi-user, offline mutation sync, other storage providers, enterprise features.

## 2. System context & Mermaid diagrams

```mermaid
flowchart LR
  Client["Browser / Installed PWA\n(iOS, Android, Desktop)"] -->|HTTPS| Proxy["Reverse Proxy\n(e.g. Caddy)"]
  Proxy -->|HTTP 127.0.0.1:8080| Server["dayplan-server\n(single Rust process)"]
  Server --> UI["Embedded React UI\n+ static-shell SW"]
  Server --> Auth["dayplan-auth\n(Passkeys + optional Apple)"]
  Auth --> AuthVol["Protected local volume\n(/data/auth)"]
  Server --> Core["dayplan-core\n(pure domain & rollover)"]
  Server --> Store["byos-storage\n(ResilientStorage + RevisionStore)"]
  Store --> Backend["Local FS or\nWebDAV / Nextcloud"]
```

### Authentication flow (single-owner)

```mermaid
sequenceDiagram
  participant U as Browser / PWA
  participant S as dayplan-server
  participant A as Apple ID (optional)
  U->>S: GET /api/auth/status
  alt Passkey login (default)
    U->>S: POST /api/auth/login/start
    S-->>U: WebAuthn challenge
    U->>S: POST /api/auth/login/finish
    S-->>U: Set-Cookie __Host-dayplan_session (SameSite=Lax)
  else Sign in with Apple (optional, pre-linked)
    U->>S: GET /api/auth/apple/login
    S-->>U: 302 appleid.apple.com + __Host-dayplan_apple_tx (SameSite=None)
    A->>S: POST /api/auth/apple/callback (form_post)
    S->>A: Exchange code + verify RS256 ID token & JWKS
    S-->>U: 302 / + __Host-dayplan_session (SameSite=Lax)
  end
```

### Storage outage & circuit breaker handling

```mermaid
stateDiagram-v2
  [*] --> Closed
  Closed --> Open: 3 consecutive transient failures
  Open --> HalfOpen: Cooldown elapsed (15s .. 5m backoff)
  HalfOpen --> Closed: Probe succeeds
  HalfOpen --> Open: Probe fails
```

During `Open` (or remote storage outage), reads may fall back to the bounded in-memory snapshot marked **read-only**, while writes fail explicitly without silently falling back to writable local storage.

### Private self-hosted vs. cloud VPS deployment

```mermaid
flowchart TB
  subgraph Private["Private Self-Hosted (Recommended)"]
    PC["Authorized Device"] --> TS["Tailscale Network"]
    TS --> PP["Caddy (DNS-01 TLS)"]
    PP --> PD["DayPlan Container"]
    PD --> PS["Local FS or WebDAV"]
  end
  subgraph Cloud["Cloud VPS (Optional Public HTTPS)"]
    CC["Internet Client"] --> CP["Caddy (HTTPS 443)"]
    CP --> CD["DayPlan Container\n(loopback only)"]
    CD --> CS["Local FS or WebDAV"]
  end
```

Caddy terminates TLS; the app speaks plain HTTP/1.1 on loopback (`127.0.0.1:8080`) and does not trust forwarded headers unless explicitly configured. No CORS: the UI is same-origin.

## 3. Environments and platform targets

| Environment | Where | Storage | Auth store / WebAuthn | Purpose |
|---|---|---|---|---|
| Native dev | Mac mini M4, native Rust + Vite | local FS under `.dev/` | isolated dev store; `localhost` origin | fast iteration |
| Remote integration | `/opt/dayplan` on `<your-server>`, `dev` branch, containers | local FS (mock WebDAV for contract tests) | separate volume; explicit test origin / RP ID | Linux ARM64 validation |
| Production | separate deployment dir (`/opt/dayplan-prod`), Compose | local FS or WebDAV/Nextcloud service account | protected volume; `https://dayplan.example.com`, RP ID `dayplan.example.com` | live deployment |

Environments never share credentials or data. Build targets: `aarch64-apple-darwin`, `aarch64-unknown-linux-gnu`
(Pi, arm64 image), `x86_64-unknown-linux-gnu` (AMD64 image). Portable builds only: no `target-cpu=native`, no
macOS-specific logic in core code, no hard-coded OS paths. The image is glibc-based (distroless `cc`), which is why
dependencies must stay pure-Rust or glibc-compatible (rustls over OpenSSL; `webauthn-rs` 0.6 uses RustCrypto — no
OpenSSL in its dependency graph, checked 2027-01-01).

## 4. Workspace and dependency rules

```text
dayplan-server ──▶ dayplan-core      (pure domain: tasks, rollover, commands, document formats)
              ├──▶ byos-storage      (opaque bytes + ETag preconditions; local FS and Nextcloud WebDAV providers)
              └──▶ dayplan-auth      (webauthn-rs wrapper, sessions, local credential store)
```

`dayplan-core`, `byos-storage` and `dayplan-auth` depend on no workspace crate. The server owns orchestration:
config, HTTP, the task service (snapshot + serialized writer), embedded assets. Workspace-wide lints enforce
`unsafe` forbidden and no `unwrap`/`expect`/`panic`/`todo`/`dbg!`/`print*` in production code (ADR-0008).
Frontend lives in `web/` (ADR-0007); `tests/` (cross-cutting/E2E/fixtures) and `benchmarks/` hold what does not
belong inside a crate.

## 5. Storage model

Layout in the service account's Nextcloud files: `AppStorage/DayPlan/manifest.json` (format marker + version),
`settings.json` (timezone, default horizon), `tasks.json` (one versioned document). One document avoids multi-file
transactions and extra WebDAV requests (ADR-0003). Documents carry `schema_version`; a server refuses to run on a
newer format than it understands.

**Write path** (every mutation): handler → single serialized writer → apply command to a *copy* of the snapshot →
serialize → conditional `PUT` (`If-Match: <etag>`; `If-None-Match: *` for creation) → only on success swap the
snapshot (new ETag, `revision + 1`) → respond. Nothing is acknowledged before persistence succeeds.

**Failure handling:** `412` → reload, re-evaluate the command, retry a bounded number of times or return a conflict;
timeout/5xx/connection loss is *ambiguous* → drop the snapshot, re-read, decide whether the command landed (commands
are absolute-state and carry client-generated IDs, so re-application is idempotent); `401/403` are never retried
(avoids Nextcloud brute-force lockouts) and surface as a degraded state. Never fall back to an unconditional write.

**Snapshot:** one parsed document held behind an `Arc`, bounded by a hard document-size and task-count cap, always
reloadable from Nextcloud. Staleness from outside edits is bounded by a TTL and always caught by the precondition on
write. No polling or background refresh.

**`revision`** is an application counter inside `tasks.json` (+1 per persisted mutation), independent of the
provider's ETag semantics: it orders versions, exposes staleness to clients and detects rollbacks (e.g. a restored
backup).

**Growth:** completed tasks accumulate in one document and every write rewrites it. Archival is *not* designed yet;
M6 measures write latency vs. document size (100 / 1,000 / 10,000 tasks) and an ADR follows only if data demands it.

**Storage crate (`byos-storage`, M1):** `Storage` trait (get, head, put, delete, list, create_dir, health_check,
capabilities) over validated `StoragePath`s, opaque `ETag`s and three preconditions (`Unconditional`, `IfAbsent`,
`IfMatch`) that a provider enforces exactly or refuses — never downgrades. Errors are *definitive* or
`Ambiguous` (a mutation may have been applied); providers never retry mutations. Providers: `LocalStorage`
(dev/tests: temp file + atomic rename, `link(2)` for cross-process `IfAbsent`, `IfMatch` atomic only within one process,
content-hash ETags, symlink rejection, optional fsync) and `WebDavStorage` (below); `AnyStorage` picks one at startup.

**WebDAV client:** `GET`, `PUT`, `DELETE`, `MKCOL`, `PROPFIND` (Depth 0/1, strict bounded XML parsing — ADR-0010), HTTPS
via rustls, one pooled client, redirects never followed, explicit connect/request timeouts, bounded response sizes and
concurrency, retries only for reads and idempotent `create_dir`. The app password is held in a redacting type and never
logged. `verify_conditional_writes` probes a live backend's precondition handling.

## 6. Domain semantics

- Times are UTC instants (RFC 3339); schedule dates are local calendar dates (`YYYY-MM-DD`) in the configured IANA
  timezone (default `Asia/Kolkata`). "Today" always comes from the server clock + timezone, passed into core.
- **Rollover:** a pending task's effective display date is `max(scheduled_date, local_today)`. It is computed on
  read; nothing is rewritten at midnight. Carried-over = pending with `scheduled_date < local_today`; overdue days =
  `local_today − scheduled_date`.
- Each task keeps `original_scheduled_date` (immutable) and `scheduled_date` (changed by manual reschedule), so the
  original plan survives rescheduling; overdue time is measured against the current `scheduled_date`.
- A completed task is shown in history by the local date of its actual `completed_at`; reopening clears
  `completed_at`. Per-day progress = completed that day ÷ (completed that day + pending effective that day).
- Ordering is an explicit per-task key (algorithm decided in M2). Open M2 decisions: date/time crate (`jiff` vs
  `chrono`+`chrono-tz`), ID format, ordering-key scheme, exact limits.

## 7. Authentication and sessions

Passkey-only via `webauthn-rs` (no hand-written cryptography). RP ID = the exact host (not a parent domain) so
sibling subdomains such as the Nextcloud host cannot request assertions. The single owner is enrolled with a
one-time setup code generated at first start (when no credential exists), then enrollment closes; further passkeys
require an authenticated, recently verified session. Recovery is operator-side: with host access, remove the
credential file and restart to re-enter enrollment. Sessions: random 256-bit tokens, only hashes stored server-side,
`__Host-` `Secure` `HttpOnly` `SameSite=Lax` cookie, sliding + absolute expiry, `Origin` check on every non-GET
request. Challenge, session and credential counts are bounded. Planner routes are mounted only behind real
authentication; no development bypass exists (ADR-0005).

## 8. HTTP surface and limits

JSON under `/api`, liveness at `/healthz`, everything else is the embedded SPA (`/api/*` never falls back to
`index.html`). Bounded by design: request body size, in-flight requests (concurrency limit), per-request timeout,
range queries (`days ≤ 366`), history page size, text field lengths, tasks per document. Exact numbers are set in M2
and tested at the boundary. Static assets: content-hashed `/assets/*` are `immutable`, everything else `no-cache`,
`nosniff` always; CSP and other headers arrive with authentication (M3).

## 9. Frontend

React 19 + TypeScript (strict) + Vite 8 + Tailwind 4 + shadcn/ui (ADR-0007), built into `web/dist` and embedded
into the binary at compile time; release builds fail if `web/dist/index.html` is missing, debug builds read from
disk. Mobile-first (`viewport-fit=cover`, `dvh`, safe-area insets, ≥44 px targets, 16 px inputs), system fonts,
light/dark. Baseline: Safari/iOS/iPadOS ≥ 16.4 and current Chrome/Edge/Firefox (Vite's default
`baseline-widely-available` target). PWA: manifest + icons first; a service worker only if a concrete need (offline
shell) is demonstrated, because stale-asset caches are a real operational risk (decided in M5).

## 10. Build, packaging, observability

`make build` = `pnpm build` then `cargo build --release --locked`. The Docker image is multi-stage (Node → Rust →
distroless `cc:nonroot`), one process, read-only root FS, all capabilities dropped; healthcheck and Compose arrive in
M6. Configuration is environment variables (`DAYPLAN_BIND`, `DAYPLAN_LOG` today). Logs go to stdout through
`tracing`; task titles/notes and secrets are never logged. Graceful shutdown on SIGINT/SIGTERM.

Resource objectives (near-zero idle CPU, bounded memory, small bundle, reused connections, no polling) are verified by
measurement only — see `benchmarks/README.md`. **M0 measurements** (walking skeleton, not the real app):

| Measure | Value | Where |
|---|---|---|
| Release binary | 1,955,504 B | Mac, macOS arm64 |
| Ready after start | ~450 ms (50 ms polling) | Mac |
| Idle RSS | 2,928 KiB | Mac |
| Docker image | 9,913,145 B (arm64, distroless) | Mac |
| Frontend JS / CSS (gzip) | 81.76 kB / 4.41 kB | Mac, Vite 8 |

Same skeleton on the **Pi 5** (Linux ARM64, release build, `c489d38`): binary 1,971,472 B, ready ~50 ms (50 ms
polling), idle RSS 3,216 KiB; Docker image 9,913,047 B, idle container memory 896 KiB at 0.00% CPU (`docker stats`).
These are skeleton baselines on local-FS-free code, not application performance.

## 11. Verification ledger

| Claim | Evidence | Status |
|---|---|---|
| Workspace builds, lints and tests pass on macOS arm64 | `make check`, `make smoke` (M0) | verified |
| Release binary embeds the UI (works with `web/dist` absent) | smoke test | verified (Mac) |
| Builds/tests/runs on Linux ARM64 (Pi), incl. arm64 image | `make pi-validate`, `make pi-docker` at `c489d38` | verified (containers on the Pi) |
| Linux AMD64 image builds | — | **not verified** (M6) |
| Local FS and mock-WebDAV providers satisfy the shared storage contract, incl. concurrent `IfAbsent`/`IfMatch` races | `cargo test -p byos-storage` (M1) | verified (Mac; Pi per plan log) — **Mock only** |
| Failure handling (401/403/429/503, timeouts, ambiguous writes, malformed XML, size limits, redirects) classified and not retried unsafely | `tests/webdav_failures.rs` | verified against the mock only |
| Conditional `PUT` (`If-Match`/`If-None-Match`) honoured by Nextcloud | `nextcloud_live` tests exist, never run — [`nextcloud-integration-testing.md`](nextcloud-integration-testing.md) | **not verified** — mock/local FS only until an isolated real namespace is approved; production release blocker |
| ETag returned on `PUT`; ETag format/`-gzip` suffix behind the real stack | — | **not verified** |
| `MKCOL` idempotency, `GET`-on-collection status (assumed 501), 401/429 behaviour, `PROPFIND` shape, version-history growth | — | **not verified** (mock assumptions) |
| Passkey registration/login on iPhone Safari and installed PWA | — | **not verified** (release acceptance gate) |

## 12. Known risks

Nextcloud's concurrency semantics may differ from the RFC assumptions (fallback if conditional writes are not
honoured: stop and revisit ADR-0003, never silently weaken); one growing document; passkey availability depends on a
single canonical HTTPS origin; Pi shares resources with production services (bounded builds, loopback-only test
ports); `webauthn-rs` is MPL-2.0 and a large dependency tree (`cargo audit` each milestone); first-party code is licensed under `PolyForm-Noncommercial-1.0.0` (see `LICENSE`, `NOTICE`, and `THIRD_PARTY_NOTICES.md`)
(decide before sharing `byos-storage`); GitHub currently has only `dev` — `main` is created on owner approval.
