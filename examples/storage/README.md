# Example Deployment & Configuration Templates

These templates contain **placeholder values only** — never real domains, usernames, passwords, keys, or host-specific paths. Copy them outside the Git repository before customizing them for your server (for example, into `/opt/dayplan` and `/etc/dayplan/secrets`).

## Contents

- [`../docker-compose/compose.local.yml`](../docker-compose/compose.local.yml) — Hardened single-container deployment using local filesystem storage under `/var/lib/dayplan`.
- [`../docker-compose/compose.webdav.yml`](../docker-compose/compose.webdav.yml) — Hardened single-container deployment using Nextcloud/WebDAV with `immutable_revisions`, `strict_remote`, and a read-only `/run/secrets` mount.
- [`../caddy/Caddyfile.standard`](../caddy/Caddyfile.standard) — Standard HTTPS reverse proxy to `127.0.0.1:8080`.
- [`../caddy/Caddyfile.cloudflare-dns`](../caddy/Caddyfile.cloudflare-dns) — HTTPS reverse proxy using Cloudflare DNS-01 TLS challenge (`{env.CLOUDFLARE_API_TOKEN}`).
- [`../configuration/dayplan.env.example`](../configuration/dayplan.env.example) — Annotated environment variable template matching `DAYPLAN_*` options parsed by `dayplan-server`.
- [`../authentication/apple_auth.env.example`](../authentication/apple_auth.env.example) — Optional Sign in with Apple configuration file template (mounted at `/run/secrets/apple_auth.env`, never committed).

## Keeping Secrets Outside Git

1. Create protected host directories outside the checkout:
   ```sh
   sudo install -d -m 0700 -o 1000 -g 1000 /etc/dayplan/secrets
   sudo install -d -m 0700 -o 1000 -g 1000 /var/lib/dayplan/auth /var/lib/dayplan/storage
   ```
2. Copy the templates into your deployment directory (e.g., `/opt/dayplan`), rename `.example` files, and populate real values there.
3. Keep secret files mode `0600`, owned by the runtime UID/GID (`DAYPLAN_UID`/`DAYPLAN_GID`, default `1000:1000`), and mounted read-only at `/run/secrets:ro`.
4. Never place `apple_auth.env`, `*.p8`, `*.pem`, `*.key`, `credentials.json`, WebDAV password files, or populated `.env` files inside the repository.
5. Run `make secrets-check` in the repository before committing any changes.

## Storage Notes

- **Local filesystem (`DAYPLAN_STORAGE=local`):** Single-node storage inside `/var/lib/dayplan/storage`. Suitable when you back up the host volume directly.
- **WebDAV (`DAYPLAN_STORAGE=webdav`):** Recommended for Nextcloud BYOS setups. Use `DAYPLAN_PERSISTENCE=immutable_revisions` and `DAYPLAN_CONSISTENCY_MODE=strict_remote` unless you have explicitly verified mutable conditional writes (`If-Match`) against your target server.
- Only set `DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED=true` or `DAYPLAN_WEBDAV_CONDITIONAL_VERIFIED=true` after running contract checks against your real WebDAV server in an isolated test namespace.
- `DAYPLAN_AUTH_DIR` (`/var/lib/dayplan/auth`) holds `credentials.json` (passkeys and linked Apple `(issuer, subject)` identifier) and must **always** remain on a protected local volume — never in WebDAV/Nextcloud.
