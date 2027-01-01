# Getting Started with DayPlan

DayPlan is a lightweight, single-owner, self-hosted rolling daily planner. It ships as a single Rust/Axum binary with an embedded React/Vite/Tailwind/shadcn frontend, passkey-only primary authentication (plus optional Sign in with Apple), bring-your-own-storage (BYOS) persistence, and an installable Progressive Web App (PWA).

There is no database server, no Node.js runtime in production, and no mandatory background worker or cron job.

> **Licensing note:** DayPlan is source-available under the **PolyForm Noncommercial License 1.0.0** — it is **not** OSI-approved open source. Personal self-hosting (including on your own hardware or a rented VPS for personal use) is permitted. See [licensing.md](licensing.md) and [`../LICENSE`](../LICENSE).

---

## Platform compatibility overview

| Platform / method | Status | Notes |
| --- | --- | --- |
| **macOS (Apple Silicon / native dev)** | Verified | Primary development environment using `cargo` + `pnpm` and local filesystem storage |
| **Linux ARM64 (Docker container)** | Verified | Production-style distroless container (`gcr.io/distroless/cc-debian12:nonroot`) on Raspberry Pi-class ARM64 hardware |
| **Linux x86_64 (native or Docker)** | Expected compatible | Standard Rust + Node build toolchain; no architecture-specific SIMD flags (`target-cpu=native` is not used) |
| **Windows with WSL2 (Ubuntu/Debian)** | Expected compatible | Run Linux commands inside WSL2 with Docker Desktop WSL2 integration or native Linux toolchains |
| **Windows native (cmd/PowerShell)** | Not verified | `Makefile` and shell scripts expect a POSIX shell and Unix file permissions (`0600`/`0700`) |

---

## Option A: Quick evaluation with Docker (fastest)

This runs DayPlan in a hardened, read-only container on `127.0.0.1:8080` with ephemeral in-memory storage (data is deleted when you stop the container).

### 1. Prerequisites

