# Backup and Recovery

Backing up DayPlan requires protecting **two separate sets of state** while keeping secrets isolated from ordinary data backups and cloud folders.

## What to Back Up (and Where)

| Component | Example Location | Contains | Backup Destination |
| --- | --- | --- | --- |
| **Task & settings data** | `/var/lib/dayplan/storage` (local) or dedicated Nextcloud directory | `revisions/*.json` (or `tasks.json`, `settings.json`), `manifest.json` | Encrypted off-host backup (e.g., restic, borg, or snapshot tooling). |
| **Local auth volume** | `/var/lib/dayplan/auth/credentials.json` | Public passkey credentials, WebAuthn user handle, optional linked Apple `(issuer, subject)` | **Encrypted** separate backup. Never upload to Nextcloud or mix with task exports. |
| **Server secrets** | `/etc/dayplan/secrets/` (WebDAV app password, `apple_auth.env`, `apple_signin.p8`) | Service credentials and private signing key | Password manager / offline encrypted vault only. **Never** in ordinary backups or Nextcloud. |

> [!WARNING]
> **Do not rely on same-host redundancy.** If DayPlan, Nextcloud, and your backups live on the same disk or machine, a single drive or host failure destroys all copies. Follow a 3-2-1 backup mindset with at least one encrypted off-host copy.

## Taking a Consistent Backup

### Local Filesystem (`DAYPLAN_STORAGE=local`)

- **With `mutable` persistence**: Stop DayPlan briefly, copy `/var/lib/dayplan/storage` and `/var/lib/dayplan/auth`, then restart.
- **With `immutable_revisions` persistence**: Revision files inside `revisions/` are never mutated once written, making file-level copies safe even while running. Back up `revisions/` as the authoritative source; `manifest.json` and `exports/` are rebuildable.

### Nextcloud / WebDAV (`DAYPLAN_STORAGE=webdav`)

- Back up your Nextcloud data and database per Nextcloud's official backup guide, **plus** keep an independent encrypted backup of the DayPlan `revisions/` folder if possible.
- Remember that `exports/tasks.json` and `exports/settings.json` are best-effort snapshots—back up `revisions/` as the authoritative record.
- Back up `/var/lib/dayplan/auth/credentials.json` separately from the host running DayPlan (it is not inside Nextcloud).

## Restore Procedure

1. **Stop DayPlan** before replacing any storage or credential files.
2. **Verify integrity**: Confirm the backup archive is readable and belongs to the same DayPlan environment (do not mix dev, integration, and production data).
3. **Restore task storage**:
   - **Local**: Restore into `/var/lib/dayplan/storage` owned by the DayPlan user (`0700` dir, `0600` files).
   - **Nextcloud/WebDAV**: Restore the `revisions/` directory into the dedicated DayPlan namespace. If `manifest.json` is missing or stale, DayPlan can rebuild its pointer from `revisions/`.
4. **Restore auth credentials** (only if needed):
   - Place `credentials.json` into `/var/lib/dayplan/auth/` with directory mode `0700` and file mode `0600`.
   - Confirm `DAYPLAN_RP_ID` and `DAYPLAN_ORIGIN` match the origin under which the passkeys were originally enrolled.
5. **Restore secrets** (if rebuilding the host):
   - Recreate `/etc/dayplan/secrets/` (`0700`) with fresh or vaulted secret files (`0600`, read-only mounted into the container).
6. **Start DayPlan and verify**:
   - Check `GET /healthz` returns `200 OK`.
   - Sign in with a passkey (or linked Apple Account if configured).
   - Inspect `GET /api/storage/health` to confirm `healthy: true`, `read_only: false`, and expected `remote_revision`.

## Safe Rollback Warning (Avoid Stale Snapshots)

> [!CAUTION]
> **Never blindly roll back to a stale snapshot after new writes have been acknowledged.**

In `immutable_revisions` mode, clients and caches expect strictly increasing revision numbers (`1, 2, 3, ...`) with intact parent links. Restoring an older backup over a live namespace:
- Silently discards tasks completed or created since that snapshot.
- Breaks continuity if another backup or cached snapshot still reflects a higher revision number.

If you must recover from corruption or accidental deletion:
1. Preserve the current directory/namespace under a separate quarantine name before touching it.
2. Compare revision numbers and inspect the latest valid `revisions/{n:012}.json` envelopes.
3. Restore only after confirming no newer unbacked-up writes exist, or restore into a fresh namespace for manual inspection first.

## Recovery If the Apple Signing Key (`.p8`) Is Lost

If `/etc/dayplan/secrets/apple_signin.p8` is lost or accidentally deleted:

- **Your passkeys and planner data are completely unaffected.** Passkey sign-in continues to work normally.
- Apple does **not** allow re-downloading an existing `.p8` private key after initial download.
- To restore Sign in with Apple:
  1. Generate a new **Sign in with Apple** key in the Apple Developer Portal (you will get a new Key ID and `.p8` file).
  2. Revoke the lost key in the portal once confirmed unused.
  3. Update `APPLE_KEY_ID` and replace the `.p8` file referenced by `APPLE_PRIVATE_KEY_FILE`.
  4. Restart DayPlan.
- Existing linked users do **not** need to re-link, because DayPlan matches the linked `(issuer, subject)` pair—not the signing key.

For detailed authentication recovery steps (including lost passkeys), see [Authentication Recovery](../authentication/recovery.md).

## Official References

- [Nextcloud Admin Manual — Backup](https://docs.nextcloud.com/server/latest/admin_manual/maintenance/backup.html) (verified 2027-01-01)
- [Nextcloud Admin Manual — Restoring Backup](https://docs.nextcloud.com/server/latest/admin_manual/maintenance/restore.html) (verified 2027-01-01)
