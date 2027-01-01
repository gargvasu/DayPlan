# Tailscale Private Networking Guide

Tailscale is the **recommended way** to access a self-hosted DayPlan instance remotely. It builds an encrypted WireGuard mesh (tailnet) across your devices so neither DayPlan nor Caddy needs to be exposed to the public internet.

---

## Architecture

### ASCII overview

```text
  [Phone / Laptop]                         [your-server: Pi or VPS]
  Tailscale client                         Tailscale daemon (tailscaled)
  100.64.0.x (tailnet)  === WireGuard ===> 100.64.0.y (tailnet)
                                                 |
                                                 v  (port 443 on tailscale0)
                                           [Caddy Reverse Proxy]
                                           Valid HTTPS cert for
                                           dayplan.example.com
                                                 |
                                                 v  (127.0.0.1:8080 HTTP)
                                           [DayPlan Container]
                                           non-root, read-only rootfs
```

### Mermaid diagram

```mermaid
flowchart LR
    subgraph Devices["Your Personal Devices"]
        Phone["iPhone / iPad\n(Safari PWA + Tailscale)"]
        Laptop["Laptop\n(Browser + Tailscale)"]
    end

    subgraph Tailnet["Encrypted Tailscale Tailnet (100.64.0.0/10 example range)"]
        Mesh["WireGuard Mesh\n(no public ingress ports)"]
    end

    subgraph Server["your-server (Raspberry Pi or VPS)"]
        Caddy["Caddy\nHTTPS :443 on tailscale0"]
        App["DayPlan Container\n127.0.0.1:8080"]
    end

    Phone --> Mesh
    Laptop --> Mesh
    Mesh -->|"https://dayplan.example.com"| Caddy
    Caddy -->|"http://127.0.0.1:8080"| App
```

*(Note: `100.64.0.0/10` is the RFC 6598 CGNAT range used by Tailscale for tailnet IPv4 addresses; `100.64.0.x` is an example placeholder.)*

---

## 1. Create a Tailscale account and tailnet

