# Deployment Overview

DayPlan is designed to run as a single hardened container behind an HTTPS reverse proxy, with clean separation between **compute** (where the DayPlan process runs), **network access** (private tailnet vs public internet), and **storage** (local filesystem or WebDAV such as Nextcloud).

> **Licensing note:** DayPlan is licensed under **PolyForm Noncommercial 1.0.0** (source-available, **not** OSI-approved open source). Running DayPlan on personally owned hardware or on a rented VPS solely for personal self-hosting is permitted. See [../licensing.md](../licensing.md).

---

## Supported deployment topologies

| Topology | Compute | Network access | Storage | Recommended guide |
| --- | --- | --- | --- | --- |
| **Local evaluation** | Mac / Linux / WSL2 | `127.0.0.1` only (`http://localhost:8080`) | Ephemeral or local dir | [../getting-started.md](../getting-started.md) |
| **Home server (private)** | Raspberry Pi / ARM64 or x86_64 Linux box | Tailscale tailnet + Caddy HTTPS (no router port forwarding) | Local NVMe/SSD volume or WebDAV | [raspberry-pi.md](raspberry-pi.md) |
| **Cloud VPS (private)** | DigitalOcean Droplet or generic Linux VPS | Tailscale tailnet + Caddy HTTPS (public firewall denies 80/443) | Local VPS volume or remote WebDAV | [digitalocean.md](digitalocean.md) |
| **Cloud VPS (public, optional)** | DigitalOcean Droplet or generic Linux VPS | Public HTTPS (443) via Caddy (or Cloudflare Proxy Full (strict)) | Local VPS volume or remote WebDAV | [digitalocean.md](digitalocean.md), [public-vs-private.md](public-vs-private.md) |
| **Split compute & storage** | Any Linux host / VPS / Pi | Private tailnet or public HTTPS | Remote Nextcloud WebDAV over HTTPS | [docker-compose.md](docker-compose.md) |

---

## Reference architecture

```mermaid
flowchart LR
    subgraph Client["User Devices (Browser / iOS PWA)"]
        Phone["Phone / Laptop"]
    end

    subgraph Access["Network Layer"]
        TS["Tailscale Tailnet\n(100.64.0.x, recommended)"]
        Pub["Public Internet\n(optional, higher risk)"]
    end

    subgraph Host["Linux Host (Raspberry Pi or Cloud VPS)"]
        Caddy["Caddy Reverse Proxy\nHTTPS :443 -> 127.0.0.1:8080"]
        App["DayPlan Container\nnon-root, read-only rootfs\n0.0.0.0:8080"]
        AuthVol[("/var/lib/dayplan/auth\ncredentials.json")]
        SecVol[("/etc/dayplan/secrets\nRO mount -> /run/secrets")]
        LocalVol[("/var/lib/dayplan/storage\n(local mode)")]
    end

    subgraph Remote["Optional Remote Storage"]
        WebDAV["WebDAV / Nextcloud\nhttps://storage.example.com"]
    end

    Phone -->|"Private HTTPS"| TS
    Phone -.->|"Optional public HTTPS"| Pub
    TS --> Caddy
    Pub -.-> Caddy
    Caddy -->|"HTTP loopback"| App
    App --> AuthVol
    App --> SecVol
    App --> LocalVol
    App -.->|"DAYPLAN_STORAGE=webdav"| WebDAV
```

### Key architectural boundaries

1. **Loopback-only app container:** DayPlan listens on HTTP port `8080` inside the container and is published only on `127.0.0.1:8080` on the host (or an internal Docker network). Never expose port `8080` directly to the internet — passkeys and `__Host-` session cookies require HTTPS.
2. **Auth credentials always stay local:** `DAYPLAN_AUTH_DIR/credentials.json` is never stored on WebDAV/Nextcloud.
3. **Secrets stay out of Git and env vars:** WebDAV passwords and optional Sign in with Apple keys live in `/etc/dayplan/secrets` (`0700` dir, `0600` files) mounted read-only at `/run/secrets`.
4. **Compute and storage are independent:** You can run DayPlan on a small VPS or Raspberry Pi with local disk storage (simple, low latency, zero external dependency) or point `DAYPLAN_STORAGE=webdav` at a separate WebDAV server. Always keep regular encrypted off-host backups of `/var/lib/dayplan`.

---

## Documentation index

| Guide | Purpose |
| --- | --- |
| [../getting-started.md](../getting-started.md) | Quick local evaluation and first-run passkey setup code flow |
| [../configuration.md](../configuration.md) | Complete reference for `DAYPLAN_*` env vars and `APPLE_*` config keys |
| [docker-compose.md](docker-compose.md) | Generic Docker Compose templates (local storage and WebDAV storage) |
| [raspberry-pi.md](raspberry-pi.md) | End-to-end 17-step Raspberry Pi / ARM64 Linux deployment guide |
| [digitalocean.md](digitalocean.md) | End-to-end DigitalOcean Droplet / generic Linux VPS guide (private & public) |
| [tailscale.md](tailscale.md) | Private networking with Tailscale, MagicDNS, Serve vs Funnel, and Caddy |
| [caddy.md](caddy.md) | Caddy reverse proxy, automatic TLS, Cloudflare DNS-01, troubleshooting |
| [cloudflare-dns.md](cloudflare-dns.md) | Cloudflare DNS records, DNS-only vs proxied, Full (strict) TLS, DNS-01 privacy |
| [public-vs-private.md](public-vs-private.md) | Comparison matrix, threat model, security checklist, single-owner limitations |

---

## Official upstream documentation

*Verification date: 2027-01-01*

- [Docker Engine & Compose documentation](https://docs.docker.com/)
- [Raspberry Pi documentation](https://www.raspberrypi.com/documentation/)
- [DigitalOcean Droplets documentation](https://docs.digitalocean.com/products/droplets/)
- [Tailscale documentation](https://tailscale.com/kb/)
- [Caddy documentation](https://caddyserver.com/docs/)
- [Cloudflare DNS & SSL/TLS documentation](https://developers.cloudflare.com/)
