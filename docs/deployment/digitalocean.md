# DigitalOcean Droplet (and Generic Linux VPS) Deployment Guide

This guide covers deploying DayPlan on a DigitalOcean Droplet (or any equivalent Ubuntu/Debian Linux VPS). It supports two access modes:

1. **Private Tailscale access (recommended default):** No public HTTP/HTTPS ports open on the VPS firewall; only your Tailscale devices can reach DayPlan.
2. **Public internet-facing HTTPS (optional):** Exposed on port `443` via Caddy (or behind Cloudflare Proxy with **Full (strict)** TLS). Read [public-vs-private.md](public-vs-private.md) before choosing this mode.

> **Compatibility & licensing notes:**
> - **Platform status:** Linux ARM64 Docker builds are verified; standard x86_64 Linux VPS deployments are **expected compatible** (portable Rust build without `target-cpu=native`, standard Docker Compose).
> - **Licensing:** DayPlan is licensed under **PolyForm Noncommercial 1.0.0** (source-available, not OSI-approved open source). Renting a VPS solely for personal self-hosting does **not** by itself constitute commercial use. See [../licensing.md](../licensing.md).
> - **Sizing:** DayPlan runs comfortably in a `256 MB` container memory limit at runtime, though building the Rust + frontend image **on the VPS itself** benefits from extra RAM (or swap) compared to pulling a pre-built image. Check current Droplet plans and pricing directly on DigitalOcean's website — no pricing figures are quoted here.

---

## 1. Create the Droplet (or VPS)

- **OS image:** Ubuntu LTS or Debian Stable (64-bit)
- **Authentication:** Upload your **SSH public key** during creation (avoid password auth)
- **Optional:** Enable DigitalOcean Cloud Firewall (mirror the rules in Section 5) and automated Droplet backups/snapshots if desired

Note the server's public IPv4 address (this guide uses the documentation placeholder `203.0.113.10`).

---

## 2. Initial server setup (SSH keys, non-root admin user)

Connect as `root` once:

```bash
ssh root@203.0.113.10
```

Create a non-root admin user (`adminuser` is an example placeholder) and copy your SSH authorized keys:

```bash
adduser adminuser
usermod -aG sudo adminuser
rsync --archive --chown=adminuser:adminuser ~/.ssh /home/adminuser
```

Open a **second** terminal and verify you can log in and use `sudo` as the new user before disabling root login:

```bash
ssh adminuser@203.0.113.10
sudo -v
```

Harden SSH (`/etc/ssh/sshd_config.d/99-hardening.conf`):

```bash
sudo tee /etc/ssh/sshd_config.d/99-hardening.conf >/dev/null <<'EOF'
PermitRootLogin no
PasswordAuthentication no
KbdInteractiveAuthentication no
PubkeyAuthentication yes
EOF

sudo sshd -t && sudo systemctl reload ssh
```

*(On Debian/older Ubuntu where the service is named `sshd`, use `sudo systemctl reload sshd`.)*

---

## 3. Updates, automatic security patches, and clock sync

```bash
sudo apt update && sudo apt upgrade -y
sudo apt install -y ca-certificates curl git gnupg ufw unattended-upgrades
sudo dpkg-reconfigure -plow unattended-upgrades
timedatectl status
```

Confirm NTP (`System clock synchronized: yes`) — required for TLS, WebAuthn, and optional Sign in with Apple JWT generation.

---

## 4. Install Docker Engine and Compose plugin

For **Ubuntu** (replace `ubuntu` with `debian` in both URLs if running Debian):

```bash
sudo install -m 0755 -d /etc/apt/keyrings
curl -fsSL https://download.docker.com/linux/ubuntu/gpg | sudo gpg --dearmor -o /etc/apt/keyrings/docker.gpg
sudo chmod a+r /etc/apt/keyrings/docker.gpg

echo \
  "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] https://download.docker.com/linux/ubuntu \
  $(. /etc/os-release && echo "$VERSION_CODENAME") stable" | \
  sudo tee /etc/apt/sources.list.d/docker.list > /dev/null

sudo apt update
sudo apt install -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
sudo systemctl enable --now docker
```

