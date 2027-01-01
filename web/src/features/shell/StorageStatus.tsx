import { useEffect, useState } from 'react'
import { api, isAbort } from '@/lib/api'
import type { StorageHealth, StorageStatusCode } from '@/lib/types'
import { cn } from '@/lib/utils'

const POLL_MS = 30_000

const LABELS: Record<StorageStatusCode, string> = {
  synced: 'All changes synchronized',
  pending: 'Saved locally — sync pending',
  syncing: 'Synchronizing…',
  unavailable: 'Storage temporarily unavailable',
  read_only: 'Read-only mode',
  auth_required: 'Storage authentication required',
  quota_exceeded: 'Storage quota exceeded',
  conflict: 'Conflict requires attention',
}

function dotClass(status: StorageStatusCode): string {
  switch (status) {
    case 'synced':
      return 'bg-emerald-500'
    case 'pending':
    case 'syncing':
      return 'bg-amber-500'
    case 'unavailable':
    case 'read_only':
      return 'bg-orange-500'
    case 'auth_required':
    case 'quota_exceeded':
    case 'conflict':
      return 'bg-destructive'
  }
}

function useStorageHealth(): StorageHealth | null {
  const [health, setHealth] = useState<StorageHealth | null>(null)

  useEffect(() => {
    let active = true
    let ctrl: AbortController | null = null

    const load = () => {
      ctrl?.abort()
      ctrl = new AbortController()
      api
        .storageHealth(ctrl.signal)
        .then((data) => {
          if (active) setHealth(data)
        })
        .catch((e: unknown) => {
          if (isAbort(e)) return
        })
    }

    load()
    const timer = window.setInterval(load, POLL_MS)
    const onVisible = () => {
      if (document.visibilityState === 'visible') load()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      active = false
      ctrl?.abort()
      window.clearInterval(timer)
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [])

  return health
}

/** Subtle sidebar indicator showing storage durability and sync status. */
export function StorageStatusBadge() {
  const health = useStorageHealth()
  if (!health) return null
  const label = LABELS[health.status]
  return (
    <div
      role="status"
      aria-live="polite"
      className="mt-auto flex items-center gap-2 rounded-xl px-3 py-2 text-xs text-muted-foreground"
      title={`${label} (${health.provider} · ${health.consistency_mode})`}
    >
      <span
        className={cn('size-2 shrink-0 rounded-full', dotClass(health.status))}
        aria-hidden="true"
      />
      <span className="truncate">{label}</span>
    </div>
  )
}

/** Compact top notice shown only when storage is degraded, read-only or needs attention. */
export function StorageStatusBanner() {
  const health = useStorageHealth()
  if (!health || health.status === 'synced') return null
  const label = LABELS[health.status]
  return (
    <div
      role="status"
      aria-live="polite"
      className="mt-3 flex items-center gap-2 rounded-xl border bg-muted/60 px-3 py-2 text-xs text-foreground"
    >
      <span
        className={cn('size-2 shrink-0 rounded-full', dotClass(health.status))}
        aria-hidden="true"
      />
      <span>{label}</span>
    </div>
  )
}
