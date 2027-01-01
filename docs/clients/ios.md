# DayPlan on iOS (iPhone & iPad)

DayPlan works in Safari on iPhone and iPad and installs as a standalone Home Screen web app (PWA). Minimum supported Safari version is **Safari 15.8 (iOS 15.8.8)**.

> **Compatibility status:** Tested on iOS 15.8.8 and modern iOS Safari. Standalone Sign in with Apple return flow and passkey behavior inside Home Screen mode should be spot-checked on each iOS version you use (see the physical-device checklist in [../safari-compatibility.md](../safari-compatibility.md)).

## Add to Home Screen

iOS Safari does not display Chromium-style install prompts. Install DayPlan manually:

### iOS 15.8

1. Open `https://dayplan.example.com` in Safari.
2. Tap the **Share** button (square with upward arrow) in the toolbar.
3. Scroll down and tap **Add to Home Screen**.
4. Confirm the name **DayPlan** and tap **Add**.

### Modern iOS

1. Open `https://dayplan.example.com` in Safari.
2. Tap **Share** (or **...** → **Share**, depending on the toolbar layout).
3. Tap **Add to Home Screen**.
4. Leave **Open as Web App** enabled (if shown) and tap **Add**.

## Safari 15.8 Compatibility Summary

Modern Tailwind CSS v4 opacity utilities compile to a `color-mix()` expression with a solid-color fallback for older browsers. Because Safari 15.8 lacks `color-mix()` (introduced in Safari 16.2), destructive buttons, overdue badges, and sheet backdrops previously degraded to solid opaque fills with unreadable text.

DayPlan fixes this centrally using explicit `rgba()` CSS custom properties with `@supports (color: color-mix(in lab, red, red))` upgrades so Safari 15.8 renders accessible contrast while Safari 16.2+ keeps the full OKLab appearance. The JavaScript build targets `['es2020', 'safari15']`.

For root-cause details, contrast ratios, and the full Safari 15.8 checklist, see [../safari-compatibility.md](../safari-compatibility.md).

## Authentication: Passkeys & Sign in with Apple

- **Passkeys** work on HTTPS origins whose hostname matches `DAYPLAN_RP_ID`. Modern iOS supports iCloud Keychain / synced passkeys seamlessly; older iOS 15.8 builds have more limited platform authenticator support depending on device and OS configuration.
- **Sign in with Apple** (optional, when configured on the server) uses full-page redirects rather than popups for Safari 15.8 compatibility. After authenticating at Apple, you are redirected back to DayPlan with a single-use transaction cookie (`__Host-dayplan_apple_tx`).
- Linking or unlinking an Apple account requires an active session plus fresh passkey reauthentication.

### Standalone Cookie Isolation

On iOS, **Safari browser tabs and an installed Home Screen PWA maintain separate cookie jars and `localStorage`**.

- Signing in inside Safari does **not** sign you in inside the installed Home Screen app.
- Sign in once inside the Home Screen app after installing it.
- Theme preference (`dayplan.theme`) is likewise stored separately between Safari and the standalone app.

## Layout, Orientation & Safe Areas

- DayPlan supports both **portrait** and **landscape** (`orientation: "any"` in the manifest).
- On phones and narrow tablets (below the `lg` breakpoint), navigation sits in a bottom tab bar with `env(safe-area-inset-bottom)` padding to clear the Home indicator.
- On wider screens (such as iPad landscape at `lg` and above), navigation switches to a sticky left sidebar (`w-60`).
- `viewport-fit=cover` and `dvh` sizing keep dialogs, bottom sheets, and keyboard interactions inside the visible viewport.

## Offline Behavior & Updates

- Offline task editing and background sync are **not** implemented. When offline, DayPlan shows an offline banner and API writes fail rather than reporting false success.
- When a new build is deployed, reopen the app and tap **Refresh** on the update banner (*"A new version of DayPlan is ready."*) to activate the new version without interrupting active edits.

See [pwa.md](pwa.md) for service-worker caching and update details.
