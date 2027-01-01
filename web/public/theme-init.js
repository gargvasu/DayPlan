// Blocking, same-origin (CSP forbids inline scripts): applies the saved theme before first paint.
// Key and classes are shared with web/src/lib/theme.ts: localStorage "dayplan.theme" = light | dark | system.
;(function () {
  var theme = 'system'
  try {
    theme = localStorage.getItem('dayplan.theme') || 'system'
  } catch (_) {
    /* storage blocked: fall back to system */
  }
  var dark =
    theme === 'dark' ||
    (theme !== 'light' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-color-scheme: dark)').matches)
  var root = document.documentElement
  root.classList.toggle('dark', dark)
  root.classList.toggle('light', !dark)
  root.style.colorScheme = dark ? 'dark' : 'light'
})()
