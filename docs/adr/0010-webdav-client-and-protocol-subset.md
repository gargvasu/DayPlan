# ADR-0010: WebDAV client, TLS and protocol subset

Status: accepted · Date: 2027-01-01 · Refines ADR-0002 and ADR-0003

**Context.** `byos-storage` must talk to Nextcloud with conditional writes, bounded memory and honest failure
reporting, on a Raspberry Pi 5 and a Mac, with a small dependency tree.

**Decision.**

- **HTTP client: `reqwest` 0.13**, `default-features = false`, feature `rustls` only (aws-lc-rs provider, platform
  certificate verifier). No native-TLS/OpenSSL, no cookies, no proxy auto-detection (`no_proxy`), HTTP/1.1 only, one
  shared client (connection pool) per storage, redirects **disabled** so credentials can never follow a `Location`.
  `https://` is required; plain `http://` only with an explicit `allow_insecure_http` (loopback mocks).
- **Crypto provider: aws-lc-rs (`aws-lc-sys`), the only one compiled.** `reqwest`'s `rustls` feature selects
  `rustls` with `aws-lc-rs`; `cargo tree -i ring` finds nothing, so there is a single provider, not two. `aws-lc-sys` is
  required by that choice (it is the C/asm crypto library) but not by TLS in general: `rustls-no-provider` + the `ring`
  feature would avoid it at the cost of installing the provider by hand, and `ring` also needs a C compiler. We keep the
  supported default rather than optimise speculatively. Native build requirement: a C compiler (`gcc`/`clang`). It built with no extra packages in the stock
  `rust:1.100.0-bookworm` image on Linux ARM64 (Pi) and with Xcode's toolchain on macOS arm64; Linux AMD64 is not yet verified (M6). Cost, measured: the
  cold release build of `byos-storage` takes 19 s on the Mac mini and the linked binary grows by ~3.7 MB
  (see the M1 performance log in `implementation-plan.md`). Revisit when M3 adds `webauthn-rs`, whose own crypto
  dependencies must be checked for a second provider or OpenSSL.
- **Protocol subset:** `GET`, `PUT`, `DELETE`, `MKCOL`, `PROPFIND` (Depth 0/1, three properties). `PROPFIND` is needed
  for `list`, for telling files from collections (a WebDAV `DELETE` on a collection is recursive, so `delete` checks the
  target first) and for `head`/health. This replaces the "no PROPFIND/XML" line in architecture §5.
- **XML: `quick-xml` 0.43** with a strict, bounded parser (DAV: namespace only, DTDs and custom entities rejected, depth,
  text and entry caps). Hand-rolled string matching was rejected: namespace prefixes vary and entity handling is a classic
  source of bugs.
- **Resource type comes from WebDAV, not from `GET` status codes.** `405`/`501` on `GET` only *triggers* a
  `PROPFIND` (`DAV:resourcetype`); a path is a directory only if the server says it is a collection.
  Residual limit: a server returning `200` for `GET` on a collection cannot be distinguished from a file without an extra
  request per read, so callers `get` only paths that are files; `head` is exact.
- **ETags are opaque.** Stored and replayed byte-for-byte; never parsed, weakened or compared with `*`.
  `Accept-Encoding: identity` is sent so Apache's `mod_deflate` cannot rewrite ETags with a `-gzip` suffix.
- **Outcomes are definitive or ambiguous.** Writes are never retried by the provider. A timeout/connection loss/5xx after
  a mutation was sent is `Error::Ambiguous`; 503 (maintenance) and failures before sending are definitive. A success
  reply that contradicts the precondition (e.g. `204` to `If-None-Match: *`) is `PreconditionNotHonored`.
- **Retries:** reads, `PROPFIND` and the idempotent `create_dir` only; ≤ 3 attempts, exponential backoff capped at 2 s,
  `Retry-After` honoured up to that cap; 401/403 never retried (Nextcloud brute-force protection).
- **Verification hook:** `verify_conditional_writes` checks `IfAbsent`/`IfMatch` semantics of a live backend in a scratch
  directory; the opt-in live tests run it. Until it has passed against the real server the behaviour is **unverified**.
- **Other dependencies:** `bytes` (zero-copy bodies), `percent-encoding` (per-segment URL encoding and href decoding),
  `sha2` (local ETag), `thiserror`, `tracing`; tokio gains `sync`/`time`. Tests add only `axum` (mock server).

**Alternatives rejected.** `hyper` + `hyper-rustls` by hand (more code for the same result); a WebDAV client crate
(little maintained, hides redirect/ETag behaviour we must control); `async_trait`/`dyn Storage` (native async fn in
traits plus an `AnyStorage` enum avoids boxing and a dependency); retrying writes on ambiguity (cannot be done safely
without knowing the server's state — the task service re-reads and decides, M2).

**Consequences.** The `aws-lc-sys` C build runs in the Pi's rust container and the image build (verified in M1
validation). Nextcloud-specific claims stay in the verification ledger until a real run; protocol quirks discovered
there become tests, not silent workarounds.
