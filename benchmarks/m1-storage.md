# M1 storage baseline (p50, ms)

Command: `cargo run --release -p byos-storage --example storage_bench` (Mac, native) / `make pi-bench` (Pi 5, container, local dir on
a docker volume). SHA `00a3d40`. Rust 1.100.0. Local = `LocalStorage` (fsync on = default). Mock WebDAV = our client +
in-process mock over loopback — **not** a Nextcloud measurement. Mac fsync cost includes macOS `F_FULLFSYNC`.

| Backend / op | Mac 10 KiB | Mac 1 MiB | Mac 16 MiB | Pi 10 KiB | Pi 1 MiB | Pi 16 MiB |
|---|---|---|---|---|---|---|
| local GET | 0.022 | 0.473 | 7.5 | 0.023 | 0.90 | 17.2 |
| local PUT (fsync on) | 8.0 | 8.0 | 24.0 | 1.6 | 4.0 | 41.6 |
| local PUT if-match (fsync on) | 8.0 | 8.6 | 34.1 | 1.6 | 5.4 | 63.2 |
| local PUT (fsync off) | 0.16 | 0.63 | 9.3 | 0.075 | 1.4 | — |
| mock-WebDAV GET | 0.061 | 0.148 | 2.0 | 0.059 | 1.03 | 12.1 |
| mock-WebDAV PUT | 0.034 | 0.132 | 2.2 | 0.066 | 1.02 | 15.9 |

Build: cold release build of `byos-storage` 19 s (Mac M4) / 89 s (Pi, 2 jobs, container). Linking the storage crate into
`dayplan-server` grows the stripped Mac release binary 1,955,504 → 5,703,216 B (throwaway probe, not committed); the image is
unchanged until the server depends on it. Local `head` reads and hashes the file (content ETag). Full 100 KiB rows and p95s
come from re-running the command. Real Nextcloud latency: not measured.
