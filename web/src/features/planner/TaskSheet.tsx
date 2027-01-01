import {
  ArrowDown,
  ArrowUp,
  CalendarClock,
  Check,
  RotateCcw,
  Trash2,
} from 'lucide-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input, Label, Textarea } from '@/components/ui/input'
import { Sheet } from '@/components/ui/sheet'
import { Spinner } from '@/components/ui/spinner'
import { addDays, formatDate, isYmd } from '@/lib/dates'
import { findTask, pendingIds } from '@/lib/plan'
import { MAX_NOTES, MAX_TITLE, type Plan, type TaskView } from '@/lib/types'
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
    >
      {found && (
        <TaskForm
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

function TaskForm({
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
  const [title, setTitle] = useState(task.title)
  const [notes, setNotes] = useState(task.notes ?? '')
  const [busy, setBusy] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState(false)

  const dirty =
    title.trim() !== task.title || notes.trim() !== (task.notes ?? '')

  const guard = async (fn: () => Promise<boolean>, closeAfter: boolean) => {
    setBusy(true)
    const ok = await fn()
    setBusy(false)
    if (ok && closeAfter) onClose()
  }

  const save = () =>
    guard(() => {
      const patch: { title?: string; notes?: string } = {}
      if (title.trim() !== task.title) patch.title = title.trim()
      if (notes.trim() !== (task.notes ?? '')) patch.notes = notes.trim()
      return actions.edit(task.id, patch)
    }, true)

  const reschedule = (date: string) => {
    if (!isYmd(date) || date === task.scheduled_date) return Promise.resolve()
    return guard(() => actions.reschedule(task.id, date), true)
  }

  const canMove = !task.completed && count > 1

  return (
    <div className="flex flex-col gap-5 pt-2">
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="t-title">Title</Label>
        <Input
          id="t-title"
          value={title}
          maxLength={MAX_TITLE}
          onChange={(e) => {
            setTitle(e.target.value)
          }}
        />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="t-notes">Notes</Label>
        <Textarea
          id="t-notes"
          value={notes}
          maxLength={MAX_NOTES}
          onChange={(e) => {
            setNotes(e.target.value)
          }}
        />
      </div>
      {dirty && (
        <Button
          variant="tint"
          size="touch"
          disabled={busy || title.trim() === ''}
          onClick={() => {
            void save()
          }}
        >
          {busy && <Spinner className="text-white" />}
          Save changes
        </Button>
      )}

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="t-date">Scheduled for</Label>
        {task.carried_over && (
          <p className="flex items-center gap-1.5 text-sm text-amber-700 dark:text-amber-400">
            <CalendarClock className="size-4" />
            Originally scheduled {formatDate(task.original_scheduled_date)};
            shown on today because it is unfinished.
          </p>
        )}
        <Input
          id="t-date"
          type="date"
          disabled={busy}
          defaultValue={task.scheduled_date}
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

      {!task.completed && (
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

      <div className="flex flex-col gap-2 border-t pt-4">
        <Button
          variant={task.completed ? 'secondary' : 'tint'}
          size="touch"
          disabled={busy}
          onClick={() => {
            void actions.toggle(task)
            onClose()
          }}
        >
          {task.completed ? <RotateCcw /> : <Check />}
          {task.completed ? 'Reopen task' : 'Mark complete'}
        </Button>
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
            variant="destructive"
            size="touch"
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
