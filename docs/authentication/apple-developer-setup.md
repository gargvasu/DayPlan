# Apple Developer Portal Setup

This guide walks through configuring Sign in with Apple identifiers and keys in the Apple Developer Portal using generic placeholder values:

- **Primary App ID**: `com.example.dayplan`
- **Services ID (`APPLE_CLIENT_ID`)**: `com.example.dayplan.web`
- **Domain**: `dayplan.example.com`
- **Return URL (`APPLE_REDIRECT_URI`)**: `https://dayplan.example.com/api/auth/apple/callback`

> [!WARNING]
> **Eligibility note:** Configuring Sign in with Apple for web requires an active **Apple Developer Program** membership. Apple may also enforce App Review / program eligibility rules for production services and domain verification; registering an identifier alone does not guarantee production acceptance.

## 1. Record Your Team ID

1. Sign in to the [Apple Developer Portal](https://developer.apple.com/account).
2. Open **Membership details** (top-right profile menu or Membership tab).
3. Copy your 10-character **Team ID** (example: `ABCDE12345`). This is your `APPLE_TEAM_ID`.

## 2. Create the Primary App ID

Web Sign in with Apple requires a primary App ID even if you only run the web app:

1. Go to **Certificates, Identifiers & Profiles → Identifiers**.
2. Click **+** → select **App IDs** → **App** → **Continue**.
3. Set:
   - **Description**: `DayPlan`
   - **Bundle ID**: Explicit → `com.example.dayplan`
4. Under **Capabilities**, check **Sign in with Apple** (leave default **Enable as a primary App ID**).
5. Click **Continue** → **Register**.

## 3. Create the Services ID (`APPLE_CLIENT_ID`)

1. Under **Identifiers**, click **+** → select **Services IDs** → **Continue**.
2. Set:
   - **Description**: `DayPlan Web`
   - **Identifier**: `com.example.dayplan.web` (this becomes `APPLE_CLIENT_ID`)
3. Click **Continue** → **Register**.
4. Open the newly created `com.example.dayplan.web` Services ID.
5. Check **Sign in with Apple** and click **Configure**:
   - **Primary App ID**: `com.example.dayplan`
   - **Domains and Subdomains**: `dayplan.example.com` (no `https://`, no trailing slash)
   - **Return URLs**: `https://dayplan.example.com/api/auth/apple/callback` (exact match, including scheme and path)
6. Click **Next** → **Done** → **Continue** → **Save**.

## 4. Create the Signing Key (`.p8`) and Record Key ID

1. Go to **Certificates, Identifiers & Profiles → Keys**.
2. Click **+**.
3. Set **Key Name** (e.g., `DayPlan Sign in with Apple`).
4. Check **Sign in with Apple** and click **Configure**.
5. Select **Primary App ID**: `com.example.dayplan` → **Save**.
6. Click **Continue** → **Register**.
7. Record the 10-character **Key ID** (example: `XYZ1234567`). This is your `APPLE_KEY_ID`.
8. Click **Download** to save the `.p8` file (for example `AuthKey_<KEY_ID>.p8`).

> [!CAUTION]
> **Apple lets you download the `.p8` private key only once.** Store an encrypted backup copy in your password manager/offline vault, never commit it to Git, and never place it inside Nextcloud.

## 5. Install Secrets on the DayPlan Host

Place both files in a protected directory (mode `0700`, files mode `0600`) owned by the operator/service user:

```bash
install -d -m 0700 /etc/dayplan/secrets
install -m 0600 AuthKey_<KEY_ID>.p8 /etc/dayplan/secrets/apple_signin.p8
```

Create `/etc/dayplan/secrets/apple_auth.env` (mode `0600`):

```bash
APPLE_AUTH_ENABLED=true
APPLE_TEAM_ID=ABCDE12345
APPLE_CLIENT_ID=com.example.dayplan.web
APPLE_KEY_ID=XYZ1234567
APPLE_REDIRECT_URI=https://dayplan.example.com/api/auth/apple/callback
APPLE_PRIVATE_KEY_FILE=/run/secrets/apple_signin.p8
```

Mount both files **read-only** into the DayPlan container and set `DAYPLAN_APPLE_CONFIG_FILE=/run/secrets/apple_auth.env` (see [Sign in with Apple](sign-in-with-apple.md)).

## 6. Link Inside DayPlan

1. Restart DayPlan and sign in with your passkey.
2. Go to Account / Security settings.
3. Verify with your passkey (fresh reauthentication) and select **Link Apple Account**.
4. Approve the prompt on Apple's site (using "Hide My Email" is completely fine—DayPlan matches `(issuer, subject)`, not email).
5. You will be redirected back to DayPlan with your Apple Account linked.

## Official References

- [Apple Developer — Configuring Your Environment for Sign in with Apple](https://developer.apple.com/documentation/signinwithapple/configuring-your-environment-for-sign-in-with-apple) (verified 2027-01-01)
- [Apple Developer — Certificates, Identifiers & Profiles (Account Help)](https://developer.apple.com/help/account/) (verified 2027-01-01)
- [Apple Developer Program Enrollment & Eligibility](https://developer.apple.com/programs/) (verified 2027-01-01)
