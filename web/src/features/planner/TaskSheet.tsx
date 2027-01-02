import {
  ArrowDown,
  ArrowUp,
  CalendarClock,
  CalendarDays,
  Check,
  CheckCircle2,
  Eye,
  Pencil,
  RotateCcw,
  Trash2,
} from 'lucide-react'
import { useState } from 'react'
import { LazyMarkdown } from '@/components/LazyMarkdown'
import { Button } from '@/components/ui/button'
import { Input, Label, Textarea } from '@/components/ui/input'
import { Sheet } from '@/components/ui/sheet'
import { Spinner } from '@/components/ui/spinner'
import { addDays, formatDate, isYmd } from '@/lib/dates'
import { findTask, pendingIds } from '@/lib/plan'
import { MAX_NOTES, MAX_TITLE, type Plan, type TaskView } from '@/lib/types'
import { cn } from '@/lib/utils'
import type { TaskActions } from './useTaskActions.ts'

export function TaskSheet({
  taskId,
  plan,
  today,
  actions,
  onClose,
}: {
  taskId: string | null
  plan: Plan | null
  today: string
  actions: TaskActions
  onClose: () => void
}) {
  const found = taskId && plan ? findTask(plan, taskId) : undefined
  return (
    <Sheet
      open={found !== undefined}
      onOpenChange={(o) => {
        if (!o) onClose()
      }}
      title="Task details"
      className="sheet-tall md:max-w-2xl"
    >
      {found && (
        <TaskDetails
          key={found.task.id}
          task={found.task}
          position={pendingIds(found.day).indexOf(found.task.id)}
          count={pendingIds(found.day).length}
          today={today}
          actions={actions}
          onClose={onClose}
        />
      )}
    </Sheet>
  )
}

