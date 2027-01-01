# Raspberry Pi / ARM64 Linux Deployment Guide

This step-by-step guide walks through a complete, private-by-default DayPlan deployment on a Raspberry Pi (ARM64) or similar low-power Debian/ARM64 home server using Docker Compose, Caddy HTTPS, and Tailscale.

- **Status:** Linux ARM64 Docker builds and container runtime are **verified** on Raspberry Pi-class hardware.
- **Paths used throughout:** `/opt/dayplan` (repository), `/var/lib/dayplan` (persistent data), `/etc/dayplan/secrets` (read-only secrets).
- **Networking default:** Private tailnet-only via Tailscale (`100.64.0.x` example CGNAT range) — no router port forwarding required.
- **Licensing note:** Personal self-hosting on your own hardware is permitted under PolyForm Noncommercial 1.0.0 (source-available, not OSI-approved open source). See [../licensing.md](../licensing.md).

---

## Step 1: Prepare 64-bit OS and baseline security

Use **64-bit Raspberry Pi OS (Lite)** or **64-bit Debian (Bookworm)** — Docker builds and the `aarch64` distroless image require `arm64`/`aarch64`.

Verify architecture and update packages:

```bash
uname -m
# Expected: aarch64

sudo apt update && sudo apt upgrade -y
sudo apt install -y ca-certificates curl git gnupg ufw unattended-upgrades
```

Enable automatic security updates and confirm NTP clock synchronization (important for WebAuthn, TLS, and optional Sign in with Apple JWTs):

```bash
sudo dpkg-reconfigure -plow unattended-upgrades
timedatectl status
```

*(Recommended: use an SSD/NVMe drive rather than a microSD card for better durability and I/O longevity.)*

---

## Step 2: Install Docker Engine and Compose plugin

Install Docker from Docker's official repository (not the older distro package):

```bash
sudo install -m 0755 -d /etc/apt/keyrings
curl -fsSL https://download.docker.com/linux/debian/gpg | sudo gpg --dearmor -o /etc/apt/keyrings/docker.gpg
sudo chmod a+r /etc/apt/keyrings/docker.gpg

echo \
  "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] https://download.docker.com/linux/debian \
  $(. /etc/os-release && echo "$VERSION_CODENAME") stable" | \
  sudo tee /etc/apt/sources.list.d/docker.list > /dev/null

sudo apt update
sudo apt install -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
sudo systemctl enable --now docker
```

Verify Docker and Compose work:

```bash
docker --version
docker compose version
```

---

## Step 3: Clone the DayPlan repository

Clone into `/opt/dayplan`:

```bash
sudo mkdir -p /opt/dayplan
sudo chown "$USER":"$USER" /opt/dayplan
git clone https://github.com/<owner>/<repo>.git /opt/dayplan
cd /opt/dayplan
```

---

## Step 4: Create persistent directories and secret storage

The DayPlan container runs as non-root (`gcr.io/distroless/cc-debian12:nonroot`, UID/GID `65532:65532`) with a read-only root filesystem. Create the host directories with strict permissions before starting the container:

```bash
sudo install -d -o 65532 -g 65532 -m 0700 /var/lib/dayplan/storage
sudo install -d -o 65532 -g 65532 -m 0700 /var/lib/dayplan/auth
sudo install -d -o 65532 -g 65532 -m 0700 /etc/dayplan/secrets
sudo install -d -m 0755 /var/backups/dayplan
```

*(Optional — only if using `DAYPLAN_STORAGE=webdav`)* store your WebDAV app password in `/etc/dayplan/secrets/webdav_password`:

```bash
printf '%s' 'REPLACE_WITH_WEBDAV_APP_PASSWORD' | sudo tee /etc/dayplan/secrets/webdav_password >/dev/null
sudo chown 65532:65532 /etc/dayplan/secrets/webdav_password
sudo chmod 0600 /etc/dayplan/secrets/webdav_password
```

