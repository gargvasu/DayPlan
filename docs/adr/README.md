# Architecture decision records

Short, immutable-once-accepted records: *Context → Decision → Consequences*. Supersede with a new ADR instead of
editing history. Template: copy any record; keep it under ~30 lines.

| # | Decision |
|---|---|
| [0001](0001-modular-monolith-four-crates.md) | Modular monolith in a Cargo workspace with four crates |
| [0002](0002-nextcloud-webdav-authoritative-store.md) | Nextcloud WebDAV is the authoritative store behind `byos-storage` |
| [0003](0003-single-document-optimistic-concurrency.md) | Single versioned task document, ETag + revision, serialized writer |
| [0004](0004-read-time-rollover.md) | Rollover is computed at read time |
| [0005](0005-passkey-only-authentication.md) | Passkey-only authentication via `webauthn-rs` |
| [0006](0006-embedded-frontend-single-container.md) | Frontend embedded in the binary; one distroless container |
| [0007](0007-frontend-toolchain.md) | Frontend toolchain |
| [0008](0008-quality-gates-as-code.md) | Quality gates as code |
| [0009](0009-mac-primary-pi-container-validation.md) | Mac-primary development, Pi validation in containers |
| [0010](0010-webdav-client-and-protocol-subset.md) | WebDAV client, TLS and protocol subset |
| [0011](0011-storage-agnostic-byos-architecture.md) | Storage-agnostic BYOS architecture, roles and consistency modes |
| [0012](0012-resilience-circuit-breaker-and-health.md) | Provider-independent resilience, circuit breaker and health separation |
| [0013](0013-immutable-revision-storage.md) | Provider-independent immutable revision storage (`RevisionStore`) |
