# Development workflow

Development workflow notes. Goal: fast local feedback loops, with Linux ARM64 validation in containers on a
Raspberry Pi at milestone boundaries, without ever disturbing the services that run there.

## Loop

1. Implement on the Mac (native Rust, Vite hot reload, local FS storage; Docker not needed for ordinary changes).
2. Targeted checks while iterating (`cargo test -p <crate>`, `pnpm --dir web test`); `make check` before pushing.
3. Commit (own identity only, no AI trailer), `git push origin dev`.
4. When a milestone boundary or Linux-relevant change needs it: `make pi-validate` (or `pi-sync` + a narrower target).
5. Diagnose from real output, fix on the Mac, repeat. Bounded retries; never loop on an unchanged failure.

Docs-only changes need no Pi run. Frontend-only changes are validated on the Mac unless they affect asset embedding
or Linux runtime behaviour.

## Branches and approvals

`dev` = integration (push validated work freely). `main` = stable (never push or merge without explicit approval).
Tags, releases, GitHub settings, production deployment, system packages, Caddy/DNS/Tailscale/firewall and anything
destructive also need approval. History is never rewritten; commits are never amended.

## Pi integration checkout

`<your-server>:/opt/dayplan`, tracking `origin/dev`, used only for integration testing and never as a deployment
directory. Tracked files are never edited there.

`make pi-sync` (`scripts/pi.sh sync`) — Mac side verifies local `HEAD` is on `origin/dev`; Pi side verifies repo
root, identical `origin` URL, no running container references the path (production guard), clean tree, then
`git fetch`, switches to `dev` (creating the tracking branch if needed), refuses local-only commits or divergence,
`git merge --ff-only <sha>`, and checks `HEAD == <sha>`. It never uses `reset --hard`, `clean` or `stash`; any
surprise stops with a message.

`pi-check | pi-test | pi-build | pi-docker | pi-validate` first confirm the Pi is at the intended SHA, take a
`flock` on `.git/dayplan-it.lock` (no overlapping runs), refuse to start if memory is low or load ≥ cores, then run
`scripts/pi-remote.sh` from the synced checkout. Final line: `VALIDATED action=… sha=… arch=… result=PASS`.

### Resource protection

The Pi has no host Rust/Node (and we do not install any): Rust and Node run in throwaway containers with
`--cpus $PI_BUILD_JOBS` (2), `--memory 4g`, `nice -n $PI_NICE` (10) and `CARGO_BUILD_JOBS`. Caches persist in
`dayplan-it-node` and `dayplan-it-cargo` volumes and the `dayplan-it/rust:<ver>` image (toolchain + clippy/rustfmt);
BuildKit layers are reused. Rust sees the source read-only. Smoke containers bind `127.0.0.1` only, use fixed names
and ports (18081) and are removed on exit. Never prune globally, stop/restart unrelated containers, or touch system
configuration. Overrides: `make pi-test PI_BUILD_JOBS=3`, `PI_MEMORY=6g` (only when the measured free resources justify it).

## Evidence discipline

State results per category and never merge them: native macOS · Linux ARM64 (Pi) · Linux AMD64 build · mock WebDAV ·
real Nextcloud · automated WebKit · real Safari/iPhone. "Passed" means the command ran at a named SHA. Record Pi
results with the exact SHA in the plan's validation log.

## Git identity

Author and committer are the configured user; verify with `git config user.name`, `git config user.email`,
`git var GIT_AUTHOR_IDENT`, `git var GIT_COMMITTER_IDENT`, and after committing with
`git log --format='%an <%ae> | %cn <%ce>'`. No `GIT_AUTHOR_*`/`GIT_COMMITTER_*` overrides.

## Pi integration container (isolated, persistent)

`make pi-run` (after `make pi-sync`) builds the image at the synced SHA as `dayplan-it/app:<sha12>`, replaces the
container `dayplan-it-app` and runs it read-only, all capabilities dropped, 256 MB / 1 CPU, bound to the Pi's
`127.0.0.1:18480`, local-FS storage in the persistent named volume `dayplan-it-data` (kept by `pi-stop` and `pi-run`),
no Nextcloud credentials. It prints the one-time setup code from the startup log. Open it with
`ssh -L 18480:127.0.0.1:18480 <your-server>` and browse to `http://localhost:18480` (passkeys work on `http://localhost`; a real
iPhone needs an HTTPS hostname, deferred to the hardening phase). `make pi-logs` tails the log; `make pi-stop` removes
the container only. `make pi-docker` is the throwaway smoke variant (tmpfs `/data`, port 18081). The image has no
`HEALTHCHECK` (distroless); probe `/healthz` from outside. `make e2e-smoke` runs the same fresh-install checks locally.

## Gotchas

- Make 3.81 (macOS default): the Makefile avoids 4.x features; keep it that way.
- Remote shell is treated as untrusted for interpolation; remote scripts are bash and receive only regex-validated arguments.
- In bash, `${1:?msg}` ends at the first `}` — never put braces in the message (this broke the first Pi run).
- `shadcn` resolves `@/*` from the root `web/tsconfig.json`; keep `paths` there or files land in `web/@/`.
- `typescript-eslint` does not support TypeScript 7 yet; TypeScript stays at `~6.0` until it does.
