import { Check, ChevronRight } from 'lucide-react'
import { Spinner } from '@/components/ui/spinner'
import { overdueLabel } from '@/lib/plan'
import type { TaskView } from '@/lib/types'
import { cn } from '@/lib/utils'

export function TaskRow({
  task,
  pending,
  onToggle,
  onOpen,
}: {
  task: TaskView
  pending: boolean
  onToggle: (t: TaskView) => void
  onOpen: (t: TaskView) => void
}) {
  const done = task.completed
  return (
    <li className="flex items-start">
      <button
        type="button"
        role="checkbox"
        aria-checked={done}
        aria-label={`${done ? 'Reopen' : 'Complete'}: ${task.title}`}
        disabled={pending}
        onClick={() => {
          onToggle(task)
        }}
        className="grid size-12 shrink-0 place-items-center rounded-full outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        {pending ? (
          <Spinner className="size-5" label="Saving" />
        ) : (
          <span
            className={cn(
              'grid size-6 place-items-center rounded-full border-2 transition-colors',
              done
                ? 'border-tint bg-tint text-white'
                : 'border-muted-foreground/50',
            )}
          >
            {done && <Check className="size-3.5" strokeWidth={3.5} />}
          </span>
        )}
      </button>
      <button
        type="button"
        onClick={() => {
          onOpen(task)
        }}
        disabled={pending}
        className={cn(
          'flex min-h-12 min-w-0 flex-1 items-center gap-2 border-b border-border/60 py-2 pr-3 text-left outline-none focus-visible:bg-muted/60',
          done && 'opacity-55',
        )}
      >
        <span className="min-w-0 flex-1">
          <span
            className={cn(
              'block text-base leading-snug break-words',
              done && 'line-through',
            )}
          >
            {task.title}
          </span>
          {task.notes && (
            <span className="mt-0.5 block truncate text-sm text-muted-foreground">
              {task.notes}
            </span>
          )}
          {task.carried_over && !done && (
            <span className="mt-1 inline-block rounded-full bg-[var(--amber-surface)] px-2 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-400">
              {overdueLabel(task)}
            </span>
          )}
        </span>
        <ChevronRight className="size-4 shrink-0 text-muted-foreground/60" />
      </button>
    </li>
  )
}
