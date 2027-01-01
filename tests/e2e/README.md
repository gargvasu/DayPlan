# Browser end-to-end test

Drives the real release binary (embedded frontend, local-FS storage, fresh temp dirs, random loopback port) in
Google Chrome with a CDP **virtual WebAuthn authenticator**. Covers: setup-code enrollment and passkey registration,
task create/edit/complete/reopen/reschedule/reorder/delete, horizons, history, reload/logout/passkey login, server
restart persistence, read-time rollover (edits a stored `tasks.json` while the server is stopped), mobile viewport,
dark mode, settings, and console/network error collection.

Requirements: Node (see `.node-version`), pnpm, an installed **Google Chrome** (`playwright-core` uses
`channel: 'chrome'`; no browser is downloaded), and a built `target/release/dayplan-server` (`make build`).

```sh
make test-e2e                     # builds, installs the one dependency, runs; exit code 1 on any failed scenario
# or manually:
cd tests/e2e && pnpm install --frozen-lockfile && node e2e.mjs
```

Options (env): `DAYPLAN_BIN` (binary path), `HEADED=1` (watch), `KEEP=1` (keep the temp dir), `SHOTS_DIR=<dir>`
(save screenshots; none are written by default). Uses only local FS storage and `http://localhost`; never touches a
real Nextcloud or the Pi. Not covered: Safari/iPhone, HTTPS `__Host-` cookies, service worker/PWA install, session
expiry, concurrent-tab conflicts, midnight rollover while a page is open.