1. Sign up at [Tailscale](https://tailscale.com/) using an identity provider protected by **strong MFA or passkeys**.
2. Review your tailnet settings in the Admin Console (DNS, MagicDNS, HTTPS certificates if using `tailscale serve`).

---

## 2. Install Tailscale on the server (`your-server`)

On Debian / Ubuntu / Raspberry Pi OS:

```bash
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up
```

Follow the printed URL to authorize the machine in your tailnet. Verify connectivity and note its tailnet IPv4 address:

```bash
tailscale status
tailscale ip -4
```

*(Optionally disable key expiry for headless server nodes in the Admin Console if you do not want to re-authenticate the server periodically.)*

---

## 3. Install Tailscale on client devices

Install the official Tailscale client on every device that will access DayPlan:

- **iOS / iPadOS / macOS:** App Store (or official macOS installer from Tailscale)
- **Windows / Linux / Android:** [Tailscale Download](https://tailscale.com/download)

Confirm your phone or laptop can reach the server over the tailnet:

```bash
tailscale ping your-server
```

---

## 4. Access controls (grants / ACLs)

By default, Tailscale tailnets allow devices owned by the same user to reach each other. If you tag your server (e.g., `tag:dayplan`) or share a tailnet with other users, restrict access explicitly to port `443` using **grants** (Tailscale's modern access-control model) in your tailnet policy file:

```json
{
  "grants": [
    {
      "src": ["user@example.com"],
      "dst": ["tag:dayplan"],
      "ip": ["tcp:443"]
    }
  ]
}
```

*(If your tailnet still uses legacy `acls`, check the [Tailscale grants docs](https://tailscale.com/kb/1324/grants) for migration syntax. Replace `user@example.com` and `tag:dayplan` with your own identity and tag.)*

---

## 5. Choosing an HTTPS mode: MagicDNS vs Serve vs Funnel vs Custom-Domain Caddy

Do **not** confuse **Tailscale Serve** (private tailnet-only) with **Tailscale Funnel** (public internet). **Funnel is NOT required for DayPlan.**

| Approach | Reachable by | Certificate | Hostname format | Notes |
| --- | --- | --- | --- | --- |
| **Custom domain + Caddy + DNS-01** *(recommended for flexibility)* | Tailnet only (DNS points to `100.64.0.x`, firewall allows `tailscale0:443`) | Let's Encrypt / ZeroSSL via Cloudflare DNS-01 | `dayplan.example.com` | Decouples your passkey RP ID & Apple Redirect URI from Tailscale's generated domain; works seamlessly with Cloudflare DNS |
| **Tailscale Serve + MagicDNS** *(simplest, zero domain needed)* | Tailnet only | Managed automatically by Tailscale HTTPS | `your-server.<tailnet>.ts.net` | No domain purchase or Caddy needed. Run `sudo tailscale serve --bg 8080`. Hostname changes if you rename the machine or tailnet |
| **Tailscale Funnel** *(NOT recommended)* | **Public internet** | Managed automatically by Tailscale | `your-server.<tailnet>.ts.net` | Exposes your server publicly through Tailscale's ingress relays. **Not required** for DayPlan; avoid unless you intentionally want public access |
| **MagicDNS plain HTTP** | Tailnet only | None | `http://your-server.<tailnet>.ts.net:8080` | **Will NOT work for DayPlan** — passkeys and `__Host-` session cookies strictly require HTTPS outside `localhost`/`127.0.0.1` |

### Quick setup for Tailscale Serve (private, no custom domain)

1. Enable **MagicDNS** and **HTTPS Certificates** in the Tailscale Admin Console.
2. Start DayPlan with:
   - `DAYPLAN_RP_ID=your-server.<tailnet>.ts.net`
   - `DAYPLAN_ORIGIN=https://your-server.<tailnet>.ts.net`
3. Run:
   ```bash
   sudo tailscale serve --bg 8080
   tailscale serve status
   ```
4. To turn it off later:
   ```bash
   sudo tailscale serve reset
   ```

*(Do **not** run `tailscale funnel` — `serve` stays strictly inside your tailnet.)*

---

## 6. Passkey and Sign in with Apple hostname implications

- **Passkeys (`WebAuthn`) are bound to `DAYPLAN_RP_ID` (exact hostname).** If you start on `your-server.<tailnet>.ts.net` and later switch to `dayplan.example.com`, existing passkeys registered under the old hostname will **not** work on the new hostname — you must enroll new passkeys (delete `credentials.json` and restart if no passkey matches the new RP ID).
- **Sign in with Apple** requires an exact registered Return URL (`APPLE_REDIRECT_URI=https://dayplan.example.com/api/auth/apple/callback`) and domain verification in Apple Developer Portal. Using a **custom domain with Caddy DNS-01** makes Sign in with Apple straightforward and keeps the hostname under your control.
- **No inbound internet needed for Sign in with Apple:** The browser completes the `form_post` callback directly to your tailnet HTTPS address; only the server needs outbound HTTPS to `appleid.apple.com`.

---

## 7. Troubleshooting

| Symptom | What to check |
| --- | --- |
| `https://dayplan.example.com` times out on phone | Confirm Tailscale is **Connected** on both phone and server; run `tailscale ping your-server`. |
| Works in browser on Mac, fails on iOS | Check iOS Tailscale VPN toggle, Private Relay / custom DNS overrides, and confirm `nslookup dayplan.example.com` returns `100.64.0.x` (not a stale cached address). |
| Works with `curl` on server, fails from tailnet | Verify `ufw` allows `443/tcp` on `tailscale0`: `sudo ufw status verbose`. |
| Certificate error on `*.ts.net` | Ensure HTTPS Certificates are enabled in Tailscale Admin Console and check `tailscale serve status`. |
| Passkey prompt rejected / `origin_not_allowed` | Verify `DAYPLAN_ORIGIN` and `DAYPLAN_RP_ID` match the exact HTTPS URL in your browser address bar (no trailing slash, exact hostname). |
| Tailscale Serve accidentally exposed publicly | Run `tailscale funnel status`; if enabled, run `sudo tailscale funnel reset` and configure `tailscale serve` instead. |

---

## Official documentation

*Verification date: 2027-01-01*

- [Install Tailscale on Linux](https://tailscale.com/kb/1031/install-linux)
- [Tailscale Serve (private tailnet sharing)](https://tailscale.com/kb/1312/serve)
- [Tailscale Funnel (public internet sharing)](https://tailscale.com/kb/1223/funnel)
- [Tailscale Grants (access control)](https://tailscale.com/kb/1324/grants)
- [Tailscale MagicDNS](https://tailscale.com/kb/1081/magicdns)
- [Enabling HTTPS certificates in Tailscale](https://tailscale.com/kb/1153/enabling-https)
