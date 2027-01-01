# ADR-0006: Frontend embedded in the binary; one distroless container

Status: accepted · Date: 2027-01-01

**Context.** One process, one container, no Node at runtime, runs on ARM64 and AMD64.

**Decision.** `rust-embed` embeds `web/dist` at compile time (debug builds read from disk). `build.rs` fails release
builds when `web/dist/index.html` is missing, so an empty UI can never ship; `#[allow_missing]` keeps `cargo check`
and tests working without a frontend build. Asset serving is generic over the embedded type so SPA fallback and
path-traversal behaviour are unit-tested against a fixture. Hashed `/assets/*` are `immutable`; other files
`no-cache`; unknown `/api/*` is 404, never the SPA shell. Compression and TLS are left to Caddy. The image is
multi-stage (Node → Rust → `distroless/cc-debian12:nonroot`, glibc, no shell), run read-only with capabilities dropped.

**Alternatives rejected.** Separate static server/Nginx (second process); musl/scratch image (glibc keeps dependency
choices open and matches the build image); app-level compression (duplicates Caddy).

**Consequences.** Measured on the M0 skeleton: 1.96 MB binary, 9.9 MB image (Mac). A UI change requires a rebuild for
production. No in-container shell for debugging; healthcheck must be built into the app (M6).
