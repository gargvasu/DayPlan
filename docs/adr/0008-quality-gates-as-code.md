# ADR-0008: Quality gates as code

Status: accepted · Date: 2027-01-01

**Context.** Project rules must be enforceable, not just written, and behave identically on the Mac, the Pi and in Docker.

**Decision.** Rust is pinned in `rust-toolchain.toml` (1.100.0) and Node in `.node-version`; the Makefile, the
Dockerfile and the Pi scripts all read these files. Workspace lints (`Cargo.toml`) forbid `unsafe` and deny
`unwrap`/`expect`/`panic`/`todo`/`unimplemented`/`dbg!`/`print*` and ignored `Result`s outside tests (`clippy.toml`
relaxes tests only). `make check` is the single gate (rustfmt, clippy `-D warnings`, Prettier, ESLint, `tsc`, all
tests). Unimplemented gates (`test-e2e`, `benchmark`, `release-check`) fail loudly instead of passing silently. Release
builds fail without the embedded UI. Lockfiles are committed and builds use `--locked` / `--frozen-lockfile`. No CI
service is configured yet; `make check` + `make pi-validate` are the equivalent.

**Consequences.** New toolchain versions are explicit commits. Lint exceptions need a written reason
(`#[allow(..., reason = "...")]`). A hosted CI workflow can wrap `make check` later without new logic.