Verify:

```bash
docker --version && docker compose version
```

---

## 5. Configure the firewall (`ufw`)

Choose **one** profile below.

### Profile A: Private Tailscale-only (recommended default)

Install Tailscale first so you have your tailnet connection ready:

```bash
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up
tailscale ip -4
# Example output in Tailscale CGNAT range: 100.64.0.x
```

Configure `ufw` to allow **no public web ports** (only SSH and HTTPS over `tailscale0`):

```bash
sudo ufw default deny incoming
sudo ufw default allow outgoing
sudo ufw allow OpenSSH
sudo ufw allow in on tailscale0 to any port 443 proto tcp
sudo ufw enable
sudo ufw status verbose
```

*(Once you verify SSH over Tailscale works reliably, you can optionally remove the public `OpenSSH` rule and allow SSH only on `tailscale0`.)*

### Profile B: Public internet-facing (optional)

Before enabling public ports, read [public-vs-private.md](public-vs-private.md) and accept the added operational and security responsibilities.

```bash
sudo ufw default deny incoming
sudo ufw default allow outgoing
sudo ufw allow OpenSSH
sudo ufw allow 80/tcp
sudo ufw allow 443/tcp
sudo ufw enable
sudo ufw status verbose
```

*(If you use Cloudflare DNS-01 only, port `80/tcp` is not needed for ACME validation. If you proxy through Cloudflare, consider restricting `443/tcp` to Cloudflare IP ranges or using a DigitalOcean Cloud Firewall.)*

---

## 6. Clone DayPlan, prepare directories, and build

```bash
sudo mkdir -p /opt/dayplan
sudo chown "$USER":"$USER" /opt/dayplan
git clone https://github.com/<owner>/<repo>.git /opt/dayplan
cd /opt/dayplan

sudo install -d -o 65532 -g 65532 -m 0700 /var/lib/dayplan/storage
sudo install -d -o 65532 -g 65532 -m 0700 /var/lib/dayplan/auth
sudo install -d -o 65532 -g 65532 -m 0700 /etc/dayplan/secrets
sudo install -d -m 0755 /var/backups/dayplan
```

Build the image (use `CARGO_BUILD_JOBS=2` on smaller Droplets to avoid OOM during compilation; if compilation hits memory limits on a small VPS, add a temporary swap file or build on another machine with the same architecture):

```bash
DOCKER_BUILDKIT=1 docker build \
  --build-arg RUST_VERSION="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)" \
  --build-arg NODE_MAJOR="$(tr -d '[:space:]' < .node-version)" \
  --build-arg CARGO_BUILD_JOBS=2 \
  -t dayplan:local .
docker tag dayplan:local "dayplan:$(git rev-parse --short HEAD)"
```

---

## 7. Create `compose.yaml` and start DayPlan

Create `/opt/dayplan/compose.yaml` using the **Local storage** or **WebDAV storage** template from [docker-compose.md](docker-compose.md), setting:

- `DAYPLAN_RP_ID: "dayplan.example.com"`
- `DAYPLAN_ORIGIN: "https://dayplan.example.com"`
- `DAYPLAN_TIMEZONE: "UTC"` (or your IANA timezone)
- `ports: ["127.0.0.1:8080:8080"]` (loopback only — never expose `8080` publicly)

Start and verify health:

```bash
cd /opt/dayplan
docker compose up -d
docker compose ps
curl -fsS http://127.0.0.1:8080/healthz
# Expected: ok
```

---

## 8. DNS, Caddy HTTPS, and custom domain

- **Private Tailscale mode (recommended):**
  - Point `dayplan.example.com` `A` record to the VPS's Tailscale IP (`100.64.0.x` example) in Cloudflare as **DNS only** (grey cloud).
  - Use Caddy built with `github.com/caddy-dns/cloudflare` for DNS-01 TLS — no inbound port `80` or public `443` needed. See [caddy.md](caddy.md) and [cloudflare-dns.md](cloudflare-dns.md).
  - Alternatively, use Tailscale MagicDNS + `tailscale serve` without a custom domain (see [tailscale.md](tailscale.md)).
