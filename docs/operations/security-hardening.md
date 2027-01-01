# Security Hardening Checklist

Use this checklist when deploying DayPlan for self-hosted personal use.

## Container Runtime Hardening

- [ ] **Distroless non-root image:** Run `gcr.io/distroless/cc-debian12:nonroot` (no shell, no package manager, no Node at runtime).
- [ ] **Explicit non-root UID/GID:** Set `user: "${DAYPLAN_UID:-1000}:${DAYPLAN_GID:-1000}"` (matching ownership of mounted data and secret directories) — or keep the image default `65532:65532` (`nonroot`).
- [ ] **Read-only root filesystem:** Set `read_only: true`. Only `/var/lib/dayplan` (mounted to `/data`) should be writable.
- [ ] **Drop all Linux capabilities:** Set `cap_drop: [ALL]`.
- [ ] **Prevent privilege escalation:** Set `security_opt: ["no-new-privileges:true"]`.
- [ ] **Loopback-only port binding:** Publish `"127.0.0.1:8080:8080"` so the container is reachable only via the local reverse proxy, never directly on `0.0.0.0:8080`.
- [ ] **Bounded resources:** Optionally set `mem_limit` and `cpus` in Compose to bound memory/CPU usage.

## Secrets & Credentials

- [ ] **Separate local credential store:** Keep `DAYPLAN_AUTH_DIR` (`/var/lib/dayplan/auth/credentials.json`) on a protected local host volume — **never** inside Nextcloud/WebDAV.
- [ ] **Strict filesystem permissions:**
  - Secret directories (`/etc/dayplan/secrets`, `/var/lib/dayplan/auth`): mode `0700`, owned by runtime UID/GID.
  - Secret files (`webdav_password`, `apple_auth.env`, `apple_signin.p8`, `credentials.json`): mode `0600`, owned by runtime UID/GID.
- [ ] **Read-only secret mounts:** Mount `/etc/dayplan/secrets:/run/secrets:ro` into the container.
- [ ] **Pass secrets by file, not env vars:** Use `DAYPLAN_WEBDAV_PASSWORD_FILE` and `DAYPLAN_APPLE_CONFIG_FILE` rather than embedding raw passwords or private keys in Compose YAML or environment variables.
- [ ] **Dedicated WebDAV service account:** If using Nextcloud, use a dedicated account with a scoped app password and access only to DayPlan's namespace — never your personal primary credentials.
- [ ] **Environments separated:** Never share credential stores, WebDAV namespaces, RP IDs, or Apple keys between dev, integration, and production instances.

## Backups

- [ ] **Back up planner data and `credentials.json`** regularly (mode `0600` archives, encrypted at rest if stored off-host).
- [ ] **Exclude secrets from routine backups:** Do not bundle `/etc/dayplan/secrets` (`apple_signin.p8`, `apple_auth.env`, WebDAV password) into general backups unless you have a deliberate encrypted secret-management policy. Rotating a lost `.p8` key or app password is safer than leaking long-lived credentials.
- [ ] **Test restore periodically** into an isolated directory, never over your live volume.

## Reverse Proxy & Transport Security

- [ ] **HTTPS only** for any non-loopback deployment (`DAYPLAN_ORIGIN=https://dayplan.example.com`, `DAYPLAN_RP_ID=dayplan.example.com`).
- [ ] **Never cache `/api/*`, `/healthz`, `/sw.js`, `/index.html`, or `/manifest.webmanifest`** at the proxy or CDN layer.
- [ ] **Preserve security headers emitted by DayPlan:**
  - `Content-Security-Policy`
  - `X-Content-Type-Options: nosniff`
  - `X-Frame-Options: DENY`
  - `Referrer-Policy: same-origin`
  - `Cache-Control: no-store` on `/api/*`
- [ ] **Enable HSTS** at the reverse proxy once HTTPS is verified (see `examples/caddy/Caddyfile.standard`).
- [ ] **Never disable Origin checks or cookie flags:** Keep `__Host-dayplan_session` (`Secure; HttpOnly; SameSite=Lax; Path=/`).

## First-Run Enrollment & Auth Safety

- [ ] Enroll your first passkey promptly after first start so the one-time setup code logged at `warn` level expires immediately.
- [ ] Restrict access to container logs (`docker logs`) while enrollment is open.
- [ ] Keep at least one passkey enrolled at all times (DayPlan also blocks unlinking Apple if no passkeys remain).
- [ ] Rotate the WebDAV app password and Apple signing key immediately if compromise is suspected.

## Private vs. Public Exposure

- DayPlan is a **single-owner** application with passkey authentication (and optional Sign in with Apple).
- Even though auth is enforced on every data route, prefer **private network exposure** (e.g., VPN/overlay network or private LAN with DNS-01 TLS via `examples/caddy/Caddyfile.cloudflare-dns`) unless you specifically need direct public internet access.
- If exposing publicly, monitor reverse-proxy access logs, keep host OS/Docker/Caddy patched, and consider IP/rate limits at the proxy layer.

## Repository & Supply Chain Hygiene

- [ ] Run `make secrets-check` before pushing changes (checks `.dockerignore`, tracked/staged paths, and redacted secret patterns).
- [ ] Pin dependencies via committed `Cargo.lock` and `web/pnpm-lock.yaml`, and build with `--locked` / `--frozen-lockfile`.
- [ ] Run periodic vulnerability audits (e.g., `cargo audit` and `pnpm --dir web audit`) when updating dependencies.
- [ ] Rebuild images from pinned Git commits so base OS and distroless security patches are picked up.
