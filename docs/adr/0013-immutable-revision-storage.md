# ADR-0013: Provider-independent immutable revision storage (`RevisionStore`)

Status: accepted · Date: 2027-01-01 · Refines ADR-0003 and ADR-0011

**Context.** Live testing against Nextcloud `35.0.4.3` behind Caddy reproducibly proved a lost update on
mutable `If-Match` updates: two `PUT`s within the same integer-second server `mtime` reuse the identical
`ETag` (even when size changes), allowing a stale `If-Match` write to overwrite newer content with `204`.
Meanwhile, atomic conditional creation (`If-None-Match: *`) succeeded strictly (10-way race: `1 × 201`,
`3 × 412`, `6 × 423 Locked`).

**Decision.**
- **Add `PersistenceMode::ImmutableRevisions` (`byos-storage::RevisionStore<S>`):** reusable, DayPlan- and
  Nextcloud-agnostic, layered above any `Storage` supporting atomic `Precondition::IfAbsent`.
  - Layout: `revisions/000000000001.json` (authoritative, append-only), `manifest.json` (non-authoritative
    rebuildable hint), `exports/{tasks,settings}.json` (best-effort human-readable copies — editing exports
    does not change DayPlan state).
  - Envelope (`byos-revision` v1): `revision`, `parent_revision`, `parent_checksum`, `content_checksum`
    (`sha256:<hex>` over exact UTF-8 `payload`), `op_id`, `created_at_ms`, `payload`.
  - **Commit point:** successful atomic `PUT revisions/{n:012}.json` with `Precondition::IfAbsent`
    (`If-None-Match: *`). Never overwrites a committed revision. No mutable authoritative HEAD pointer.
  - **Discovery:** combines cached hint, `manifest.json` hint, `list("revisions")`, and bounded forward
    direct probing (`O(1)` read on startup, no full-history download). Corrupt/tampered heads fail loudly.
  - **Contention & ambiguity:** `412 PreconditionFailed` and `423 Locked` (`Error::Locked`) never trip the
    circuit breaker. On `412`/`423`/`Ambiguous`, reconcile by reading the target slot and comparing
    `op_id` + `content_checksum`. No exactly-once network claim; no blind overwrite.
- **Capability honesty:** `Capabilities` now distinguishes `conditional_create_guarantee`,
  `conditional_guarantee`, `version_token_unique_per_write`, `atomic_compare_and_swap`, `immutable_objects`,
  `listing_consistency`, `single_writer_safe`, `multi_writer_safe`, with `GuaranteeStatus::NotGuaranteed`
  for empirically disproven claims. Production WebDAV uses `immutable_revisions` with
  `DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED=true`, `DAYPLAN_WEBDAV_ETAG_UNIQUE=not_guaranteed`,
  `DAYPLAN_WEBDAV_MUTABLE_CAS=not_guaranteed`, and `DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL=true`.
- **Storage growth:** full-state snapshots initially (~0.5–50 KiB each for typical personal planners).
  No destructive automatic GC yet; retention/checkpointing follows later once growth is measured.
- **Phase 4 compatibility:** the envelope's `revision`, `parent_checksum`, `content_checksum`, and stable
  `op_id` map directly onto Phase 4's `pending_ops` journal and conflict detection.

**Consequences.** Completely eliminates Nextcloud's same-second ETag lost-update bug without delaying
writes or switching to SQLite. Immutability is protocol-enforced (not server ACL-enforced); external edits
or deletions inside `revisions/` are detected on checksum/link checks, not prevented by app passwords.
