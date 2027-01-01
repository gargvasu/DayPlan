import { History as HistoryIcon, RotateCcw } from 'lucide-react'
import { useState } from 'react'
import { EmptyState } from '@/components/EmptyState'
import { ErrorState } from '@/components/ErrorState'
import { Button } from '@/components/ui/button'
import { Skeleton } from '@/components/ui/skeleton'
import { Spinner } from '@/components/ui/spinner'
import { useHistory } from '@/hooks/useHistory'
import { useRefreshOnFocus } from '@/hooks/useRefreshOnFocus'
import { api } from '@/lib/api'
import { dayHeading, formatShort, formatTime } from '@/lib/dates'
import { groupHistory } from '@/lib/plan'
import { useNotice } from '../notice/notice-context.ts'
import { useApp } from '../shell/app-context.ts'

export function HistoryView() {
  const { settings, today } = useApp()
  const tz = settings.timezone
  const h = useHistory()
  const notice = useNotice()
  const [busyId, setBusyId] = useState<string | null>(null)

  useRefreshOnFocus(() => void h.reload())

  const reopen = async (id: string) => {
    setBusyId(id)
    try {
      await api.reopenTask(id)
      h.removeLocal(id)
      notice.info('Task reopened')
    } catch (e) {
      notice.error(e, "Couldn't reopen task")
      void h.reload()
    } finally {
      setBusyId(null)
    }
  }

  const groups = groupHistory(h.items, tz)

  return (
    <div className="flex flex-col gap-4 pb-6">
      <header className="pt-[max(1.25rem,env(safe-area-inset-top))]">
        <h1 className="text-[2rem] leading-tight font-bold tracking-tight">
          History
        </h1>
        <p className="text-sm text-muted-foreground">
          {h.loaded ? `${String(h.total)} completed` : 'Completed tasks'}
        </p>
      </header>

      {!h.loaded && h.error ? (
        <ErrorState
          error={h.error}
          title="Couldn't load history"
          onRetry={() => void h.reload()}
        />
      ) : !h.loaded ? (
        <div
          className="flex flex-col gap-2"
          aria-busy="true"
          aria-label="Loading history"
        >
          <Skeleton className="h-6 w-32" />
          <Skeleton className="h-40 rounded-2xl" />
        </div>
      ) : groups.length === 0 ? (
        <div className="rounded-2xl border bg-card">
          <EmptyState icon={<HistoryIcon />} title="No completed tasks yet">
            Tasks you finish will show up here.
          </EmptyState>
        </div>
      ) : (
        groups.map((g) => {
          const heading = dayHeading(g.date, today)
          return (
            <section key={g.date} aria-label={`Completed ${heading.title}`}>
              <h2 className="sticky top-[env(safe-area-inset-top)] z-10 -mx-4 flex items-baseline gap-2 bg-background/90 px-4 py-2 text-lg font-bold backdrop-blur-md">
                {heading.title}
                <span className="text-sm font-normal text-muted-foreground">
                  {heading.subtitle}
                </span>
              </h2>
              <ul className="overflow-hidden rounded-2xl border bg-card">
                {g.items.map((t) => (
                  <li
                    key={t.id}
                    className="flex items-center gap-2 border-b border-border/60 py-2 pr-1 pl-4 last:border-b-0"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="text-base break-words text-muted-foreground line-through">
                        {t.title}
                      </p>
                      <p className="text-xs text-muted-foreground">
                        {t.completed_at ? formatTime(t.completed_at, tz) : ''}
                        {t.original_scheduled_date !== g.date &&
                          ` · planned ${formatShort(t.original_scheduled_date)}`}
                      </p>
                    </div>
                    <Button
                      variant="ghost"
                      size="touch"
                      aria-label={`Reopen: ${t.title}`}
                      disabled={busyId === t.id}
                      onClick={() => void reopen(t.id)}
                    >
                      {busyId === t.id ? <Spinner /> : <RotateCcw />}
                      Reopen
                    </Button>
                  </li>
                ))}
              </ul>
            </section>
          )
        })
      )}

      {h.loaded && h.error && (
        <p role="alert" className="text-sm text-destructive">
          {h.error.message}
        </p>
      )}
      {h.loaded && h.items.length < h.total && (
        <Button
          variant="outline"
          size="touch"
          disabled={h.loadingMore}
          onClick={() => void h.loadMore()}
        >
          {h.loadingMore && <Spinner />}
          Load more
        </Button>
      )}
    </div>
  )
}