- **Public internet-facing mode (optional):**
  - Point `dayplan.example.com` `A` record to `203.0.113.10` (and `AAAA` if IPv6 is configured).
  - Use standard Caddy (`reverse_proxy 127.0.0.1:8080`) for automatic HTTP-01/TLS-ALPN-01 certificates.
  - If enabling Cloudflare Proxy (orange cloud), set SSL/TLS mode to **Full (strict)** — never **Flexible**. See [cloudflare-dns.md](cloudflare-dns.md).

Verify HTTPS:

```bash
curl -fsS https://dayplan.example.com/healthz
# Expected: ok
```

---

## 9. First passkey enrollment (and optional Sign in with Apple)

Fetch the one-time setup code immediately after launch:

```bash
docker compose logs | grep "FIRST-RUN SETUP"
```

> **Public VPS warning:** Do **not** leave a newly started public VPS waiting at the setup screen. Enroll your first passkey right away (or keep port 443 blocked until enrollment completes) so the setup code expires.

Optional **Sign in with Apple**:
1. Configure a Services ID (`com.example.dayplan.web`), Return URL (`https://dayplan.example.com/api/auth/apple/callback`), and `.p8` key in Apple Developer Portal.
2. Place `apple_signin.p8` and `apple_auth.env` in `/etc/dayplan/secrets/` (`chown 65532:65532`, `chmod 0600`).
3. Uncomment `DAYPLAN_APPLE_CONFIG_FILE: "/run/secrets/apple_auth.env"` in `compose.yaml` and run `docker compose up -d`.
4. Link Apple inside DayPlan Settings (requires passkey reauthentication). See [../configuration.md](../configuration.md#sign-in-with-apple-config-file).

---

## 10. Install the PWA

Open `https://dayplan.example.com` in Safari (iOS/macOS) or Chrome/Edge and install to Home Screen / Dock. See [../safari-compatibility.md](../safari-compatibility.md) for older iOS Safari notes.

---

## 11. Backups

Create compressed archives of `/var/lib/dayplan/storage` and `/var/lib/dayplan/auth`:

```bash
sudo tar -czf "/var/backups/dayplan/dayplan-$(date -u +%Y%m%dT%H%M%SZ).tar.gz" \
  -C /var/lib/dayplan storage auth
sudo chmod 0600 /var/backups/dayplan/dayplan-*.tar.gz
```

Copy encrypted backups off the VPS (e.g., to your home machine or encrypted object storage) so losing the Droplet does not lose your planner data or passkeys.

---

## 12. Upgrades and rollback

```bash
cd /opt/dayplan
docker tag dayplan:local dayplan:previous
sudo tar -czf "/var/backups/dayplan/dayplan-pre-update-$(date -u +%Y%m%dT%H%M%SZ).tar.gz" \
  -C /var/lib/dayplan storage auth
sudo chmod 0600 /var/backups/dayplan/dayplan-pre-update-*.tar.gz

git fetch origin
git pull --ff-only
DOCKER_BUILDKIT=1 docker build \
  --build-arg RUST_VERSION="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)" \
  --build-arg NODE_MAJOR="$(tr -d '[:space:]' < .node-version)" \
  --build-arg CARGO_BUILD_JOBS=2 \
  -t dayplan:local .
docker compose up -d
docker compose ps
```

Rollback if needed:

```bash
docker tag dayplan:previous dayplan:local
docker compose up -d
```

---

## Official documentation

*Verification date: 2027-01-01*

- [DigitalOcean Droplets documentation](https://docs.digitalocean.com/products/droplets/)
- [DigitalOcean Initial Server Setup (Ubuntu)](https://www.digitalocean.com/community/tutorials/initial-server-setup-with-ubuntu)
- [DigitalOcean Cloud Firewalls](https://docs.digitalocean.com/products/networking/firewalls/)
- [Docker Engine on Ubuntu](https://docs.docker.com/engine/install/ubuntu/)
- [Tailscale on Linux](https://tailscale.com/kb/1031/install-linux)
- [Caddy documentation](https://caddyserver.com/docs/)
