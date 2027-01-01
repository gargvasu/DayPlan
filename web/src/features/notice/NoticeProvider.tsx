import { AlertTriangle, Check, X } from 'lucide-react'
import { useCallback, useMemo, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import {
  describeError,
  NoticeContext,
  type Notice,
  type NoticeApi,
} from './notice-context.ts'

export function NoticeProvider({ children }: { children: ReactNode }) {
  const [notices, setNotices] = useState<Notice[]>([])
  const seq = useRef(0)

  const dismiss = useCallback((id: number) => {
    setNotices((l) => l.filter((n) => n.id !== id))
  }, [])

  const push = useCallback(
    (kind: Notice['kind'], message: string) => {
      seq.current += 1
      const id = seq.current
      setNotices((l) => [...l.slice(-2), { id, kind, message }])
      if (kind === 'info') {
        window.setTimeout(() => {
          dismiss(id)
        }, 3500)
      }
    },
    [dismiss],
  )

  const api = useMemo<NoticeApi>(
    () => ({
      info: (m) => {
        push('info', m)
      },
      error: (e, prefix) => {
        const d = describeError(e, prefix)
        push(d.kind, d.message)
      },
    }),
    [push],
  )

  return (
    <NoticeContext.Provider value={api}>
      {children}
      <div
        className="pointer-events-none fixed inset-x-0 bottom-[calc(8.5rem+env(safe-area-inset-bottom))] z-[60] flex flex-col items-center gap-2 px-3 lg:bottom-24"
        aria-live="polite"
      >
        {notices.map((n) => (
          <div
            key={n.id}
            role={n.kind === 'info' ? 'status' : 'alert'}
            className={cn(
              'pointer-events-auto flex w-full max-w-md items-start gap-2.5 rounded-2xl border px-3.5 py-3 text-sm shadow-lg',
              n.kind === 'info' && 'bg-card text-card-foreground',
              n.kind === 'error' &&
                'border-destructive/30 bg-card text-card-foreground',
              n.kind === 'unknown' &&
                'border-amber-500/40 bg-amber-50 text-amber-950 dark:bg-amber-950 dark:text-amber-50',
            )}
          >
            {n.kind === 'info' ? (
              <Check className="mt-0.5 size-4 shrink-0 text-tint" />
            ) : (
              <AlertTriangle
                className={cn(
                  'mt-0.5 size-4 shrink-0',
                  n.kind === 'error' ? 'text-destructive' : 'text-amber-600',
                )}
              />
            )}
            <div className="min-w-0 flex-1">
              <p>{n.message}</p>
              {n.kind === 'unknown' && (
                <Button
                  size="sm"
                  variant="outline"
                  className="mt-2 h-9 px-3 text-sm"
                  onClick={() => {
                    window.location.reload()
                  }}
                >
                  Reload now
                </Button>
              )}
            </div>
            <button
              type="button"
              aria-label="Dismiss"
              className="-m-2 grid size-11 shrink-0 place-items-center rounded-full text-muted-foreground"
              onClick={() => {
                dismiss(n.id)
              }}
            >
              <X className="size-4" />
            </button>
          </div>
        ))}
      </div>
    </NoticeContext.Provider>
  )
}
