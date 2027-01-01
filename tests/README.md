# tests/

Cross-cutting tests that do not belong inside one crate. Unit and in-process integration tests stay next to the
code (`crates/*/src`, `crates/*/tests`, `web/src`).

Planned contents (each added by the milestone that needs it, not before):

- `fixtures/` — golden JSON for `manifest.json`, `settings.json`, `tasks.json` and API payloads, shared by Rust and
  TypeScript tests to pin formats (M2).
- Storage tests live in `crates/byos-storage/tests/` (M1): `common/contract.rs` (shared provider contract),
  `common/mock.rs` (in-memory WebDAV mock + raw TCP fault server), `local.rs`, `webdav_mock.rs`, `webdav_failures.rs`.
  `nextcloud_live.rs` is opt-in (`#[ignore]`) and runs **only** against an owner-approved isolated test namespace with
  dedicated test credentials — never production, never personal credentials:
  [`docs/nextcloud-integration-testing.md`](../docs/nextcloud-integration-testing.md).
- `e2e/` — real-browser test (Chrome + virtual WebAuthn authenticator) behind `make test-e2e`; see [`e2e/README.md`](e2e/README.md).
  Automated Chrome is not real Safari/iPhone.
