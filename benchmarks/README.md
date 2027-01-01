# benchmarks/

Measurements, not claims. Nothing here may be an invented number.

Rules:

- Every result records the machine (Mac mini M4 / Pi 5), OS, Rust and Node versions, the exact Git SHA, storage backend
  (local FS vs mock WebDAV vs real Nextcloud) and the command that produced it.
- Datasets: ~100, ~1,000 and, where supported, ~10,000 tasks.
- Measure: idle process RSS, container memory, idle CPU, CPU during representative operations, cached API latency,
  storage mutation latency, startup time, cache hydration time, binary size, image size, compressed asset size.
- Don't re-run unchanged components; don't compare numbers from different machines or backends.
- Pi runs follow the resource-protection rules in `docs/development-workflow.md` (2 jobs, low priority, loopback only).

The suite (`make benchmark`) arrives in M6 and fails until then. Skeleton baselines (M0) are in
`docs/architecture.md` §10.
