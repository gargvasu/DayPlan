# Docker Compose Deployment

This guide provides copy-paste-ready Docker Compose configurations for running DayPlan with:

- Non-root execution (`gcr.io/distroless/cc-debian12:nonroot`, default UID/GID `65532:65532`)
- Read-only root filesystem (`read_only: true`)
- Dropped Linux capabilities (`cap_drop: [ALL]`) and `no-new-privileges:true`
- Loopback-only port binding (`127.0.0.1:8080:8080`) for termination behind Caddy or Tailscale Serve
- Built-in healthcheck using `/usr/local/bin/dayplan-server healthcheck`
- Bounded memory, PID, CPU, and log rotation settings

> **Prerequisites:** Build the image first from the repository root (`make docker-build` or `docker build -t dayplan:local .`), and make sure `/var/lib/dayplan/storage`, `/var/lib/dayplan/auth`, and `/etc/dayplan/secrets` exist with the right ownership before running `docker compose up -d`. Because `create_host_path: false` is set, Docker will fail loudly instead of silently creating root-owned empty directories.

---

## 1. Prepare host directories and permissions

Using the distroless default UID/GID (`65532:65532`):

```bash
sudo install -d -o 65532 -g 65532 -m 0700 /var/lib/dayplan/storage
sudo install -d -o 65532 -g 65532 -m 0700 /var/lib/dayplan/auth
sudo install -d -o 65532 -g 65532 -m 0700 /etc/dayplan/secrets
```

If you prefer a custom unprivileged UID/GID (for example `1000:1000` on a single-user host), change both the `chown`/install flags above and the `user:` field in `compose.yaml` to match.

---

## 2. Build the container image

```bash
cd /opt/dayplan
DOCKER_BUILDKIT=1 docker build \
  --build-arg RUST_VERSION="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)" \
  --build-arg NODE_MAJOR="$(tr -d '[:space:]' < .node-version)" \
  --build-arg CARGO_BUILD_JOBS=2 \
  -t dayplan:local .
```

*(On hosts with more RAM and CPU cores, you can increase `CARGO_BUILD_JOBS`, e.g., `4`.)*

---

## 3. Compose template — Local filesystem storage (simplest)

Save as `/opt/dayplan/compose.yaml` (or inside a dedicated deployment directory such as `/etc/dayplan/compose.yaml`):

```yaml
name: dayplan

services:
  app:
    image: dayplan:local
    container_name: dayplan
    user: "65532:65532"
    restart: unless-stopped
    ports:
      - "127.0.0.1:8080:8080"
    environment:
      DAYPLAN_BIND: "0.0.0.0:8080"
      DAYPLAN_STORAGE: "local"
      DAYPLAN_LOCAL_DIR: "/data/storage"
      DAYPLAN_AUTH_DIR: "/data/auth"
      DAYPLAN_RP_ID: "dayplan.example.com"
      DAYPLAN_ORIGIN: "https://dayplan.example.com"
      DAYPLAN_TIMEZONE: "UTC"
      DAYPLAN_LOG: "info"
      # Optional: uncomment after creating /etc/dayplan/secrets/apple_auth.env
      # DAYPLAN_APPLE_CONFIG_FILE: "/run/secrets/apple_auth.env"
    volumes:
      - type: bind
        source: /var/lib/dayplan/storage
        target: /data/storage
        bind:
          create_host_path: false
      - type: bind
        source: /var/lib/dayplan/auth
        target: /data/auth
        bind:
          create_host_path: false
      - type: bind
        source: /etc/dayplan/secrets
        target: /run/secrets
        read_only: true
        bind:
          create_host_path: false
    read_only: true
    cap_drop: [ALL]
    security_opt:
      - "no-new-privileges:true"
    pids_limit: 128
    mem_limit: 256m
    cpus: 1
    stop_grace_period: 20s
    healthcheck:
      test: ["CMD", "/usr/local/bin/dayplan-server", "healthcheck"]
      interval: 30s
      timeout: 5s
      start_period: 10s
      retries: 3
    logging:
      driver: json-file
      options:
        max-size: "10m"
        max-file: "3"
```

---

## 4. Compose template — WebDAV storage (e.g., Nextcloud)

First store the WebDAV app password in a secret file (never inline in `compose.yaml`):

```bash
printf '%s' 'REPLACE_WITH_WEBDAV_APP_PASSWORD' | sudo tee /etc/dayplan/secrets/webdav_password >/dev/null
sudo chown 65532:65532 /etc/dayplan/secrets/webdav_password
sudo chmod 0600 /etc/dayplan/secrets/webdav_password
```

Then configure `compose.yaml` with `DAYPLAN_STORAGE: "webdav"`:

