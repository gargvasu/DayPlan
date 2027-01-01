# ADR-0009: Mac-primary development, Pi validation in containers

Status: accepted · Date: 2027-01-01

**Context.** Fast feedback matters, but Linux ARM64 behaviour must be proven on the Raspberry Pi — which also hosts
production Nextcloud, Caddy and other services and has no Rust/Node installed (installing system dependencies needs approval).

**Decision.** All tracked code is written on the Mac and synchronised through GitHub (`dev` for integration, `main`
for stable, pushed only with approval). The Pi's existing checkout is the integration checkout: updated by
fetch + fast-forward-only at a verified SHA, never edited. Validation (`make pi-*`) runs Rust and Node in throwaway
containers with DayPlan-named cache volumes, CPU/memory caps, low priority, read-only Rust source, loopback-only test
ports and a lock against overlapping runs. Three environments (native dev, Pi integration, production) never share
credentials or data.

**Alternatives rejected.** Installing toolchains on the Pi (needs approval, pollutes a shared host); building on the Mac
and copying binaries (does not exercise Linux build/test); registry or CI runner (unjustified infrastructure).

**Consequences.** First Pi run pulls images; later runs reuse caches. Native-Pi (non-container) behaviour is covered
by the container runtime on the same kernel. Scripts must stay small — no general orchestration framework.
