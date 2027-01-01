# Security Policy

## Reporting a vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately using **GitHub Private Vulnerability Reporting** on this repository (Security tab → *Report a vulnerability*), once enabled.

When reporting, include:
- Affected version or commit SHA
- Reproduction steps using synthetic data (never real credentials, tokens, or personal task data)
- Potential impact and suggested mitigation, if known

There is no guaranteed response SLA — DayPlan is an independent, maintainer-run project — but valid reports are reviewed as promptly as possible.

## Supported deployment model

- DayPlan is designed as a **single-owner** application, ideally accessed over a private network (such as Tailscale) behind an HTTPS reverse proxy (such as Caddy).
- Internet-facing deployment is possible, but DayPlan has **not** undergone an independent third-party security audit; review [`docs/deployment/public-vs-private.md`](docs/deployment/public-vs-private.md) and [`docs/operations/security-hardening.md`](docs/operations/security-hardening.md) before exposing it publicly.

## Security invariants

- Passkeys (WebAuthn with user verification) are the default authentication mechanism; Sign in with Apple is optional and requires explicit account linking after fresh passkey verification.
- Credentials, session keys, and signing keys stay in protected host directories outside task storage, Git, Docker images, frontend bundles, logs, and ordinary backups.
- Service workers never cache `/api/*`, `/healthz`, auth callbacks, redirects, or error responses.
- Storage writes are conditional and never silently downgraded to unconditional writes.
