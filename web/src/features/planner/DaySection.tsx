import { PartyPopper, Plus, Sun } from 'lucide-react'
import { EmptyState } from '@/components/EmptyState'
import { ProgressBar } from '@/components/ui/progress'
import { dayHeading, formatCompact } from '@/lib/dates'
import { splitTasks } from '@/lib/plan'
import type { DayView, TaskView } from '@/lib/types'
import { TaskRow } from './TaskRow.tsx'

export function DaySection({
  day,
  today,
  pendingIds,
  onToggle,
  onOpen,
  onAdd,
}: {
  day: DayView
  today: string
  pendingIds: ReadonlySet<string>
  onToggle: (t: TaskView) => void
  onOpen: (t: TaskView) => void
  onAdd: (date: string) => void
}) {
  const heading = dayHeading(day.date, today)
  const { pending, completed } = splitTasks(day.tasks)
  const { completed: done, total } = day.progress
  const titleId = `day-${day.date}`
  return (
    <section aria-labelledby={titleId} className="scroll-mt-4">
      <div className="sticky top-[env(safe-area-inset-top)] z-20 -mx-4 bg-background/90 px-4 pt-3 pb-1 backdrop-blur-md">
        <div className="flex items-baseline justify-between gap-2">
          <h2
            id={titleId}
            className="flex items-baseline gap-2 text-xl font-bold"
          >
            {heading.title}
            <span className="text-sm font-normal text-muted-foreground">
              {heading.subtitle}
            </span>
          </h2>
          {total > 0 && (
            <span
              className="text-sm font-medium text-muted-foreground tabular-nums"
              aria-label={`${String(done)} of ${String(total)} done`}
            >
              {done}/{total}
            </span>
          )}
        </div>
        {total > 0 && (
          <ProgressBar
            completed={done}
            total={total}
            label={`${heading.title} progress`}
            className="mt-1.5"
          />
        )}
      </div>

      <div className="mt-2 overflow-hidden rounded-2xl border bg-card">
        {day.tasks.length === 0 ? (
          <EmptyState icon={<Sun />} title="Nothing planned">
            {day.is_today
              ? 'A clear day. Add something to get started.'
              : 'Free day. Add a task if something comes up.'}
          </EmptyState>
        ) : (
          <ul>
            {pending.map((t) => (
              <TaskRow
                key={t.id}
                task={t}
                pending={pendingIds.has(t.id)}
                onToggle={onToggle}
                onOpen={onOpen}
              />
            ))}
            {pending.length === 0 && (
              <li>
                <EmptyState icon={<PartyPopper />} title="All done">
                  Everything planned for this day is complete.
                </EmptyState>
              </li>
            )}
            {completed.map((t) => (
              <TaskRow
                key={t.id}
                task={t}
                pending={pendingIds.has(t.id)}
                onToggle={onToggle}
                onOpen={onOpen}
              />
            ))}
          </ul>
        )}
        <button
          type="button"
          onClick={() => {
            onAdd(day.date)
          }}
          className="flex h-12 w-full items-center gap-3 px-4 text-left text-base font-medium text-tint outline-none focus-visible:bg-muted/60"
        >
          <Plus className="size-5" /> Add task
        </button>
      </div>
    </section>
  )
}

export function CollapsedDay({
  date,
  onAdd,
}: {
  date: string
  onAdd: (date: string) => void
}) {
  return (
    <div className="flex min-h-11 items-center justify-between gap-2 px-1 text-sm text-muted-foreground">
      <span>
        <span className="font-medium text-foreground/80">
          {formatCompact(date)}
        </span>
        {' · '}No tasks
      </span>
      <button
        type="button"
        aria-label={`Add task on ${formatCompact(date)}`}
        onClick={() => {
          onAdd(date)
        }}
        className="grid size-11 place-items-center rounded-full text-tint outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        <Plus className="size-5" />
      </button>
    </div>
  )
}
