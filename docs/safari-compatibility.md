# Safari 15.8 Compatibility & iOS PWA Guide

Minimum supported Safari version: **Safari 15.8 (iOS 15.8.8, iPhone 7)**.
Essential functionality must work reliably on Safari 15.8; visual enhancements degrade gracefully without user-agent sniffing or downgrading the React/Vite/Tailwind stack.

Evidence status is labeled explicitly below: **Verified**, **Not yet verified on device**, or **Platform constraint**.

## 1. Confirmed Issue: Tailwind CSS v4 `bg-<color>/<alpha>` on Safari < 16.2

- **Status:** Verified root cause in compiled CSS + confirmed on physical iPhone 7 (iOS 15.8.8); fix verified in compiled CSS and awaiting physical-device re-check.
- **Symptom:** Destructive buttons (Delete task, Confirm task deletion, Sign out) rendered a solid bright red background with invisible red text and icons on iPhone 7, while rendering normally on iPhone 12 Pro Max (modern iOS).
- **Root cause:**
  Tailwind CSS v4 compiles opacity-modified semantic utilities such as `bg-destructive/10` and `dark:bg-destructive/20` into two layers:
  ```css
  /* Fallback evaluated by Safari < 16.2 (no color-mix() support) */
  .bg-destructive\/10 { background-color: var(--destructive); }
  /* Enhancement evaluated by Safari 16.2+ */
  @supports (color: color-mix(in lab, red, red)) {
    .bg-destructive\/10 {
      background-color: color-mix(in oklab, var(--destructive) 10%, transparent);
    }
  }
  ```
  Because Safari 15.8 lacks `color-mix()` (shipped in Safari 16.2), the background falls back to **100% opaque `var(--destructive)`** (`#e40014` light / `#ff6568` dark). `.text-destructive` and SVG `currentColor` resolve to the exact same color, producing **1.00:1 contrast** (invisible text and icons).
- **Other affected utilities found in the same audit:**
  - `bg-amber-500/15` on overdue badges (`TaskRow.tsx`) — solid amber fallback (`2.34:1` light / `1.29:1` dark contrast).
  - `bg-black/40` on sheet backdrop (`sheet.tsx`) — solid opaque black scrim behind bottom sheets.
- **Central fix (no downgrade, preserves modern browsers):**
  - Define explicit `rgba(...)` CSS custom properties in `web/src/index.css` for `:root`, `.dark`, and `@media (prefers-color-scheme: dark)` (`--destructive-surface`, `--destructive-surface-hover`, `--destructive-border`, `--destructive-ring`, `--amber-surface`, `--overlay-scrim`).
  - Upgrade them inside `@supports (color: color-mix(in lab, red, red))` so modern browsers retain identical OKLab `color-mix()` colors.
  - Reference those tokens directly in `button.tsx` (`destructive` variant), `TaskSheet.tsx`, `TaskRow.tsx`, `sheet.tsx`, and `PwaBanner.tsx`.
- **Contrast ratios (computed sRGB over `#fff` light / `#171717` dark card or `#0a0a0a` bg):**
  - Destructive button light: `1.00:1` → **`4.09:1`** (hover `3.39:1`).
  - Destructive button dark: `1.00:1` → **`4.65:1`** (hover `3.85:1`).
  - Overdue badge light: `2.34:1` → **`4.47:1`**.
  - Overdue badge dark: `1.29:1` → **`9.51:1`**.

## 2. Legacy CSS & JS Compatibility Checklist

- **JS build target:** `build.target: ['es2020', 'safari15']` in `web/vite.config.ts`. Remember that a JS target does **not** guarantee CSS compatibility.
- **Safe on Safari 15.8 (checked):**
  - `dvh` / `min-h-dvh` / `max-h-[92dvh]` (Safari 15.4+).
  - `-webkit-backdrop-filter` (emitted by Tailwind v4 alongside `backdrop-filter`).
  - `env(safe-area-inset-*)` with `viewport-fit=cover`.
  - `rgba()` colors and CSS custom properties.
  - Pre-paint blocking script (`web/public/theme-init.js`) reading `localStorage.getItem('dayplan.theme')` (fixed from earlier `'dayplan-theme'` mismatch).
- **Avoid without explicit fallback on Safari < 16.2:**
  - Any `bg-<semantic>/<alpha>` paired with `text-<semantic>` (guaranteed 1:1 invisible fallback).
  - Unprotected `bg-black/<alpha>` overlays or `bg-amber-*/<alpha>` badges.
  - Assuming `color-mix()`, `light-dark()`, or `:has()` are available without `@supports` or benign degradation.

## 3. iOS PWA Installation

Safari on iOS does not use Chromium's `beforeinstallprompt`. Install manually:

- **iOS 15.8 (iPhone 7):**
  1. Open `https://<your-dayplan-host>` in Safari.
  2. Tap the **Share** button (square with upward arrow) in the bottom toolbar.
  3. Scroll and tap **Add to Home Screen**.
  4. Confirm the name **DayPlan** and tap **Add**.
- **Modern iOS (iPhone 12 Pro Max):**
  1. Open `https://<your-dayplan-host>` in Safari.
  2. Tap **Share** (or `...` → **Share** depending on iOS layout).
  3. Tap **Add to Home Screen**.
  4. Leave **Open as Web App** enabled (if shown) and tap **Add**.