*(Optional — only if enabling Sign in with Apple)* copy your `.p8` key to `/etc/dayplan/secrets/apple_signin.p8`, create `/etc/dayplan/secrets/apple_auth.env` per [../configuration.md](../configuration.md#sign-in-with-apple-config-file), and set `chown 65532:65532` and `chmod 0600` on both files.

---

## Step 5: Write `/opt/dayplan/compose.yaml`

Create `/opt/dayplan/compose.yaml` using the local-storage template below (or the WebDAV variant from [docker-compose.md](docker-compose.md)). Replace `dayplan.example.com` and `UTC` with your hostname and IANA timezone.

```bash
cat <<'EOF' > /opt/dayplan/compose.yaml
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
      # Uncomment if using Sign in with Apple:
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
EOF
```

---

## Step 6: Build the ARM64 container image

Keep `CARGO_BUILD_JOBS=2` (and lower scheduling priority with `nice`) so the build does not starve other services running on the Pi:

```bash
cd /opt/dayplan
nice -n 10 env DOCKER_BUILDKIT=1 docker build \
  --build-arg RUST_VERSION="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)" \
  --build-arg NODE_MAJOR="$(tr -d '[:space:]' < .node-version)" \
  --build-arg CARGO_BUILD_JOBS=2 \
  -t dayplan:local .
```

The first ARM64 build compiles frontend assets and Rust crates from scratch and may take several minutes on a Pi. Subsequent builds use BuildKit cache mounts and are much faster.

---

## Step 7: Tag a previous-image slot (for rollback later)

```bash
docker tag dayplan:local "dayplan:$(git rev-parse --short HEAD)"
```

---

## Step 8: Start the DayPlan container

```bash
cd /opt/dayplan
docker compose up -d
```

---

## Step 9: Verify container health

Check Docker health status and loopback `/healthz`:

```bash
docker compose ps
# STATUS should become (healthy) within ~10-30s

curl -fsS http://127.0.0.1:8080/healthz
# Expected: ok

docker exec dayplan /usr/local/bin/dayplan-server healthcheck
echo $?
# Expected: 0
```

---

## Step 10: Set up private remote access (Tailscale)

Install Tailscale on the Pi and join your tailnet (do **not** forward ports 80/443 on your home router):

```bash
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up
tailscale ip -4
# Outputs an address in the 100.64.0.0/10 Tailscale CGNAT range
```

Restrict host firewall (`ufw`) to allow SSH and traffic on `tailscale0`:

```bash
sudo ufw allow OpenSSH
sudo ufw allow in on tailscale0 to any port 443 proto tcp
sudo ufw enable
```

For full Tailscale setup (including grants/ACLs and MagicDNS vs custom domain), see [tailscale.md](tailscale.md).

---

## Step 11: Configure HTTPS with Caddy

Option A (custom domain, e.g., `dayplan.example.com` with Cloudflare DNS-01 pointing at your Pi's Tailscale IP): follow [caddy.md](caddy.md) and [cloudflare-dns.md](cloudflare-dns.md). Minimal `/etc/caddy/Caddyfile` snippet:

```caddyfile
{
    acme_dns cloudflare {env.CF_API_TOKEN}
}

dayplan.example.com {
    reverse_proxy 127.0.0.1:8080
}
```

Option B (zero custom domain — Tailscale MagicDNS): use `sudo tailscale serve --bg 8080` as documented in [tailscale.md](tailscale.md), and set `DAYPLAN_RP_ID` / `DAYPLAN_ORIGIN` to your exact `*.ts.net` hostname.

Verify HTTPS end-to-end from a device connected to your tailnet:

```bash
curl -fsS https://dayplan.example.com/healthz
# Expected: ok
```

---

## Step 12: Enroll your first passkey

Read the one-time setup code logged on first startup:

```bash
docker compose logs | grep "FIRST-RUN SETUP"
```

Open `https://dayplan.example.com` on your phone or laptop (connected to your tailnet), enter the `XXXXX-XXXXX` code, and register your first passkey. Once enrolled, the setup code is invalidated.

*(Optional: if you enabled Sign in with Apple, open Settings inside DayPlan, complete passkey reauthentication, and link your Apple account.)*

---

## Step 13: Install the PWA on your devices

- **iOS / iPadOS (Safari):** Open `https://dayplan.example.com` → Share → **Add to Home Screen**. Launch from the Home Screen icon and sign in with your passkey (see [../safari-compatibility.md](../safari-compatibility.md) for Safari 15.8+ notes).
- **macOS (Safari) / Desktop Chrome / Edge:** Use "Add to Dock" or the browser's Install App action.

---

## Step 14: Set up regular backups

Back up `/var/lib/dayplan/storage` and `/var/lib/dayplan/auth` regularly (stopping briefly for a clean consistent snapshot, or when idle):

```bash
sudo tar -czf "/var/backups/dayplan/dayplan-$(date -u +%Y%m%dT%H%M%SZ).tar.gz" \
  -C /var/lib/dayplan storage auth
sudo chmod 0600 /var/backups/dayplan/dayplan-*.tar.gz
```

- Copy encrypted backups **off** the Pi (e.g., to another machine or encrypted object storage) so a failed SD card/NVMe does not lose your tasks and passkeys.
- Treat backups containing `auth/credentials.json` as sensitive.
- Optionally keep `/etc/dayplan/secrets/apple_signin.p8` **out** of automatic backups to minimize key blast radius; if lost, you can generate a replacement key in Apple Developer Portal with the same Team ID and Services ID.

---

## Step 15: Update DayPlan to a newer release

```bash
cd /opt/dayplan

# 1. Record current image for rollback
docker tag dayplan:local dayplan:previous

# 2. Take a backup first
sudo tar -czf "/var/backups/dayplan/dayplan-pre-update-$(date -u +%Y%m%dT%H%M%SZ).tar.gz" \
  -C /var/lib/dayplan storage auth
sudo chmod 0600 /var/backups/dayplan/dayplan-pre-update-*.tar.gz

# 3. Fast-forward the repository (never force-reset dirty trees)
git fetch origin
git pull --ff-only

# 4. Rebuild and restart
nice -n 10 env DOCKER_BUILDKIT=1 docker build \
  --build-arg RUST_VERSION="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)" \
  --build-arg NODE_MAJOR="$(tr -d '[:space:]' < .node-version)" \
  --build-arg CARGO_BUILD_JOBS=2 \
  -t dayplan:local .
docker tag dayplan:local "dayplan:$(git rev-parse --short HEAD)"
docker compose up -d
docker compose ps
```

Note: active browser sessions are in memory, so updating logs you out once; your passkey signs you right back in.

---

## Step 16: Roll back to the previous image

If an update fails health checks or behaves unexpectedly:

```bash
cd /opt/dayplan
docker tag dayplan:previous dayplan:local
docker compose up -d
docker compose ps
```

*(Note: image rollback reverts the binary only — it does not automatically roll back data in `/var/lib/dayplan`. Restore from the pre-update backup tarball only if needed.)*

---

## Step 17: Ongoing operations, hardening & durability checks

| Topic | Recommendation |
| --- | --- |
| **Non-root & read-only rootfs** | Keep `user: "65532:65532"`, `read_only: true`, `cap_drop: [ALL]`, and `no-new-privileges:true`. Confirm with `docker inspect dayplan`. |
| **Restart policy** | `restart: unless-stopped` brings DayPlan back automatically after reboots or crashes. |
| **Log inspection & rotation** | `docker compose logs -n 100 -f`. Rotation is bounded (`10m × 3` files = max ~30 MB). |
| **Resource monitoring** | `docker stats --no-stream dayplan` (capped at `256m` RAM, `1` CPU, `128` PIDs). |
| **Storage durability** | Prefer an SSD/NVMe over microSD; test restoring a backup tarball to a temporary directory periodically. |
| **Thermal / power** | Use an official/rated power supply and monitor throttling if running heavy builds alongside other services. |
| **Co-hosted services** | Never run `docker system prune -a` blindly if other apps share the Pi. |

---

## Official documentation

*Verification date: 2027-01-01*

- [Raspberry Pi documentation](https://www.raspberrypi.com/documentation/)
- [Docker Engine on Debian](https://docs.docker.com/engine/install/debian/)
- [Tailscale on Linux](https://tailscale.com/kb/1031/install-linux)
- [Caddy documentation](https://caddyserver.com/docs/)
