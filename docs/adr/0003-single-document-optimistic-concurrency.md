# ADR-0003: Single versioned task document, ETag + revision, serialized writer

Status: accepted · Date: 2027-01-01

**Context.** Tasks must survive crashes and outside edits without lost updates, with minimal WebDAV traffic and no
multi-file transactions.

**Decision.** `tasks.json` is one document with `schema_version` and an application `revision`. Every mutation goes
through one serialized writer: apply to a copy → conditional `PUT` (`If-Match`; `If-None-Match: *` on create) →
swap snapshot → acknowledge. Nothing is acknowledged before persistence succeeds. A bounded in-memory snapshot is
only a cache and can always be dropped and re-read. Ambiguous outcomes (timeout/5xx) drop the snapshot and re-read;
commands are absolute-state with client-generated IDs, so re-application is idempotent. Never an unconditional
write; `401/403` are not retried.

**Alternatives rejected.** One file per task (many requests, no atomic multi-task update); event log (event sourcing is
out of scope); relying on ETag alone (provider-specific, can change on touch/sync).

**Consequences.** Every write rewrites the whole document, so growth must be measured (M6) before any archival
design. If real Nextcloud does not honour preconditions, stop and revisit this ADR — do not degrade silently.
