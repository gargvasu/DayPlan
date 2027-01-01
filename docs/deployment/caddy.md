# Caddy HTTPS Reverse Proxy Guide

DayPlan serves plain HTTP on port `8080` and expects a reverse proxy like **Caddy** to terminate TLS on port `443`. This guide covers:

1. Standard Caddy (public HTTP-01 / TLS-ALPN-01)
2. Custom Caddy with the **Cloudflare DNS-01** module (recommended for private Tailscale servers with no open public ports)
3. Host-network vs Docker-network upstream addressing
4. Validation, reloading, certificate persistence, renewal, and troubleshooting

---

## 1. Host Caddy vs Docker Caddy (critical upstream note)

| Where Caddy runs | `reverse_proxy` target | DayPlan Compose `ports:` |
| --- | --- | --- |
| **On the host** (systemd service or Docker `network_mode: host`) | `reverse_proxy 127.0.0.1:8080` | `127.0.0.1:8080:8080` |
| **Inside a separate Docker bridge container** | `reverse_proxy dayplan:8080` | **Omit** host `ports:`; put both containers on a shared Docker network |

Why? Inside a bridge-networked Caddy container, `127.0.0.1` points to **Caddy itself**, not the host or the DayPlan container.

---

## 2. Option A: Standard Caddyfile (public HTTP-01 / TLS-ALPN-01)

Use this on a **public internet-facing VPS** where DNS points to `203.0.113.10` and ports `80`/`443` are reachable from the internet.

```caddyfile
{
    email user@example.com
}

dayplan.example.com {
    reverse_proxy 127.0.0.1:8080

    # Optional: keep request logs clean and avoid leaking sensitive paths/headers
    log {
        output file /var/log/caddy/dayplan.log {
            roll_size 10mb
            roll_keep 5
        }
    }
}
```

Caddy automatically obtains and renews TLS certificates, redirects HTTP to HTTPS, and forwards `X-Forwarded-For` / `X-Forwarded-Proto` / `Host` automatically (no manual `header_up` overrides are normally needed).

---

## 3. Option B: Caddy with Cloudflare DNS-01 (recommended for private tailnet servers)

For a private Raspberry Pi or VPS behind Tailscale with **no public ports open**, DNS-01 obtains valid Let's Encrypt/ZeroSSL certificates via Cloudflare's DNS API.

### 3.1 Build a custom Caddy binary with `caddy-dns/cloudflare`

The standard upstream Caddy binary does **not** include third-party DNS provider plugins. Build one using `xcaddy`:

**On the host (with Go installed):**

```bash
go install github.com/caddyserver/xcaddy/cmd/xcaddy@latest
xcaddy build --with github.com/caddy-dns/cloudflare
sudo mv ./caddy /usr/local/bin/caddy
sudo chmod 0755 /usr/local/bin/caddy
caddy list-modules | grep cloudflare
# Expected: dns.providers.cloudflare
```

**Or build a custom Docker image:**

```dockerfile
FROM caddy:2-builder AS builder
RUN xcaddy build --with github.com/caddy-dns/cloudflare

FROM caddy:2
COPY --from=builder /usr/bin/caddy /usr/bin/caddy
```

### 3.2 Create a scoped Cloudflare API token

In the Cloudflare Dashboard → **My Profile → API Tokens → Create Token** (use the **Edit zone DNS** template):

- **Permissions:**
  - `Zone` → `Zone` → `Read`
  - `Zone` → `DNS` → `Edit`
- **Zone Resources:** `Include` → `Specific zone` → `example.com`

Store the token in a root-protected environment file (never inside `Caddyfile` directly):

```bash
sudo install -d -m 0700 /etc/caddy
printf 'CF_API_TOKEN=REPLACE_WITH_SCOPED_TOKEN\n' | sudo tee /etc/caddy/cloudflare.env >/dev/null
sudo chmod 0600 /etc/caddy/cloudflare.env
```

### 3.3 Write the DNS-01 `Caddyfile`

```caddyfile
{
    email user@example.com
    acme_dns cloudflare {env.CF_API_TOKEN}
}

dayplan.example.com {
    # Bind only to the server's Tailscale IP so Caddy does not accept public traffic
    # (Replace 100.64.0.10 with your server's actual Tailscale IP from `tailscale ip -4`)
    # bind 100.64.0.10

    reverse_proxy 127.0.0.1:8080
}
```

