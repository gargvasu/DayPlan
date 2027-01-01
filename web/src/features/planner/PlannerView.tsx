import { useEffect, useRef, useState } from 'react'
import { ErrorState } from '@/components/ErrorState'
import { Skeleton } from '@/components/ui/skeleton'
import { usePlan } from '@/hooks/usePlan'
import { useRefreshOnFocus } from '@/hooks/useRefreshOnFocus'
import { dayHeading, formatDate } from '@/lib/dates'
import { horizonQuery, type Horizon } from '@/lib/horizon'
import { dayRows } from '@/lib/plan'
import type { TaskView } from '@/lib/types'
import { useNotice } from '../notice/notice-context.ts'
import { ComposerSheet, type ComposerSeed } from './ComposerSheet.tsx'
import { CollapsedDay, DaySection } from './DaySection.tsx'
import { HorizonSelector } from './HorizonSelector.tsx'
import { ProgressCard, ProgressCardSkeleton } from './ProgressCard.tsx'
import { QuickAdd } from './QuickAdd.tsx'
import { TaskSheet } from './TaskSheet.tsx'
import { useTaskActions } from './useTaskActions.ts'

export function PlannerView({
  today,
  horizon,
  onHorizon,
}: {
  today: string
  horizon: Horizon
  onHorizon: (h: Horizon) => void
}) {
  const q = horizonQuery(horizon, today)
  const { plan, error, loading, reload, setPlan } = usePlan(q.start, q.days)
  const actions = useTaskActions({ plan, today, setPlan, reload })
  const notice = useNotice()
  const [composer, setComposer] = useState<ComposerSeed | null>(null)
  const [openId, setOpenId] = useState<string | null>(null)

  useRefreshOnFocus(() => void reload())

  // Rollover: when the local date changes, refetch so carried-over tasks appear.
  const lastToday = useRef(today)
  useEffect(() => {
    if (lastToday.current !== today) {
      lastToday.current = today
      void reload()
    }
  }, [today, reload])

  const target = q.start ?? today
  const heading = dayHeading(target, today)
  const targetLabel =
    heading.title === 'Today' || heading.title === 'Tomorrow'
      ? heading.title
      : formatDate(target)

  const onAddQuick = async (title: string) => {
    const ok = await actions.create({ title, date: target })
    if (ok && plan && !plan.days.some((d) => d.date === target)) {
      notice.info(`Added to ${targetLabel}`)
    }
    return ok
  }

  const onToggle = (t: TaskView) => {
    void actions.toggle(t)
  }

  return (
    <div className="flex min-h-[calc(100dvh-3.5rem)] flex-col gap-4 lg:min-h-dvh">
      <header className="pt-[max(1.25rem,env(safe-area-inset-top))]">
        <p className="text-sm font-medium text-muted-foreground">
          {formatDate(today)}
        </p>
        <h1 className="text-[2rem] leading-tight font-bold tracking-tight">
          Planner
        </h1>
      </header>

      {plan ? (
        <ProgressCard progress={plan.progress} />
      ) : (
        <ProgressCardSkeleton />
      )}
      <HorizonSelector horizon={horizon} onChange={onHorizon} />

      <div className="flex flex-1 flex-col gap-5 pb-4">
        {error && !plan ? (
          <ErrorState
            error={error}
            title="Couldn't load your plan"
            onRetry={() => void reload()}
          />
        ) : loading || !plan ? (
          <PlanSkeleton />
        ) : (
          <>
            {error && (
              <p role="alert" className="text-sm text-destructive">
                Couldn&apos;t refresh: {error.message}{' '}
                <button
                  type="button"
                  className="min-h-11 font-medium underline"
                  onClick={() => void reload()}
                >
                  Retry
                </button>
              </p>
            )}
            {dayRows(plan).map((row) =>
              row.type === 'day' ? (
                <DaySection
                  key={row.day.date}
                  day={row.day}
                  today={plan.today}
                  pendingIds={actions.pendingIds}
                  onToggle={onToggle}
                  onOpen={(t) => {
                    setOpenId(t.id)
                  }}
                  onAdd={(date) => {
                    setComposer({ date, title: '' })
                  }}
                />
              ) : (
                <CollapsedDay
                  key={row.day.date}
                  date={row.day.date}
                  onAdd={(date) => {
                    setComposer({ date, title: '' })
                  }}
                />
              ),
            )}
          </>
        )}
      </div>

      <QuickAdd
        targetLabel={targetLabel}
        disabled={!plan}
        onAdd={onAddQuick}
        onExpand={(title) => {
          setComposer({ date: target, title })
        }}
      />

      <ComposerSheet
        seed={composer}
        today={today}
        onClose={() => {
          setComposer(null)
        }}
        onCreate={actions.create}
      />
      <TaskSheet
        taskId={openId}
        plan={plan}
        today={today}
        actions={actions}
        onClose={() => {
          setOpenId(null)
        }}
      />
    </div>
  )
}

function PlanSkeleton() {
  return (
    <div
      className="flex flex-col gap-5"
      aria-busy="true"
      aria-label="Loading plan"
    >
      {[3, 2].map((n, i) => (
        <div key={i} className="flex flex-col gap-2">
          <Skeleton className="h-7 w-40" />
          <div className="overflow-hidden rounded-2xl border bg-card">
            {Array.from({ length: n }, (_, j) => (
              <div key={j} className="flex items-center gap-3 px-3 py-3">
                <Skeleton className="size-6 rounded-full" />
                <Skeleton className="h-5 flex-1" />
              </div>
            ))}
          </div>
        </div>
      ))}
    </div>
  )
}
