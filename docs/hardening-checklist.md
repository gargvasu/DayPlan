# Deferred hardening checklist (all items PENDING — nothing here is claimed as verified)

- [ ] Full automated test pass incl. WebDAV failure scenarios against the task service (ambiguous-write recovery, 412 retries)
- [ ] Real Nextcloud conditional-write verification (`scripts/nextcloud-live-test.sh`, see `nextcloud-integration-testing.md`)
- [ ] Authentication security review (WebAuthn ceremonies, session handling, CSRF/Origin, rate limits, setup-code handling/logging)
- [ ] Recovery-flow testing (credential file removal, re-enrollment)
- [ ] Concurrency / data-integrity review of the task service
- [ ] Safari and real iPhone passkey testing; installed-PWA behaviour (needs a real HTTPS hostname)
- [ ] Linux AMD64 build/compatibility
- [ ] Dependency and container security audits (`cargo audit`, `pnpm audit`, image scan)
- [ ] Performance benchmarks and memory/CPU optimisation with the real app (100/1,000/10,000 tasks)
- [ ] Backup and recovery validation
- [ ] Production deployment preparation (Compose project, Caddy host, separate RP ID, credentials volume)
- [ ] Documentation refinement; plan/ledger statuses
- [ ] Sessions are in-memory (re-login after restart) — decide whether to persist

- Auth (M3, deferred): no per-IP rate limit on login/start/finish beyond the global concurrency limit and bounded
  ceremony table; no re-verification (fresh assertion) before adding a passkey; no passkey listing/revocation API or UI
  (recovery is by deleting the credential file); sessions are in memory so a restart signs the owner out; the setup code
  is written to the server log once (documented trade-off); no per-request timeout layer on `/api`; credential-file
  I/O is synchronous inside async handlers (tiny, rare writes).
