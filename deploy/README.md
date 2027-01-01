# deploy/

`compose.integration.yml` runs the image with local-filesystem storage for local use and integration testing:
project `dayplan-it`, loopback-only port, named volume `dayplan-it-data`, read-only root filesystem, all capabilities
dropped. It contains no Nextcloud credentials.

Production Compose (Nextcloud WebDAV storage, secrets file, Caddy, real RP ID) is a later, separate step that follows
`docs/hardening-checklist.md`; nothing here is a production deployment.

The image has no shell or curl, so it has no `HEALTHCHECK`; check `GET /healthz` from outside.