Manifest & metadata (`web/public/manifest.webmanifest`, `web/index.html`):
- `name` / `short_name`: `DayPlan`
- `id` / `start_url` / `scope`: `/`
- `display`: `standalone`, `orientation`: `any` (portrait and landscape supported)
- Icons: `192x192` (`any`), `512x512` (`any`), `512x512` (`maskable`), `180x180` `apple-touch-icon.png`, `32x32` `favicon-32.png`
- `theme-color`: `#ffffff` (light) / `#0a0a0a` (dark), updated dynamically in `web/src/lib/theme.ts` when overriding system theme.

## 4. Standalone Authentication & Safari Cookie Restrictions

- **Platform constraint — Cookie isolation:** On iOS, Safari browser tabs and an installed Home Screen standalone PWA use **separate cookie jars and `localStorage`**. Signing in inside Safari does **not** automatically sign you in inside the installed Home Screen app; sign in once inside the PWA.
- **Session cookie:** `__Host-dayplan_session` stays `SameSite=Lax; HttpOnly; Secure; Path=/`.
- **Sign in with Apple cross-site `form_post`:**
  - Full-page redirects (`/api/auth/apple/login`, `/api/auth/apple/link`) are used for Safari 15.8 compatibility.
  - Because browsers withhold `SameSite=Lax` cookies on cross-site `POST` requests, the single-use transaction cookie `__Host-dayplan_apple_tx` uses `SameSite=None; Secure; HttpOnly; Max-Age=300`.
  - `/api/auth/apple/callback` validates `state`, `nonce`, browser-binding cookie, Apple RS256 ID token, and (for linking) `session_hash` server-side via `is_hash_alive()`.
- **Not yet verified on physical devices in standalone PWA mode:** Return-to-standalone behavior after `appleid.apple.com` redirect, authentication cancellation, sign-out + re-login, and passkey prompt inside Home Screen launch on both iOS 15.8.8 and modern iOS. Test using the checklist below.

## 5. Service-Worker Security & Update Lifecycle

Implemented in `web/public/sw.js`, `web/src/pwa.ts`, `web/vite.config.ts`, and `web/src/features/shell/PwaBanner.tsx`:

- **Never intercepted or cached (network-only):**
  - All `/api`, `/api/*`, and `/healthz` requests (including `/api/auth/apple/*` login, link, and `form_post` callback).
  - All non-`GET` requests.
  - All cross-origin requests.
  - Redirected responses (`!response.redirected`), error responses (`!response.ok`), and non-HTML navigation responses when updating cached `'/'`.
- **Cached (public static shell only):**
  - Precached shell files: `/`, `/manifest.webmanifest`, `/theme-init.js`, `/favicon.svg`, and the 5 icon files.
  - `/assets/*` (Vite content-hashed immutable bundles): cache-first.
  - `/icons/*`, `/favicon.svg`, `/manifest.webmanifest`, `/theme-init.js`: stale-while-revalidate.
  - Navigation (`request.mode === 'navigate'`, excluding `/api*` & `/healthz`): network-first with cached `'/'` offline fallback.
- **No offline mutations or background sync:** When offline (`navigator.onLine === false`), `PwaBanner` displays *"Offline — changes cannot be saved until you reconnect."* and API calls fail honestly rather than reporting persistence.
- **Safe versioned updates:**
  - `vite.config.ts` stamps a deterministic SHA-256 build hash into `dist/sw.js` (`__DAYPLAN_SW_VERSION__`), rotating `dayplan-shell-<hash>` on every deploy.
  - Registered with `{ updateViaCache: 'none' }`; foreground `visibilitychange` checks for updates (throttled to 5 min).
  - `sw.js` does **not** call `skipWaiting()` unconditionally in `install`. When a new build is waiting, `PwaBanner` shows *"A new version of DayPlan is ready. [Refresh]"* so active task edits are never interrupted. Tapping **Refresh** posts `{ type: 'SKIP_WAITING' }`, activates the new SW, deletes obsolete `dayplan-shell-*` caches, and reloads once.

## 6. Physical-Device Acceptance Checklist

Run on **both** iPhone 7 (iOS 15.8.8) and iPhone 12 Pro Max (modern iOS):

1. Open installed **DayPlan** PWA from Home Screen in **light** and **dark** modes.
2. Confirm no wrong-theme flash on cold launch and status bar matches theme.
3. Open a task → verify **Delete task** button shows muted red background with readable red text & trash icon.
4. Tap **Delete task** → verify confirm **Delete** button is readable in both light and dark modes (plus pressed/active state).
5. Open **Settings** → verify **Sign out** button is readable in both light and dark modes.
6. Verify overdue badge (`Carried over · ...`) is readable (muted amber pill, not solid orange) and sheet backdrop dims (not opaque black).
7. Rotate to **landscape** and back to portrait; verify safe areas, tab bar, keyboard input, and sheets stay usable.
8. Sign out and sign back in using **Sign in with Apple** (and passkey where supported) from inside the Home Screen PWA; verify cancellation returns cleanly to login without a stuck screen.
9. Turn on Airplane Mode briefly → verify offline banner appears and attempting a task edit fails honestly rather than showing saved. Reconnect → confirm refresh works.
10. After a subsequent deploy, reopen the PWA → verify *"A new version of DayPlan is ready"* appears and **Refresh** updates cleanly without losing data.
