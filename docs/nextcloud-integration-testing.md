# Real-Nextcloud integration tests (opt-in)

The live tests (`crates/byos-storage/tests/nextcloud_live.rs`) are the only way to verify that the real Nextcloud
honours conditional writes (`If-Match`/`If-None-Match`), returns usable ETags and behaves as the mock assumes.
Until they pass, those claims stay **unverified** in `architecture.md` §11 and block a production release.

They never run by accident: every test is `#[ignore]`, so `make check`, `cargo test` and the Pi validation skip them.
They are not wired into any Makefile target on purpose.

## Prerequisites (owner actions — nothing here is done by the agent)

1. **Dedicated test service account** on the Nextcloud (e.g. `byos-test`), *not* your personal account and *not* the
   production service account. Give it a small quota (50 MB is plenty) and no shares, groups or admin rights.
2. **App password** for that account (Settings → Security → Devices & sessions). Used only by the tests; revoke it
   afterwards or keep it in a password manager, never in Git, `.env` files committed to the repo, or chat logs.
3. **Isolated namespace**: create one empty folder in that account whose name starts with `byos-it-`, for example
   `byos-it-m1`. The tests write only below `<namespace>/run-<pid>-<nanos>/`. Nothing else in the account is touched.
4. **Permissions needed:** read/write/create/delete inside that folder (default for a user's own files). The tests do
   not need WebDAV locking, sharing, trash-bin, versions or admin APIs.
5. A reachable HTTPS URL with a valid certificate (the tests refuse `http://`).

## Safety guards built into the tests

The tests panic **before sending any request** unless all of these hold:

- `BYOS_IT_CONFIRM` is exactly `write-to-byos-it-namespace`;
- the URL is `https://…/remote.php/dav/files/<BYOS_IT_USER>/…` and the user in the URL equals `BYOS_IT_USER`;
- some path segment starts with `byos-it-`;
- the namespace path (after the user) does not contain `dayplan` or `production`.

Production task data lives under a different account and folder; these guards make mixing them up a hard failure.

## Credentials file (outside the repository)

Create `~/.config/dayplan/nextcloud-it.env` (mode 600; the wrapper refuses anything else, and refuses files inside the repo):

```sh
mkdir -p ~/.config/dayplan && (umask 077 && cat > ~/.config/dayplan/nextcloud-it.env) <<'EOF_ENV'
BYOS_IT_URL='https://storage.example.com/remote.php/dav/files/<test-user>/byos-it-m1/'
BYOS_IT_USER='<test-user>'
BYOS_IT_APP_PASSWORD='<app password>'
BYOS_IT_CONFIRM='write-to-byos-it-namespace'
EOF_ENV
chmod 600 ~/.config/dayplan/nextcloud-it.env
```

The password lives only in that file; it is never printed, never passed on the command line and never written to Git.
`.env*` is also git-ignored as a second barrier.

## Exact command

```sh
scripts/nextcloud-live-test.sh            # shows URL + user, asks you to type "yes"
scripts/nextcloud-live-test.sh --yes      # non-interactive, same checks
```

It validates the file, then runs
`cargo test -p byos-storage --test nextcloud_live --locked -- --ignored --test-threads=1`.
Run it from the Mac; the Pi is not needed. Report the result as **Real NC** evidence, separate from Mock evidence.
Nothing in `make`, `make check`, the Pi scripts or the Dockerfile invokes it.

## What the five tests cover

| Guarantee | Test(s) |
|---|---|
| Reachability, credentials, namespace root exists | `namespace_is_reachable_with_the_service_account` |
| Conditional creation (`If-None-Match: *`) | `conditional_write_probe` (create, then refuse duplicate); contract `if_absent` |
| Conditional update (`If-Match`) | probe (current ETag succeeds, ETag changes); contract `if_match` |
| Stale-ETag rejection, no change on refusal | probe steps 3 and 5 (put and delete); contract `if_match`, `delete` |
| Concurrent conditional mutations | contract `concurrent_if_absent`, `concurrent_if_match` (16 tasks, exactly one winner) and `no_lost_updates` (6×5 read-modify-write increments) |
| ETag retrieval and consistency (head = get = put) | `etag_behaviour_report`; contract `roundtrip` |
| Namespace isolation | URL guards (before any request); every listed href must map inside the namespace (`shared_contract` `list`, `awkward_names`; `collection_detection_and_namespace_mapping`); all writes go below `run-*`/`byos-probe-*` |
| Collection detection (the 405/501 assumption) | `collection_detection_and_namespace_mapping`; contract `directory_is_not_a_file`, `delete` |
| Awkward names (space, `%`, `#`, `&`, Unicode, `%2e%2e`) | contract `awkward_names` |

Deliberately **not** covered live: wrong-password (`401`) behaviour — it would count as failed logins towards Nextcloud's
brute-force protection on the test account; the mock covers the client side. Maintenance mode, `429`, timeouts and
ambiguous writes cannot be provoked safely on a real server; they are mock-only. Atomicity of a write against a *concurrent
reader* and behaviour behind Caddy under load are not tested. A passing run verifies sequential and 16-way-concurrent
behaviour for this account, server version and proxy — it is evidence, not a proof of atomicity.

## Interpreting results

- **All pass:** record the Nextcloud version, the reverse proxy in front of it (Caddy), date and SHA in the verification
  ledger. Passing shows the server's behaviour for *this* account and namespace; it is evidence, not a proof of atomicity
  for all future servers or versions.

## Live run ledger

### 2027-01-01 — Nextcloud `35.0.4.3` behind Caddy (`dev` @ `598b2aa`, isolated `byos-it-m1/`)

- `namespace_is_reachable_with_the_service_account`: **PASS**
- `conditional_write_probe` (`If-None-Match: *`, `If-Match`, stale-ETag rejection on `PUT`/`DELETE`, conditional delete): **PASS**
- `etag_behaviour_report`: **PASS**
- 10-way concurrent `If-Match` race: **PASS** (`1 × 204`, `9 × 423 Locked` via Nextcloud file locking — protects overlapping requests only, NOT sequential stale updates)
- 10-way concurrent `If-None-Match: *` race: **PASS** (`1 × 201`, `3 × 412`, `6 × 423 Locked`)
- Cross-second stale `If-Match` (`2s` gap): **PASS** (`412 Precondition Failed`, fresh ETag assigned)
- **Observed Nextcloud 35.0.4 quirks (tests left strict):**
  1. **Proven lost update on same-second ETag reuse** (`shared_contract::overwrite` failed):
     - Different-size same-second: create `len=9` (`sha=ceaa19f9`) → `201`, `etag="48a2bd40..."`; update `len=25` (`sha=a3c7a321`, same second) → `204`, **same** `etag="48a2bd40..."` (`GET`/`HEAD`/`PROPFIND` all agreed, `getlastmodified` unchanged, `oc:checksums` empty); subsequent stale `PUT (If-Match: "48a2bd40...")` arriving even in the next second → **`204`**, **silently overwrote** the update (`LOST_UPDATE=True`).
     - Same-size same-second: create `len=9` (`sha=ceaa19f9`) → `201`, `etag="f179fa15..."`; update `len=9` (`sha=88f7e043`, same second) → `204`, **same** `etag="f179fa15..."`; stale `PUT (If-Match: "f179fa15...")` → **`204`**, **`LOST_UPDATE=True`**.
     - Cross-second (`diff-size-next-sec`): create → `etag="c5adf5fe..."`; update next second → **`etag="0e40d680..."`**; stale `PUT (If-Match: "c5adf5fe...")` → **`412 Precondition Failed`**, `LOST_UPDATE=False`.
     - Rapid 10-step sequential test: ETag reused on every write within the same server integer-second `mtime` (`reused=True` on steps 1, 3, 4, 7, 8) and rotated only when crossing a server second boundary.
  2. **Collection `GET` quirk:** Nextcloud's SabreDAV browser plugin returns `HTTP 200 text/html` with **no `ETag` header** for `GET` on a collection (`PROPFIND` reports `DAV:collection`). Fixed in `byos-storage::WebDavStorage::get()`: when `GET` returns `200` without an `ETag`, confirm resource type via `PROPFIND Depth: 0` (never `Content-Type`).
- `immutable_revisions_live_suite` (against `byos-it-m1/`): **PASS** (`4.57s`) — empty discovery, rev 1 commit, duplicate `op_id` idempotency, conflicting slot `412`, 10-way concurrent `If-None-Match: *` race (1 winner, 9 `412`/`423`, breaker stayed `closed`), rapid sequential revisions 3–6, cold-start recovery with `manifest.json` deleted, and `verify_chain(1, 6)`.
- **`PreconditionNotHonored` or a probe failure:** stop. ADR-0003 must be revisited; do **not** weaken the preconditions.
- **`Unauthorized`:** check the app password and username; do not retry in a loop (brute-force protection).
- **Other protocol failures:** capture the failing status/headers (no credentials), turn the finding into a mock test,
  then fix the provider.

## Cleanup

The tests delete the files they create but the trait cannot remove directories, so empty `run-*` and `byos-probe-*`
folders remain under the namespace. Delete the whole `byos-it-*` folder in the Nextcloud web UI when finished
(then empty the trash), or leave it for the next run. Revoke the app password if the account is no longer needed.
A failed run may leave a few small files; they are all inside the namespace.
