# DayPlan on Android

DayPlan is a standard Progressive Web App served over HTTPS with a web app manifest, maskable icon, and conservative service worker.

> **Compatibility status:** Android browsers have not yet been physically verified for this project. The notes below reflect **expected compatibility** based on standard web platform support.

## Installation

### Chrome / Edge (Expected)

1. Open `https://dayplan.example.com`.
2. Tap the browser menu (**⋮**) and choose **Install app** or **Add to Home screen** (or tap the install prompt if shown).
3. Launch **DayPlan** from the launcher or app drawer. DayPlan uses the `512x512` maskable icon (`icons/icon-maskable-512.png`) for adaptive launcher shapes.

### Firefox (Expected)

1. Open `https://dayplan.example.com`.
2. Tap the menu (**⋮**) and choose **Install** / **Add to Home screen**.

## Passkeys

- Expected to work on Android 9+ with Google Password Manager or another WebAuthn-compatible credential manager in Chrome, Edge, and current Firefox builds.
- The server must be served over HTTPS with `DAYPLAN_ORIGIN` and `DAYPLAN_RP_ID` matching the exact hostname you visit.
- Because DayPlan uses WebAuthn user verification and standard discoverable/credential flows via `webauthn-rs`, synced passkeys or hardware security keys should work without special client setup.

## Sign in with Apple

When Sign in with Apple is enabled on the server:

- DayPlan initiates a full-page redirect to Apple's authorization endpoint and receives a cross-site `POST` (`form_post`) callback at `/api/auth/apple/callback`.
- Because `SameSite=Lax` cookies are withheld on cross-site `POST` requests, the server uses a short-lived single-use transaction cookie (`__Host-dayplan_apple_tx` with `SameSite=None; Secure; HttpOnly; Max-Age=300`) while keeping the main session cookie `SameSite=Lax; HttpOnly; Secure`.
- In browsers that strictly block third-party / `SameSite=None` cookies during cross-site redirects, complete login with a passkey instead.
- Linking or unlinking an Apple account requires an existing session and fresh passkey verification.

## Limitations

- **No offline editing or background sync:** Offline task mutations are not implemented. An offline banner appears when connectivity drops, and writes require a live connection to the server.
- **No push notifications:** DayPlan does not register push subscriptions or send background reminders.
- **Browser cookie scoping:** Keep the same HTTPS hostname (`dayplan.example.com`) when launching the installed PWA so session cookies remain valid.
