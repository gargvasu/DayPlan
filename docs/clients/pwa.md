# Progressive Web App (PWA)

DayPlan ships as a lightweight, installable PWA whose service worker caches **only** the public static application shell. Private planner data and authentication endpoints are never cached.

For iOS-specific Safari 15.8 quirks and cookie isolation details, see [../safari-compatibility.md](../safari-compatibility.md).

## Web App Manifest

Served at `/manifest.webmanifest` with `Content-Type: application/manifest+json` and `Cache-Control: no-cache`:

- `name` / `short_name`: `DayPlan`
- `description`: `A rolling daily planner.`
- `id` / `start_url` / `scope`: `/`
- `display`: `standalone`
- `orientation`: `any`
- `background_color` / `theme_color`: `#ffffff`

### Icons

Served under `/icons/` with `Cache-Control: public, max-age=86400`:

| File | Size | Purpose |
| --- | --- | --- |
| `/icons/icon-192.png` | `192x192` | `any` |
| `/icons/icon-512.png` | `512x512` | `any` |
| `/icons/icon-maskable-512.png` | `512x512` | `maskable` |
| `/icons/apple-touch-icon.png` | `180x180` | iOS Home Screen icon |
| `/icons/favicon-32.png` | `32x32` | Browser favicon |

`/favicon.svg` is also provided for SVG-capable browsers.

## Standalone Mode & Theme Color Sync

- `index.html` sets `viewport-fit=cover`, `apple-mobile-web-app-capable="yes"`, `mobile-web-app-capable="yes"`, `apple-mobile-web-app-status-bar-style="black-translucent"`, and `apple-mobile-web-app-title="DayPlan"`.
- Light (`#ffffff`) and dark (`#0a0a0a`) `<meta name="theme-color">` tags match system preferences initially and are updated dynamically when the user overrides the theme in Settings.
- `theme-init.js` runs before first paint and reads `localStorage.getItem('dayplan.theme')` so standalone launches do not flash the wrong color scheme.

## Conservative Service-Worker Caching

Implemented in `web/public/sw.js` and registered via `web/src/pwa.ts` with `{ updateViaCache: 'none' }`.

### Always Network-Only (Never Intercepted or Cached)

- `/api`, `/api/*`, and `/healthz` (including all task data, settings, history, passkey ceremonies, and Sign in with Apple login/link/callback routes)
- All non-`GET` requests
- All cross-origin requests
- Redirected responses, non-OK error responses, and non-HTML navigation responses when updating cached `/`

### Cached Public Shell Only

- **Precached on install** into `dayplan-shell-<build-hash>`: `/`, `/manifest.webmanifest`, `/theme-init.js`, `/favicon.svg`, and the five icon files.
- **Cache-first:** `/assets/*` (Vite content-hashed immutable bundles; server sends `public, max-age=31536000, immutable`).
- **Stale-while-revalidate:** `/icons/*`, `/favicon.svg`, `/manifest.webmanifest`, `/theme-init.js`.
- **Network-first with shell fallback:** navigation requests (`request.mode === 'navigate'`) outside protected paths, falling back to cached `/` only if the network fails.

## Build-Stamped Update Lifecycle

1. At build time (`web/vite.config.ts`), Vite replaces the `__DAYPLAN_SW_VERSION__` placeholder in `dist/sw.js` with a deterministic build hash, rotating the cache name `dayplan-shell-<hash>` on every release.
2. The server serves `/`, `/sw.js`, `/manifest.webmanifest`, and `/theme-init.js` with `Cache-Control: no-cache` so browsers always revalidate the worker script and HTML shell.
3. On foreground return (`visibilitychange`), the client checks for service-worker updates (throttled to once every 5 minutes).
4. `sw.js` does **not** call `skipWaiting()` unconditionally during `install`. When a new build is waiting, `PwaBanner` displays **"A new version of DayPlan is ready."** with a **Refresh** button.
5. Clicking **Refresh** posts `{ type: 'SKIP_WAITING' }` to the waiting worker, activates it, deletes old `dayplan-shell-*` caches, and reloads the page once. This prevents deploys from silently interrupting an active task edit.

## Offline Banner & No Offline Mutations

- Offline task editing and background sync are **not** implemented.
- When `navigator.onLine` becomes `false`, `PwaBanner` displays:
  *"Offline — changes cannot be saved until you reconnect."*
- All API mutations require authoritative persistence on the server and fail honestly when offline or unreachable.
