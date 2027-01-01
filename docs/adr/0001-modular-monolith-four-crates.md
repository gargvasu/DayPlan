# ADR-0001: Modular monolith in a Cargo workspace with four crates

Status: accepted · Date: 2027-01-01

**Context.** One owner, one Raspberry Pi, one container. We still want a reusable storage layer, testable domain
logic and an isolated auth component.

**Decision.** One process built from four crates: `dayplan-core` (pure domain), `byos-storage` (opaque documents +
ETag preconditions), `dayplan-auth` (WebAuthn, sessions), `dayplan-server` (HTTP, orchestration, embedded UI). The
first three depend on no workspace crate; only the server depends on them. Orchestration (snapshot, writer) lives in
the server as modules, not extra crates.

**Alternatives rejected.** Single crate (no enforced boundary for the reusable parts); microservices (operational
cost with no benefit); a separate task-service crate (speculative).

**Consequences.** Boundaries are compiler-enforced by Cargo dependencies. Crates are `publish = false`; extraction
or publishing of `byos-storage` waits for a real need and a licence decision.