function TaskDetails({
  task,
  position,
  count,
  today,
  actions,
  onClose,
}: {
  task: TaskView
  position: number
  count: number
  today: string
  actions: TaskActions
  onClose: () => void
}) {
  const [editing, setEditing] = useState(false)
  const [preview, setPreview] = useState(false)
  const [title, setTitle] = useState(task.title)
  const [notes, setNotes] = useState(task.notes ?? '')
  const [busy, setBusy] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState(false)
  const [confirmDiscard, setConfirmDiscard] = useState(false)

  const dirty =
    title.trim() !== task.title || notes.trim() !== (task.notes ?? '')

  const startEdit = () => {
    setTitle(task.title)
    setNotes(task.notes ?? '')
    setPreview(false)
    setConfirmDiscard(false)
    setEditing(true)
  }

  const cancelEdit = () => {
    if (dirty) {
      setConfirmDiscard(true)
      return
    }
    setEditing(false)
    setPreview(false)
    setConfirmDiscard(false)
  }

  const discardAndExit = () => {
    setTitle(task.title)
    setNotes(task.notes ?? '')
    setEditing(false)
    setPreview(false)
    setConfirmDiscard(false)
  }

  const guard = async (fn: () => Promise<boolean>, after: () => void) => {
    setBusy(true)
    const ok = await fn()
    setBusy(false)
    if (ok) after()
  }

  const save = () =>
    guard(
      () => {
        const patch: { title?: string; notes?: string } = {}
        if (title.trim() !== task.title) patch.title = title.trim()
        if (notes.trim() !== (task.notes ?? '')) patch.notes = notes.trim()
        return actions.edit(task.id, patch)
      },
      () => {
        setEditing(false)
        setPreview(false)
        setConfirmDiscard(false)
      },
    )

  const reschedule = (date: string) => {
    if (!isYmd(date) || date === task.scheduled_date) return Promise.resolve()
    return guard(() => actions.reschedule(task.id, date), onClose)
  }

  const canMove = !task.completed && count > 1
  const hasNotes = Boolean(task.notes && task.notes.trim() !== '')

  if (editing) {
    return (
      <div className="flex min-w-0 flex-col gap-4 pt-2">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="t-title">Title</Label>
          <Textarea
            id="t-title"
            value={title}
            maxLength={MAX_TITLE}
            rows={2}
            className="min-h-[60px] resize-y leading-snug"
            onChange={(e) => {
              setTitle(e.target.value)
            }}
          />
        </div>

        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between gap-2">
            <Label htmlFor="t-notes">Notes (Markdown)</Label>
            <div
              role="group"
              aria-label="Notes mode"
              className="inline-flex rounded-lg border bg-muted p-0.5"
            >
              <button
                type="button"
                aria-pressed={!preview}
                onClick={() => {
                  setPreview(false)
                }}
                className={cn(
                  'inline-flex min-h-[32px] items-center gap-1 rounded-md px-2.5 text-xs font-medium transition-colors',
                  !preview
                    ? 'bg-background text-foreground shadow-xs'
                    : 'text-muted-foreground hover:text-foreground',
                )}
              >
                <Pencil className="size-3.5" /> Write
              </button>
              <button
                type="button"
                aria-pressed={preview}
                onClick={() => {
                  setPreview(true)
                }}
                className={cn(
                  'inline-flex min-h-[32px] items-center gap-1 rounded-md px-2.5 text-xs font-medium transition-colors',
                  preview
                    ? 'bg-background text-foreground shadow-xs'
                    : 'text-muted-foreground hover:text-foreground',
                )}
              >
                <Eye className="size-3.5" /> Preview
              </button>
            </div>
          </div>

          {preview ? (
            <div className="min-h-[180px] rounded-xl border bg-muted/30 p-3">
              {notes.trim() !== '' ? (
                <LazyMarkdown content={notes} />
              ) : (
                <p className="text-sm text-muted-foreground">
                  Nothing to preview yet.
                </p>
              )}
            </div>
          ) : (
            <Textarea
              id="t-notes"
              value={notes}
              maxLength={MAX_NOTES}
              rows={8}
              placeholder="Write notes using Markdown (headings, lists, code, links, tables)..."
              className="min-h-[180px] resize-y font-mono text-[14px] leading-relaxed"
              onChange={(e) => {
                setNotes(e.target.value)
              }}
            />
          )}
        </div>

        {confirmDiscard && (
          <div
            role="alertdialog"
            aria-label="Discard unsaved changes"
            className="flex flex-col gap-2 rounded-xl border border-amber-500/40 bg-amber-500/10 p-3"
          >
            <p className="text-sm">Discard your unsaved changes?</p>
            <div className="flex gap-2">
              <Button
                variant="outline"
                size="touch"
                className="flex-1"
                onClick={() => {
                  setConfirmDiscard(false)
                }}
              >
                Keep editing
              </Button>
              <Button
                variant="destructive"
                size="touch"
                className="flex-1"
                onClick={discardAndExit}
              >
                Discard
              </Button>
            </div>
          </div>
        )}

        <div className="flex gap-2 border-t pt-4">
          <Button
            variant="outline"
            size="touch"
            className="flex-1"
            disabled={busy}
            onClick={cancelEdit}
          >
            Cancel
          </Button>
          <Button
            variant="tint"
            size="touch"
            className="flex-1"
            disabled={busy || title.trim() === '' || !dirty}
            onClick={() => {
              void save()
            }}
          >
            {busy && <Spinner className="text-white" />}
            Save changes
          </Button>
        </div>
      </div>
    )
  }

  return (
    <div className="flex min-w-0 flex-col gap-5 pt-2">
      {/* Reading-oriented header */}
      <div className="flex flex-col gap-2">
        <h2
          className={cn(
            'text-xl leading-snug font-semibold break-words',
            task.completed && 'text-muted-foreground line-through',
          )}
        >
          {task.title}
        </h2>
        <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
          <span className="inline-flex items-center gap-1 rounded-full bg-muted px-2.5 py-1 font-medium text-foreground">
            <CalendarDays className="size-3.5" />
            {formatDate(task.scheduled_date)}
          </span>
          {task.completed && (
            <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2.5 py-1 font-medium text-emerald-700 dark:text-emerald-400">
              <CheckCircle2 className="size-3.5" />
              Completed
            </span>
          )}
          {task.carried_over && !task.completed && (
            <span className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2.5 py-1 font-medium text-amber-700 dark:text-amber-400">
              <CalendarClock className="size-3.5" />
              From {formatDate(task.original_scheduled_date)}
            </span>
          )}
        </div>
      </div>

      {/* Primary actions row */}
      <div className="flex flex-wrap gap-2 sm:flex-nowrap">
        <Button
          variant={task.completed ? 'secondary' : 'tint'}
          size="touch"
          className="flex-1"
          disabled={busy}
          onClick={() => {
            void actions.toggle(task)
            onClose()
          }}
        >
          {task.completed ? <RotateCcw /> : <Check />}
          {task.completed ? 'Reopen task' : 'Mark complete'}
        </Button>
        <Button
          variant="outline"
          size="touch"
          disabled={busy}
          onClick={startEdit}
        >
          <Pencil /> Edit
        </Button>
      </div>

      {/* Rendered Markdown notes */}
      <section aria-label="Notes" className="min-w-0 border-t pt-4">
        {hasNotes ? (
          <LazyMarkdown content={task.notes ?? ''} />
        ) : (
          <button
            type="button"
            onClick={startEdit}
            className="w-full rounded-xl border border-dashed px-4 py-3 text-left text-sm text-muted-foreground transition-colors hover:bg-muted/50 hover:text-foreground"
          >
            Add notes (supports Markdown)...
          </button>
        )}
      </section>

      {/* Secondary schedule & ordering controls */}
      <div className="flex min-w-0 flex-col gap-3 border-t pt-4">
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor="t-date">Scheduled for</Label>
          <Input
            id="t-date"
            type="date"
            disabled={busy}
            defaultValue={task.scheduled_date}
            className="w-full max-w-full min-w-0"
            onChange={(e) => {
              void reschedule(e.target.value)
            }}
          />
          <div className="flex flex-wrap gap-2">
            {[
              ['Today', today],
              ['Tomorrow', addDays(today, 1)],
              ['Next week', addDays(today, 7)],
            ].map(([label, d]) => (
              <Button
                key={label}
                type="button"
                variant="outline"
                size="touch"
                disabled={busy}
                onClick={() => {
                  void reschedule(d ?? today)
                }}
              >
                {label}
              </Button>
            ))}
          </div>
        </div>

        {!task.completed && count > 1 && (
          <div className="flex flex-col gap-1.5">
            <Label>
              Order in day
              {position >= 0 && (
                <span className="ml-1 font-normal">
                  ({position + 1} of {count})
                </span>
              )}
            </Label>
            <div className="flex gap-2">
              <Button
                variant="outline"
                size="touch"
                className="flex-1"
                disabled={!canMove || position <= 0 || busy}
                onClick={() => {
                  void actions.move(task.id, -1)
                }}
              >
                <ArrowUp /> Move up
              </Button>
              <Button
                variant="outline"
                size="touch"
                className="flex-1"
                disabled={!canMove || position >= count - 1 || busy}
                onClick={() => {
                  void actions.move(task.id, 1)
                }}
              >
                <ArrowDown /> Move down
              </Button>
            </div>
          </div>
        )}
      </div>

      {/* Destructive action separated cleanly */}
      <div className="border-t pt-4">
        {confirmDelete ? (
          <div
            role="alertdialog"
            aria-label="Confirm delete"
            className="flex flex-col gap-2 rounded-xl border border-[var(--destructive-border)] p-3"
          >
            <p className="text-sm">Delete this task permanently?</p>
            <div className="flex gap-2">
              <Button
                variant="outline"
                size="touch"
                className="flex-1"
                onClick={() => {
                  setConfirmDelete(false)
                }}
              >
                Cancel
              </Button>
              <Button
                variant="destructive"
                size="touch"
                className="flex-1"
                onClick={() => {
                  void actions.remove(task.id)
                  onClose()
                }}
              >
                <Trash2 /> Delete
              </Button>
            </div>
          </div>
        ) : (
          <Button
            variant="ghost"
            size="touch"
            className="w-full text-destructive hover:bg-destructive/10 hover:text-destructive"
            disabled={busy}
            onClick={() => {
              setConfirmDelete(true)
            }}
          >
            <Trash2 /> Delete task
          </Button>
        )}
      </div>
    </div>
  )
}