*(Uncommenting `bind 100.64.0.10` provides defense-in-depth alongside `ufw` — just note that Caddy will wait for the Tailscale interface on boot, so configure systemd ordering `After=tailscaled.service` if you use `bind`.)*

### 3.4 Pass `CF_API_TOKEN` via systemd override (host install)

```bash
sudo systemctl edit caddy
```

Add:

```ini
[Service]
EnvironmentFile=/etc/caddy/cloudflare.env
```

---

## 4. Persistent certificate storage

Do **not** lose Caddy's data directory across container recreations, or you risk hitting Let's Encrypt rate limits:

- **Host systemd install:** `/var/lib/caddy/.local/share/caddy` (managed automatically)
- **Docker Compose install:** mount named volumes:
  - `caddy_data:/data` (TLS certificates and private keys — **must persist**)
  - `caddy_config:/config`

Example Caddy Docker Compose snippet (shared network with DayPlan):

```yaml
services:
  caddy:
    build: . # Dockerfile from section 3.1
    restart: unless-stopped
    environment:
      CF_API_TOKEN: ${CF_API_TOKEN:?set in .env}
    ports:
      - "443:443"
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - caddy_data:/data
      - caddy_config:/config
    networks:
      - dayplan-net

volumes:
  caddy_data:
  caddy_config:

networks:
  dayplan-net:
    name: dayplan-net
```

---

## 5. Validate, reload, and verify renewal

```bash
# Validate syntax before reloading
caddy validate --config /etc/caddy/Caddyfile

# Reload cleanly with zero dropped connections (systemd)
sudo systemctl reload caddy

# Inspect certificate details served by Caddy
echo | openssl s_client -servername dayplan.example.com -connect dayplan.example.com:443 2>/dev/null \
  | openssl x509 -noout -subject -issuer -dates

# Check Caddy logs for ACME renewals or upstream errors
sudo journalctl -u caddy -n 100 --no-pager
```

Caddy renews certificates automatically well before expiry (typically around two-thirds through the certificate lifetime). No cron job or certbot timer is needed.

---

## 6. Hostname-change impact (passkeys & Sign in with Apple)

Changing `dayplan.example.com` to a different hostname affects authentication:

1. **WebAuthn passkeys:** Passkeys are cryptographically scoped to `DAYPLAN_RP_ID`. Existing passkeys registered for the old hostname will **not** work on the new hostname. You must update `DAYPLAN_RP_ID` and `DAYPLAN_ORIGIN`, delete `credentials.json` (if no passkeys match the new RP ID), restart DayPlan, and enroll fresh passkeys.
2. **Sign in with Apple:** Update the Return URL in Apple Developer Portal, update `APPLE_REDIRECT_URI` in `/etc/dayplan/secrets/apple_auth.env`, and restart DayPlan.
3. **Installed PWAs:** Re-add the new URL to your Home Screen / Dock (the old icon still points to the old origin).

---

## 7. Troubleshooting

| Symptom | Likely cause & fix |
| --- | --- |
| `502 Bad Gateway` | DayPlan is stopped, still starting, or Caddy (in Docker bridge mode) is proxying to `127.0.0.1:8080` instead of `dayplan:8080`. Test `curl -fsS http://127.0.0.1:8080/healthz` on the host. |
| `module not registered: dns.providers.cloudflare` | You are running the stock Caddy binary instead of the custom `xcaddy` build containing `github.com/caddy-dns/cloudflare`. |
| ACME DNS-01 `403` / authentication error | `CF_API_TOKEN` is missing, expired, or lacks `Zone:Read` + `DNS:Edit` for the specific zone. |
| Origin CSRF error (`403 origin_not_allowed`) | Browser URL does not exactly match `DAYPLAN_ORIGIN` (scheme, hostname, port, no trailing slash). |
| Cert works on Mac, fails on iOS Safari | Check `openssl s_client` above to confirm Caddy serves the full valid chain (not a self-signed internal cert). |

---

## Official documentation

*Verification date: 2027-01-01*

- [Caddy documentation](https://caddyserver.com/docs/)
- [Caddy `reverse_proxy` directive](https://caddyserver.com/docs/caddyfile/directives/reverse_proxy)
- [Caddy Automatic HTTPS](https://caddyserver.com/docs/automatic-https)
- [Caddy DNS-01 / `caddy-dns/cloudflare` module](https://github.com/caddy-dns/cloudflare)
- [Build custom Caddy with `xcaddy`](https://caddyserver.com/docs/build)
