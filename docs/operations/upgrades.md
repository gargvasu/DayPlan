# Upgrading DayPlan

DayPlan ships as a single distroless container image with the React frontend embedded inside the Rust binary. Upgrades replace the running container with an image built from a pinned commit.

> **Important:** Because sessions are stored in server memory only, restarting or replacing the container signs out all active sessions.

## Safe Upgrade Procedure

1. **Back up state first** (excluding secrets stored separately):
   - Local storage mode: archive `/var/lib/dayplan/storage` and `/var/lib/dayplan/auth` (`credentials.json`).
   - WebDAV mode: archive `/var/lib/dayplan/auth` and snapshot/export your WebDAV planner namespace if desired.
   - Keep backups readable only by the operator (`chmod 600`), and store backup archives outside public web roots.

2. **Check release notes & breaking changes:**
   - Review changes between your current commit and the target commit (especially `DAYPLAN_*` env vars, storage schema/persistence modes, and auth changes).

3. **Pull or build from a pinned commit:**
   ```sh
   cd /opt/dayplan/src
   git fetch origin
   git checkout <pinned-commit-sha>
   docker build -t dayplan:<short-sha> .
   ```
   Update the image tag in your Compose file (or `.env`) outside Git to match `dayplan:<short-sha>`. Keep the previous image tag available for quick rollback.

4. **Recreate the container:**
   ```sh
   cd /opt/dayplan
   docker compose up -d --force-recreate
   ```
   The process handles `SIGTERM` gracefully before exiting.

5. **Verify health and logs:**
   ```sh
   curl -fsS http://127.0.0.1:8080/healthz
   docker compose ps
   docker compose logs --tail=50
   ```
   Confirm:
   - `/healthz` returns `200 ok`.
   - Logs show `auth initialized` and `listening` with the expected origin and version.
   - No startup errors (`cannot open task storage`, WebDAV credential failures, or invalid Apple config).
   - After signing in, check `GET /api/storage/health` or the sidebar storage status badge shows `synced` (`All changes synchronized`).

6. **Update client PWAs:**
   - Existing browser tabs and installed PWAs detect the new build-stamped service worker on their next load or foreground return (throttled to 5 min) and show **"A new version of DayPlan is ready."** with a **Refresh** button.

## Rollback & WebDAV Caveat

- To roll back the binary/UI, point your Compose file back to the previous image tag and run `docker compose up -d --force-recreate`.
- **Caveat after WebDAV or schema writes:** Rolling back the container image does **not** roll back data already written to local storage or WebDAV (`immutable_revisions` objects, head pointers, or newer document schema versions). If a release introduced a newer storage format, an older binary will refuse to open the newer format rather than corrupting it. Restore from your pre-upgrade backup only if you explicitly intend to revert data written after the upgrade.
- If rolling back fails to open `credentials.json`, restore the pre-upgrade `auth/credentials.json` backup with mode `0600`.
