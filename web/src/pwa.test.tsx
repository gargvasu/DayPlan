import { act, render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { buttonVariants } from '@/components/ui/button'
import { PwaBanner } from '@/features/shell/PwaBanner'
import { applyTheme, setThemePref } from '@/lib/theme'

describe('Safari 15.8 compatibility & PWA invariants', () => {
  it('destructive button avoids Tailwind alpha modifiers that fall back to solid red', () => {
    const classes = buttonVariants({ variant: 'destructive' })
    expect(classes).toContain('bg-[var(--destructive-surface)]')
    expect(classes).toContain('text-destructive')
    expect(classes).toContain('hover:bg-[var(--destructive-surface-hover)]')
    expect(classes).toContain('active:bg-[var(--destructive-surface-hover)]')
    expect(classes).toContain(
      'focus-visible:border-[var(--destructive-border)]',
    )
    expect(classes).toContain('focus-visible:ring-[var(--destructive-ring)]')
    expect(classes).not.toMatch(/bg-destructive\/\d+/)
    expect(classes).not.toMatch(/hover:bg-destructive\/\d+/)
  })

  it('syncs theme-color meta tags when theme preference changes', () => {
    document.head.innerHTML =
      '<meta name="theme-color" media="(prefers-color-scheme: light)" content="#ffffff" />' +
      '<meta name="theme-color" media="(prefers-color-scheme: dark)" content="#0a0a0a" />'

    setThemePref('dark')
    expect(
      Array.from(document.querySelectorAll('meta[name="theme-color"]')).map(
        (m) => m.getAttribute('content'),
      ),
    ).toEqual(['#0a0a0a', '#0a0a0a'])

    applyTheme('light')
    expect(
      Array.from(document.querySelectorAll('meta[name="theme-color"]')).map(
        (m) => m.getAttribute('content'),
      ),
    ).toEqual(['#ffffff', '#ffffff'])

    applyTheme('system')
    expect(
      Array.from(document.querySelectorAll('meta[name="theme-color"]')).map(
        (m) => m.getAttribute('content'),
      ),
    ).toEqual(['#ffffff', '#0a0a0a'])
  })

  it('PwaBanner shows an offline notice when the browser goes offline', () => {
    const original = Object.getOwnPropertyDescriptor(navigator, 'onLine')
    Object.defineProperty(navigator, 'onLine', {
      configurable: true,
      get: () => true,
    })
    try {
      render(<PwaBanner />)
      expect(
        screen.queryByText(/offline — changes cannot be saved/i),
      ).not.toBeInTheDocument()

      Object.defineProperty(navigator, 'onLine', {
        configurable: true,
        get: () => false,
      })
      act(() => {
        window.dispatchEvent(new Event('offline'))
      })
      expect(
        screen.getByText(/offline — changes cannot be saved/i),
      ).toBeInTheDocument()
    } finally {
      if (original) {
        Object.defineProperty(navigator, 'onLine', original)
      }
      vi.restoreAllMocks()
    }
  })
})
