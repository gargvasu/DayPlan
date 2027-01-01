import { useSyncExternalStore } from 'react'

export type ThemePref = 'system' | 'light' | 'dark'
const KEY = 'dayplan.theme'

const listeners = new Set<() => void>()

export function readThemePref(): ThemePref {
  try {
    const v = localStorage.getItem(KEY)
    if (v === 'light' || v === 'dark' || v === 'system') return v
  } catch {
    // storage unavailable: fall back to following the system
  }
  return 'system'
}

function systemPrefersDark(): boolean {
  return (
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-color-scheme: dark)').matches
  )
}

const LIGHT_THEME_COLOR = '#ffffff'
const DARK_THEME_COLOR = '#0a0a0a'

function syncThemeColorMeta(pref: ThemePref): void {
  if (typeof document === 'undefined') return
  const lightMeta = document.querySelector(
    'meta[name="theme-color"][media*="light"]',
  )
  const darkMeta = document.querySelector(
    'meta[name="theme-color"][media*="dark"]',
  )
  const lightValue = pref === 'dark' ? DARK_THEME_COLOR : LIGHT_THEME_COLOR
  const darkValue = pref === 'light' ? LIGHT_THEME_COLOR : DARK_THEME_COLOR
  lightMeta?.setAttribute('content', lightValue)
  darkMeta?.setAttribute('content', darkValue)
}

export function applyTheme(pref: ThemePref): void {
  const dark = pref === 'dark' || (pref === 'system' && systemPrefersDark())
  const root = document.documentElement
  root.classList.toggle('dark', dark)
  root.classList.toggle('light', !dark)
  root.style.colorScheme = dark ? 'dark' : 'light'
  syncThemeColorMeta(pref)
}

export function setThemePref(pref: ThemePref): void {
  try {
    localStorage.setItem(KEY, pref)
  } catch {
    // not persisted; still applied for this session
  }
  applyTheme(pref)
  listeners.forEach((l) => {
    l()
  })
}

/** Call once before first render so the correct theme is on <html> immediately. */
export function initTheme(): void {
  applyTheme(readThemePref())
  if (typeof window.matchMedia === 'function') {
    window
      .matchMedia('(prefers-color-scheme: dark)')
      .addEventListener('change', () => {
        if (readThemePref() === 'system') applyTheme('system')
      })
  }
}

function subscribe(cb: () => void): () => void {
  listeners.add(cb)
  return () => listeners.delete(cb)
}

export function useThemePref(): ThemePref {
  return useSyncExternalStore(subscribe, readThemePref, () => 'system')
}
