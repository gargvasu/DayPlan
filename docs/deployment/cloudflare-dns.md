# Cloudflare DNS & TLS Guide

This guide explains how to configure DNS and TLS settings in Cloudflare for DayPlan — both for **private Tailscale deployments** (recommended) and **public internet-facing VPS deployments** (optional).

> **Cloudflare Tunnel is NOT required.** With Tailscale + Caddy DNS-01, no tunnel daemon or inbound port forwarding is needed. With a public VPS, direct HTTPS to Caddy (or optional Cloudflare Proxy with **Full (strict)**) is sufficient.

---

## 1. Domain registration and Cloudflare onboarding

1. Register a domain with any registrar (e.g., `example.com`) and point its authoritative nameservers to Cloudflare (or use Cloudflare Registrar).
2. Add the site in the Cloudflare Dashboard and wait until the zone status is **Active**.

---

## 2. Create DNS records (`A` / `AAAA`)

Go to **DNS → Records** for `example.com` and create the record matching your deployment mode:

### Option A: Private Tailscale deployment (recommended)

| Type | Name | Content | Proxy status | TTL |
| --- | --- | --- | --- | --- |
| `A` | `dayplan` | `100.64.0.10` *(example Tailscale IP — use your server's `tailscale ip -4`)* | **DNS only** (grey cloud) | Auto |
| `AAAA` *(optional)* | `dayplan` | `fd7a:115c:a1e0::10` *(example — use `tailscale ip -6` if desired)* | **DNS only** (grey cloud) | Auto |

**Why DNS only (grey cloud)?** Cloudflare's proxy cannot reach private `100.64.0.0/10` Tailscale IP addresses. In DNS-only mode, Cloudflare simply returns your server's tailnet IP to any device querying DNS, and only devices connected to your tailnet can route to it.

### Option B: Public internet-facing VPS (optional)

| Type | Name | Content | Proxy status | TTL |
| --- | --- | --- | --- | --- |
| `A` | `dayplan` | `203.0.113.10` *(example reserved doc IP — use your VPS IPv4)* | DNS only **or** Proxied | Auto |
| `AAAA` *(optional)* | `dayplan` | `2001:db8::10` *(example reserved doc IP — use your VPS IPv6)* | DNS only **or** Proxied | Auto |

---

## 3. DNS-only vs Proxied (orange cloud)

| Setting | DNS only (grey cloud) | Proxied (orange cloud) |
| --- | --- | --- |
| **Traffic path** | Client → your server directly | Client → Cloudflare edge → your server |
| **Works with Tailscale IPs (`100.64.0.x`)?** | **Yes** | **No** |
| **Hides origin IP from public DNS?** | No | Yes (if origin firewall restricts ingress) |
| **Cloudflare WAF / DDoS layer** | Off | On |
| **Required SSL/TLS mode** | Not applicable (your Caddy handles TLS directly) | **Full (strict)** only |
| **Troubleshooting complexity** | Minimal | Slightly higher (edge caching, timeouts, proxy headers) |

---

## 4. SSL/TLS mode for public proxied domains: **Full (strict)** only

If you enable Cloudflare **Proxied** (orange cloud) for a public VPS:

1. Go to **SSL/TLS → Overview**.
2. Set encryption mode to **Full (strict)**.
3. **Never use Flexible SSL.** Flexible sends unencrypted HTTP between Cloudflare and your origin, breaks origin HTTPS assumptions, can cause redirect loops, and weakens transport security.
4. Ensure Caddy presents a **valid, trusted TLS certificate** for `dayplan.example.com` (Let's Encrypt/ZeroSSL via DNS-01 or HTTP-01, or a Cloudflare Origin CA certificate).

---

## 5. DNS propagation checks

Verify your record resolves as expected:

```bash
dig +short A dayplan.example.com @1.1.1.1
# Private Tailscale: should return your server's 100.64.0.x address
# Public DNS-only:   should return your VPS IP (e.g. 203.0.113.10)
# Public Proxied:    returns Cloudflare edge IPs
```

Propagation for newly added records usually completes within a couple of minutes.

---

## 6. DNS-01 ACME, Certificate Transparency logs, and metadata privacy

When Caddy uses **Cloudflare DNS-01** (`_acme-challenge.dayplan.example.com` TXT record) to obtain a publicly trusted certificate for a **private** Tailscale server, keep these metadata facts in mind:

1. **Certificate Transparency (CT) logs are public:** Every publicly trusted TLS certificate issued by Let's Encrypt or ZeroSSL is permanently logged in public CT logs. That means the hostname `dayplan.example.com` (unless covered by a wildcard `*.example.com` certificate) becomes publicly discoverable.
2. **Public DNS record metadata:** If you publish an `A` record pointing `dayplan.example.com` to `100.64.0.10`, anyone querying DNS can see that the hostname exists and resolves to a Tailscale CGNAT address (though they still **cannot** connect to it without tailnet access).
3. **Mitigation options if hostname privacy matters:**
   - Use a **neutral/non-descriptive subdomain** name.
   - Issue a **wildcard certificate** (`*.example.com`) via DNS-01 so individual subdomain names are not listed in CT logs.
   - Use **split-horizon DNS** (serve the `100.64.0.x` record only inside your tailnet via Tailscale Split DNS or a private DNS server like Pi-hole/CoreDNS while leaving the public DNS zone empty — DNS-01 only needs the temporary `_acme-challenge` TXT record).

---

## 7. Scoped API token checklist (for Caddy DNS-01)

- Use a **custom scoped API Token**, never the Global API Key.
- Grant only:
  - `Zone` → `Zone` → `Read`
  - `Zone` → `DNS` → `Edit`
- Restrict **Zone Resources** to `Specific zone` → `example.com`.
- Store the token in `/etc/caddy/cloudflare.env` (`chmod 0600`) and reference it as `{env.CF_API_TOKEN}` in `Caddyfile`.

---

## Official documentation

*Verification date: 2027-01-01*

- [Cloudflare DNS records guide](https://developers.cloudflare.com/dns/manage-dns-records/how-to/create-dns-records/)
- [Cloudflare proxy status (DNS-only vs Proxied)](https://developers.cloudflare.com/dns/proxy-status/)
- [Cloudflare SSL/TLS Full (strict) mode](https://developers.cloudflare.com/ssl/origin-configuration/ssl-modes/full-strict/)
- [Cloudflare API Tokens](https://developers.cloudflare.com/fundamentals/api/get-started/create-token/)
- [Cloudflare Origin CA certificates](https://developers.cloudflare.com/ssl/origin-configuration/origin-ca/)
