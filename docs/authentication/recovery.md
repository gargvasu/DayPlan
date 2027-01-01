# Authentication Recovery

This guide covers recovery when you lose access to a passkey, lose your Sign in with Apple signing key, hit a setup lockout, or need to restore `credentials.json`.

> [!TIP]
> **Best prevention:** Enroll **at least two passkeys** on separate authenticators (for example, a platform passkey synced via your password manager plus a hardware security key) and keep an encrypted off-host backup of `/var/lib/dayplan/auth/credentials.json`.

## Keeping Backup Passkeys

DayPlan supports up to **16** enrolled passkeys (`MAX_PASSKEYS`). Having a second passkey enrolled before an incident lets you sign in and add replacements immediately without touching the server filesystem.

## Scenario 1: Lost One Passkey (Another Still Works)

1. Sign in with your remaining backup passkey.
2. Enroll a replacement passkey on your new device or security key via **Add passkey** (`POST /api/auth/register/start` → `finish`).
3. If your lost device was shared or stolen and you want to revoke the missing credential immediately, note that DayPlan keeps all enrolled passkeys in `credentials.json` and currently requires careful host-level maintenance to prune individual entries (or re-enrolling fresh credentials after backing up `credentials.json`).

## Scenario 2: Lost All Passkeys (Host Access Required)

If you lose every passkey—and you still have host shell access to the DayPlan server—your planner data in storage (`local` or `Nextcloud/WebDAV`) is completely intact and unaffected:

1. **Stop DayPlan**.
2. **Back up** the existing `/var/lib/dayplan/auth/credentials.json` to a safe location before removing it:
   ```bash
   mv /var/lib/dayplan/auth/credentials.json /var/lib/dayplan/auth/credentials.json.bak
   ```
3. **Start DayPlan**. Because `credentials.json` is now absent, DayPlan re-enters `setup_required` state and prints a fresh one-time `XXXXX-XXXXX` setup code in the startup logs.
4. Read the setup code from the logs and enroll your new primary **and** backup passkeys at `https://dayplan.example.com`.
5. If Sign in with Apple was previously linked, re-link it after signing in with your new passkey and completing fresh reauthentication.
6. Securely delete the old `.bak` file once recovery is verified.

> [!NOTE]
> Even if Sign in with Apple is still linked and usable for sign-in, linking/unlinking Apple and enrolling additional passkeys should always have a working passkey available. Always re-enroll a passkey promptly if all passkeys are lost.

## Scenario 3: Lost or Deleted Apple Signing Key (`.p8`)

If `/etc/dayplan/secrets/apple_signin.p8` is lost:

- **Passkeys and planner data are completely unaffected.** Continue signing in with a passkey.
- Apple does not permit re-downloading an existing `.p8` key.
- Generate a new Sign in with Apple key in the [Apple Developer Portal](https://developer.apple.com/account), update `APPLE_KEY_ID` and `APPLE_PRIVATE_KEY_FILE` (read-only mount), restart DayPlan, and revoke the old key in the portal.
- Your linked Apple Account continues working without re-linking because DayPlan matches the linked `(issuer, subject)` pair—not the signing key.

## Scenario 4: Setup Code Lockout / Rate Limits

- After **10 failed attempts** entering the bootstrap setup code, DayPlan locks enrollment for **15 minutes** and returns `429 too_many_attempts`.
- Wait 15 minutes for the lock to expire—or restart `dayplan-server` if you are the host operator (which clears the in-memory lockout and, if no credentials exist yet, prints a fresh setup code).
- Remember that the setup code is case- and separator-insensitive (`XXXXX-XXXXX` matches `xxxxxxxxxx`).

## Scenario 5: Restoring `credentials.json` Safely

If you need to restore `credentials.json` from an encrypted backup (for example after rebuilding the host):

1. **Stop DayPlan**.
2. Confirm the backup matches the **same** `DAYPLAN_RP_ID` and `DAYPLAN_ORIGIN` (passkeys will fail verification under any different RP ID/origin).
3. Restore the file with strict permissions:
   ```bash
   install -d -m 0700 /var/lib/dayplan/auth
   install -m 0600 credentials.json /var/lib/dayplan/auth/credentials.json
   ```
4. Ensure ownership matches the user/UID running the DayPlan process.
5. **Start DayPlan**. If the file is corrupt, truncated, or unreadable, DayPlan intentionally refuses to start rather than silently reopening enrollment—verify file integrity and permissions if startup fails.
6. Sign in with your passkey and verify your planner loads cleanly.

## Official References

- [W3C Web Authentication (WebAuthn) Specification](https://www.w3.org/TR/webauthn-3/) (verified 2027-01-01)
- [Apple Developer — Sign in with Apple Documentation](https://developer.apple.com/documentation/signinwithapple) (verified 2027-01-01)
