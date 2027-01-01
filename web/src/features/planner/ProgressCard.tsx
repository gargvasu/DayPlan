import { ProgressRing } from '@/components/ui/progress'
import type { Progress } from '@/lib/types'

export function ProgressCard({ progress }: { progress: Progress }) {
  const { completed, total } = progress
  const remaining = total - completed
  return (
    <section
      aria-label="Overall progress"
      className="flex items-center gap-4 rounded-2xl border bg-card p-4"
    >
      <ProgressRing completed={completed} total={total} />
      <div className="min-w-0">
        <p className="text-lg font-semibold tabular-nums">
          {completed} of {total} done
        </p>
        <p className="text-sm text-muted-foreground">
          {total === 0
            ? 'Nothing planned yet'
            : remaining === 0
              ? 'All caught up'
              : `${String(remaining)} to go`}
        </p>
      </div>
    </section>
  )
}

export function ProgressCardSkeleton() {
  return (
    <div
      className="h-24 animate-pulse rounded-2xl bg-muted"
      aria-hidden="true"
    />
  )
}