- [Docker Engine](https://docs.docker.com/engine/install/) with Docker BuildKit enabled (or Docker Desktop on macOS / Windows WSL2)
- Git
- A browser with passkey support (Touch ID, Face ID, Windows Hello, password manager passkey, or hardware security key)

*(Official docs verification date: 2027-01-01)*

### 2. Clone and build

```bash
git clone https://github.com/<owner>/<repo>.git dayplan
cd dayplan

make docker-build
```

If you do not have `make` installed, build directly:

```bash
DOCKER_BUILDKIT=1 docker build \
  --build-arg RUST_VERSION="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)" \
  --build-arg NODE_MAJOR="$(tr -d '[:space:]' < .node-version)" \
  -t dayplan:dev .
```

The first build compiles the frontend bundle and Rust binary inside multi-stage build containers. Subsequent builds reuse cached layers.

### 3. Run the evaluation container

```bash
docker run --rm --name dayplan-eval \
  --read-only \
  --cap-drop ALL \
  --security-opt no-new-privileges:true \
  --tmpfs /data:rw,uid=65532,gid=65532,mode=700,size=64m \
  -e DAYPLAN_STORAGE=local \
  -e DAYPLAN_RP_ID=localhost \
  -e DAYPLAN_ORIGIN=http://localhost:8080 \
  -e DAYPLAN_TIMEZONE=UTC \
  -p 127.0.0.1:8080:8080 \
  dayplan:dev
```

*(Replace `UTC` with your [IANA time zone](https://www.iana.org/time-zones), such as `America/New_York` or `Europe/London`.)*

### 4. Verify health

In a second terminal:

```bash
curl -fsS http://127.0.0.1:8080/healthz
# Expected output: ok
```

Or run the container's built-in probe binary (the distroless image has no shell or `curl`):

```bash
docker exec dayplan-eval /usr/local/bin/dayplan-server healthcheck
echo $?
# Expected output: 0
```

---

## Option B: Native local development (macOS / Linux / WSL2)

### 1. Prerequisites

- Rust toolchain matching [`../rust-toolchain.toml`](../rust-toolchain.toml) (via `rustup`)
- Node.js major version matching [`../.node-version`](../.node-version) with Corepack enabled (`pnpm`)
- GNU `make`

### 2. Install frontend dependencies and start dev servers

```bash
make setup
make dev
```

This starts:
- **Backend** (`dayplan-server`) on `http://127.0.0.1:8080`, storing data in `./.dev/storage` and credentials in `./.dev/auth`
- **Frontend** (Vite dev server with hot reload) on `http://localhost:5173`, proxying `/api` and `/healthz` to `:8080`

> **Passkey origin note:** When using `make dev` directly, check which origin you open in the browser (`http://localhost:5173` vs `http://localhost:8080`). `DAYPLAN_ORIGIN` must match the exact browser origin for WebAuthn passkeys and `Origin` header CSRF checks. For the embedded single-server flow, build and run the release binary instead:
>
> ```bash
> make build
> DAYPLAN_BIND=127.0.0.1:8080 \
> DAYPLAN_RP_ID=localhost \
> DAYPLAN_ORIGIN=http://localhost:8080 \
> ./target/release/dayplan-server
> ```

### 3. Windows WSL2 notes

- Clone the repository inside the **WSL2 Linux filesystem** (e.g., `~/src/dayplan`), **not** under `/mnt/c/...`, for reliable POSIX file permissions (`0600`/`0700`) and fast builds.
- Access `http://localhost:8080` from your Windows browser; WSL2 forwards loopback ports automatically in standard configurations.
- `localhost` is treated as a secure context by browsers for WebAuthn passkeys even over HTTP. Do not use a LAN IP over plain HTTP — passkeys require HTTPS on any host other than `localhost` or `127.0.0.1`.

---

## First-run passkey enrollment (setup code flow)

DayPlan has no default password and no email/username signup. It enforces a **single-owner passkey enrollment flow**:

1. On startup, if `DAYPLAN_AUTH_DIR/credentials.json` does not exist yet, DayPlan generates a random one-time setup code in the format `XXXXX-XXXXX` and logs it **once** at `WARN` level:

   ```text
   WARN dayplan_server: FIRST-RUN SETUP: no passkey is enrolled. Open http://localhost:8080 and enter setup code ABCDE-FGHJK to enroll the first passkey. This code is logged once and expires when a passkey is registered.
   ```

2. Open the configured URL (`http://localhost:8080` for local evaluation, or `https://dayplan.example.com` in production) in your browser.
3. Enter the `XXXXX-XXXXX` setup code from the server logs and click to register your first passkey.
4. Complete the browser/OS passkey prompt.
5. Once the first passkey is saved to `DAYPLAN_AUTH_DIR/credentials.json`:
   - The setup code is permanently invalidated and disappears from future startups.
   - DayPlan signs you in immediately with an in-memory session cookie.
   - Enrollment closes to unauthenticated visitors; adding a second passkey requires an active authenticated session.

### Security details of setup enrollment

- **Constant-time check:** The setup code is verified in constant time.
- **Brute-force lock:** 10 incorrect attempts lock enrollment (`HTTP 429`) for 15 minutes or until the process restarts.
- **Log access trade-off:** Anyone who can read the container/server logs during the brief window before the first passkey is registered can enroll. Register your first passkey promptly after first start.
- **Lost all passkeys?** There is no remote recovery or bypass. With host access, delete `DAYPLAN_AUTH_DIR/credentials.json` and restart the server to generate a new setup code (task data in `DAYPLAN_LOCAL_DIR` or WebDAV is preserved).

---

## Next steps

- Review all environment variables in [configuration.md](configuration.md).
- Set up persistent storage and container hardening with [deployment/docker-compose.md](deployment/docker-compose.md).
- Choose a deployment architecture in [deployment/README.md](deployment/README.md).
- Compare private tailnet-only vs public internet-facing trade-offs in [deployment/public-vs-private.md](deployment/public-vs-private.md).
