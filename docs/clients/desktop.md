# DayPlan on Desktop (macOS, Linux, Windows)

DayPlan runs cleanly in desktop browsers and can be used in a regular tab or installed as a standalone window where the browser supports PWA installation.

> **Compatibility status:** macOS Chrome/Safari/WebKit development flows have been exercised during project development; **Linux and Windows desktop browsers have not yet been physically verified** and are documented here as expected compatibility.

## Supported Browsers

| Platform | Browser | Status |
| --- | --- | --- |
| macOS | Safari | Expected / spot-check with real passkeys |
| macOS | Chrome / Chromium | Verified during automated WebAuthn E2E / dev |
| macOS | Firefox | Expected compatibility |
| Linux | Chrome / Chromium, Firefox | Expected compatibility |
| Windows | Edge, Chrome, Firefox | Expected compatibility |

All desktop browsers with modern ES2020, CSS custom properties, and WebAuthn support can use DayPlan. Older browsers without `color-mix()` receive explicit `rgba()` surface fallbacks (see [../safari-compatibility.md](../safari-compatibility.md)).

## Layout & Navigation

- Below the `lg` viewport breakpoint (narrow windows / split-screen panes), navigation renders as a fixed bottom tab bar.
- At `lg` and wider, DayPlan switches to a **sticky left sidebar** (`w-60`) alongside the main scrollable content area.
- The sidebar also displays the subtle storage health indicator (`All changes synchronized`, or a warning state when storage is degraded, read-only, unavailable, or requires authentication).
- Light, dark, and system themes sync dynamically to the page and `<meta name="theme-color">` tags, with a pre-paint initialization script (`theme-init.js`) reading `dayplan.theme` from `localStorage` to avoid flash-of-wrong-theme.

## Passkeys & Security Keys

- **macOS:** Touch ID / iCloud Keychain passkeys in Safari and Chrome; cross-device QR flow or USB/NFC security keys (e.g., YubiKey) across browsers.
- **Windows:** Windows Hello (TPM/PIN/biometrics) or synced/hardware passkeys (expected).
- **Linux:** Hardware security keys (FIDO2/CTAP2) or password-manager passkey providers (expected).
- For local development on `http://localhost:8080` or `http://localhost:5173`, WebAuthn allows loopback HTTP origins. For remote servers, **HTTPS** is mandatory and `DAYPLAN_RP_ID` must match the exact hostname in `DAYPLAN_ORIGIN`.

## Desktop Window Installation

- **Chrome / Edge (macOS, Linux, Windows):** Click the install icon in the address bar (or menu → **Save and share** / **Apps** → **Install DayPlan**) to open DayPlan in a standalone window.
- **macOS Safari (Sonoma and later):** **File → Add to Dock** opens DayPlan as a standalone web app.

## Limitations

- **No offline editing or background sync:** DayPlan is strictly online for task mutations; offline writes are not queued or replayed.
- **Session lifetime:** Sessions are stored in server memory only (restarting the server signs out all sessions). Idle timeout is 12 hours sliding; absolute timeout is 30 days.
