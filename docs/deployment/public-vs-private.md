# Public vs Private Deployment

DayPlan is built as a **single-owner personal planner**. You can run it privately inside a Tailscale tailnet (recommended) or expose it to the public internet over HTTPS. This page compares both models honestly so you can pick the right trade-off.

---

## Side-by-side comparison

| Dimension | Private tailnet-only (recommended) | Public internet-facing (optional) |
| --- | --- | --- |
| **Who can reach port 443?** | Only authenticated devices on your Tailscale tailnet | Anyone on the internet (bots, scanners, attackers) |
| **Router port forwarding / VPS 80/443** | Not required (no public ingress ports open) | Required (or Cloudflare Proxy / Tunnel) |
| **Attack surface** | Minimal — unauthenticated internet traffic never reaches Caddy or DayPlan | Full public web exposure — TLS stack, Caddy, HTTP parser, auth endpoints, and rate limits face internet traffic |
| **Zero-day / vulnerability blast radius** | Greatly reduced (requires tailnet compromise first) | Immediate exposure if an unpatched flaw exists in proxy, runtime, or app |
| **DDoS / credential-stuffing / setup-code probing** | Not reachable from the internet | Mitigated partially by auth & lockouts, but HTTP floods can exhaust resources without a WAF/CDN |
| **Works on every personal device?** | Yes, anywhere Tailscale is installed (iOS, macOS, Linux, Windows, Android) | Yes, without installing a VPN client |
| **Shareable / guest / locked-down work devices** | Harder if you cannot install Tailscale on a managed device | Works in any standard browser |
| **First-run setup code risk** | Low — only reachable from your tailnet | Higher — enroll immediately before leaving an exposed instance running |
| **Passkeys (`WebAuthn`)** | Works identically over HTTPS (`https://dayplan.example.com`) | Works identically over HTTPS |
| **Sign in with Apple** | Works if your browser reaches `https://dayplan.example.com` and the server has outbound HTTPS to `appleid.apple.com` | Works directly |
| **DNS / Certificate Transparency metadata** | Custom domain certs via ACME still publish the hostname to CT logs (public DNS metadata) | Same (plus public A/AAAA records point to your server or proxy IP) |
| **Operational burden** | Low (keep OS, Docker, Caddy, Tailscale, DayPlan updated) | Higher (aggressive patching, firewall tuning, monitoring, log review, optional CDN/WAF) |

---

## Threat model summary

### What private tailnet access protects against

- Automated vulnerability scanners and exploit bots targeting Caddy or DayPlan
- Unauthenticated reachability to `/healthz`, the SPA bundle, or `/api/auth/*`
- Setup-code brute-forcing or denial-of-service against the 10-attempt enrollment lockout from random internet IPs
- Accidental exposure of a misconfigured reverse proxy or open debug port

### What private tailnet access does **not** eliminate

- **Compromised client device:** If your phone or laptop is compromised, the attacker already has your browser session and tailnet access.
- **Compromised host / server root access:** Host administrators can read `credentials.json`, local storage, and secret files.
- **Compromised Tailscale account:** Protect your identity provider with strong MFA/passkeys and review Tailscale grants/ACLs regularly.
- **Certificate Transparency logs:** Publicly trusted Let's Encrypt certificates for `dayplan.example.com` are recorded publicly in CT logs even when DNS points to a private `100.64.0.x` address. Use a neutral subdomain if hostname privacy matters.

---

## Security checklist

### Baseline (both private and public)

- [ ] Run DayPlan as non-root (`65532:65532` or dedicated unprivileged UID/GID)
- [ ] Keep `read_only: true`, `cap_drop: [ALL]`, and `no-new-privileges:true`
- [ ] Publish DayPlan on `127.0.0.1:8080:8080` only — never directly to `0.0.0.0`
- [ ] Terminate HTTPS in Caddy (or Tailscale Serve) — never plain HTTP outside `localhost`
- [ ] Enroll your first passkey immediately after first launch so the one-time setup code expires
- [ ] Keep `/etc/dayplan/secrets` at mode `0700` (files `0600`), mounted read-only
- [ ] Store `DAYPLAN_AUTH_DIR` on local persistent disk, never on WebDAV
- [ ] Use a dedicated service account and isolated folder if `DAYPLAN_STORAGE=webdav`
- [ ] Enable automatic OS security updates (`unattended-upgrades`) and NTP clock sync
- [ ] Configure regular encrypted off-host backups and test a restore periodically

### Additional requirements if going public

- [ ] Lock down host firewall (`ufw` / cloud firewall) to SSH (key-only, restricted source IPs if possible) and TCP `443` (plus `80` only if using HTTP-01)
- [ ] Disable SSH password authentication and root SSH login
- [ ] If proxying through Cloudflare, enforce **Full (strict)** SSL/TLS — never Flexible
- [ ] Monitor Caddy and DayPlan logs for repeated `401`/`403`/`429` responses or unexpected restarts
- [ ] Subscribe to security advisories for Rust dependencies, Debian/Ubuntu, Docker, Caddy, and your DNS/cloud provider
- [ ] Never run `dayplan-server` on the public internet with an unfinished first-run setup (register your passkey via SSH tunnel or private interface first)
- [ ] Accept that DayPlan is **not** designed as a multi-tenant internet service

---

## Single-owner design limitations

DayPlan intentionally optimizes for simplicity and minimal moving parts rather than enterprise multi-tenancy:

1. **Single owner only:** One credential store, one set of tasks, no multi-user accounts, teams, or RBAC.
2. **In-memory sessions:** Restarting the container logs you out of active sessions (passkeys remain intact in `credentials.json`).
3. **No built-in rate-limiting WAF or geo-blocking:** DayPlan enforces bounded concurrency (`64` in-flight `/api` requests), bounded request bodies, and a setup-code attempt lockout (`10` tries / 15 min), but it does not ship a full internet-facing WAF or DDoS protection layer.
4. **No remote account recovery:** Losing all passkeys (and optional Apple link) requires host filesystem access to delete `credentials.json` and restart.
5. **Single-process architecture:** There is no active-active clustering or horizontal autoscaling.
6. **External security audit:** DayPlan is a personal source-available project under PolyForm Noncommercial 1.0.0; it has not undergone a third-party commercial penetration test.

---

## Recommendation

For almost every personal self-hoster, **private tailnet-only access via Tailscale + Caddy HTTPS** (on either a Raspberry Pi at home or a small Linux VPS) gives the best balance of security, convenience, and low maintenance. Consider public HTTPS only if you genuinely need browser access from devices where Tailscale cannot be installed — and follow every additional item in the checklist above.