```yaml
name: dayplan

services:
  app:
    image: dayplan:local
    container_name: dayplan
    user: "65532:65532"
    restart: unless-stopped
    ports:
      - "127.0.0.1:8080:8080"
    environment:
      DAYPLAN_BIND: "0.0.0.0:8080"
      DAYPLAN_STORAGE: "webdav"
      DAYPLAN_WEBDAV_URL: "https://storage.example.com/remote.php/dav/files/dayplan-svc/DayPlan/"
      DAYPLAN_WEBDAV_USER: "dayplan-svc"
      DAYPLAN_WEBDAV_PASSWORD_FILE: "/run/secrets/webdav_password"
      # Conservative default: immutable_revisions needs only atomic conditional create (If-None-Match: *).
      # Switch to "mutable" only if unique ETags and atomic If-Match CAS are verified on your server.
      DAYPLAN_PERSISTENCE: "immutable_revisions"
      DAYPLAN_CONSISTENCY_MODE: "strict_remote"
      # Keep unverified until tested against your exact WebDAV server version:
      DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED: "false"
      DAYPLAN_WEBDAV_CONDITIONAL_VERIFIED: "false"
      DAYPLAN_WEBDAV_ETAG_UNIQUE: "unverified"
      DAYPLAN_WEBDAV_MUTABLE_CAS: "unverified"
      DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL: "false"
      # Resilience defaults (adjust only if your remote storage is unusually slow)
      DAYPLAN_STORAGE_CONNECT_TIMEOUT_MS: "2000"
      DAYPLAN_STORAGE_REQUEST_TIMEOUT_MS: "10000"
      DAYPLAN_STORAGE_CB_FAILURE_THRESHOLD: "3"
      DAYPLAN_STORAGE_CB_COOLDOWN_MS: "15000"
      DAYPLAN_STORAGE_CB_MAX_BACKOFF_MS: "300000"
      DAYPLAN_STORAGE_MAX_ATTEMPTS: "3"
      DAYPLAN_AUTH_DIR: "/data/auth"
      DAYPLAN_RP_ID: "dayplan.example.com"
      DAYPLAN_ORIGIN: "https://dayplan.example.com"
      DAYPLAN_TIMEZONE: "UTC"
      DAYPLAN_LOG: "info"
    volumes:
      - type: bind
        source: /var/lib/dayplan/auth
        target: /data/auth
        bind:
          create_host_path: false
      - type: bind
        source: /etc/dayplan/secrets
        target: /run/secrets
        read_only: true
        bind:
          create_host_path: false
    read_only: true
    cap_drop: [ALL]
    security_opt:
      - "no-new-privileges:true"
    pids_limit: 128
    mem_limit: 256m
    cpus: 1
    stop_grace_period: 20s
    healthcheck:
      test: ["CMD", "/usr/local/bin/dayplan-server", "healthcheck"]
      interval: 30s
      timeout: 5s
      start_period: 10s
      retries: 3
    logging:
      driver: json-file
      options:
        max-size: "10m"
        max-file: "3"
```

> **WebDAV compatibility note:** Conditional-write guarantees vary across WebDAV implementations and versions. Do not claim or enable `verified` flags until you verify `If-None-Match: *` and/or `If-Match` behavior against your specific WebDAV backend. See [../configuration.md](../configuration.md) and [../nextcloud-integration-testing.md](../nextcloud-integration-testing.md).

---

## 5. Start, verify, and inspect logs

```bash
# Start in the background
docker compose up -d

# Wait ~10s and confirm healthy status
docker compose ps

# Confirm loopback HTTP response
curl -fsS http://127.0.0.1:8080/healthz
# Expected: ok

# Inspect logs (includes the one-time setup code on first launch)
docker compose logs -n 100
```

> **Docker + Caddy networking note:** When Caddy runs **on the host** (recommended for simplicity), `127.0.0.1:8080:8080` works directly with `reverse_proxy 127.0.0.1:8080`. If Caddy runs **inside a separate Docker container**, `127.0.0.1` inside Caddy refers to Caddy's own container — instead attach both containers to a shared user-defined Docker bridge network, omit the host `ports:` mapping on DayPlan, and proxy to `reverse_proxy dayplan:8080`. See [caddy.md](caddy.md).

---

## 6. Why no `Dockerfile` `HEALTHCHECK`?

The production image (`gcr.io/distroless/cc-debian12:nonroot`) omits a shell, `curl`, and `wget` to minimize attack surface. Instead, `dayplan-server` includes a tiny built-in `healthcheck` subcommand that connects to `127.0.0.1:<bind_port>/healthz` and exits `0` only on `HTTP/1.1 200` with body `ok`. Declare it in Compose as shown above.

---

## 7. Official documentation

*Verification date: 2027-01-01*

- [Docker Compose specification](https://docs.docker.com/compose/)
- [Docker security best practices](https://docs.docker.com/engine/security/)
