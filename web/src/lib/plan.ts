/** Pure helpers over plan / history data: grouping, optimistic transforms, reordering. */
import { dateOfInstant } from './dates.ts'
import type { DayView, Plan, TaskView } from './types.ts'

export function splitTasks(tasks: TaskView[]): {
  pending: TaskView[]
  completed: TaskView[]
} {
  const pending: TaskView[] = []
  const completed: TaskView[] = []
  for (const t of tasks) (t.completed ? completed : pending).push(t)
  return { pending, completed }
}

export function pendingIds(day: DayView): string[] {
  return day.tasks.filter((t) => !t.completed).map((t) => t.id)
}

export function findTask(
  plan: Plan,
  id: string,
): { task: TaskView; day: DayView } | undefined {
  for (const day of plan.days) {
    const task = day.tasks.find((t) => t.id === id)
    if (task) return { task, day }
  }
  return undefined
}

/** Returns the id order after moving `id` one step, or null when it cannot move. */
export function moveId(
  ids: string[],
  id: string,
  dir: -1 | 1,
): string[] | null {
  const i = ids.indexOf(id)
  const j = i + dir
  if (i < 0 || j < 0 || j >= ids.length) return null
  const next = [...ids]
  const a = next[i]
  const b = next[j]
  if (a === undefined || b === undefined) return null
  next[i] = b
  next[j] = a
  return next
}

function mapTask(
  plan: Plan,
  id: string,
  fn: (t: TaskView, day: DayView) => DayView,
): Plan {
  const found = findTask(plan, id)
  if (!found) return plan
  return {
    ...plan,
    days: plan.days.map((d) => (d === found.day ? fn(found.task, d) : d)),
  }
}

function withProgress(plan: Plan, dc: number, dt: number): Plan {
  return {
    ...plan,
    progress: {
      completed: plan.progress.completed + dc,
      total: plan.progress.total + dt,
    },
  }
}

function layout(tasks: TaskView[]): TaskView[] {
  const { pending, completed } = splitTasks(tasks)
  return [...pending, ...completed]
}

export function applyComplete(plan: Plan, id: string, nowIso: string): Plan {
  const found = findTask(plan, id)
  if (!found || found.task.completed) return plan
  const next = mapTask(plan, id, (t, d) => ({
    ...d,
    progress: { ...d.progress, completed: d.progress.completed + 1 },
    tasks: layout(
      d.tasks.map((x) =>
        x.id === t.id ? { ...x, completed: true, completed_at: nowIso } : x,
      ),
    ),
  }))
  return withProgress(next, 1, 0)
}

export function applyReopen(plan: Plan, id: string): Plan {
  const found = findTask(plan, id)
  if (!found?.task.completed) return plan
  const next = mapTask(plan, id, (t, d) => ({
    ...d,
    progress: { ...d.progress, completed: d.progress.completed - 1 },
    tasks: layout(
      d.tasks.map((x) =>
        x.id === t.id ? { ...x, completed: false, completed_at: null } : x,
      ),
    ),
  }))
  return withProgress(next, -1, 0)
}

export function applyDelete(plan: Plan, id: string): Plan {
  const found = findTask(plan, id)
  if (!found) return plan
  const wasDone = found.task.completed
  const next = mapTask(plan, id, (t, d) => ({
    ...d,
    progress: {
      completed: d.progress.completed - (wasDone ? 1 : 0),
      total: d.progress.total - 1,
    },
    tasks: d.tasks.filter((x) => x.id !== t.id),
  }))
  return withProgress(next, wasDone ? -1 : 0, -1)
}

/** Appends a new pending task to its day when that day is inside the window. */
export function applyCreate(plan: Plan, task: TaskView): Plan {
  const day = plan.days.find((d) => d.date === task.effective_date)
  if (!day) return plan
  const next: Plan = {
    ...plan,
    days: plan.days.map((d) =>
      d === day
        ? {
            ...d,
            progress: { ...d.progress, total: d.progress.total + 1 },
            tasks: layout([...d.tasks, task]),
          }
        : d,
    ),
  }
  return withProgress(next, 0, 1)
}

/** Re-sorts the pending tasks of `date` into `ids` order (unknown ids keep their place at the end). */
export function applyOrder(plan: Plan, date: string, ids: string[]): Plan {
  return {
    ...plan,
    days: plan.days.map((d) => {
      if (d.date !== date) return d
      const { pending, completed } = splitTasks(d.tasks)
      const rank = (t: TaskView) => {
        const i = ids.indexOf(t.id)
        return i < 0 ? ids.length : i
      }
      const sorted = [...pending].sort((a, b) => rank(a) - rank(b))
      return { ...d, tasks: [...sorted, ...completed] }
    }),
  }
}

export function makeTask(args: {
  id: string
  title: string
  notes?: string
  date: string
  today: string
  nowIso: string
}): TaskView {
  return {
    id: args.id,
    title: args.title,
    notes: args.notes && args.notes !== '' ? args.notes : null,
    original_scheduled_date: args.date,
    scheduled_date: args.date,
    effective_date: args.date < args.today ? args.today : args.date,
    carried_over: false,
    overdue_days: 0,
    completed: false,
    completed_at: null,
    created_at: args.nowIso,
    updated_at: args.nowIso,
  }
}

export interface HistoryGroup {
  date: string
  items: TaskView[]
}

/** Groups already newest-first history items by their completion date in `tz`. */
export function groupHistory(items: TaskView[], tz: string): HistoryGroup[] {
  const groups: HistoryGroup[] = []
  for (const item of items) {
    const date = dateOfInstant(item.completed_at ?? item.updated_at, tz)
    const last = groups[groups.length - 1]
    if (last?.date === date) last.items.push(item)
    else groups.push({ date, items: [item] })
  }
  return groups
}

export type DayRow =
  { type: 'day'; day: DayView } | { type: 'empty'; day: DayView }

/** Collapses empty future days into one-line rows, but only for windows longer than 7 days. */
export function dayRows(plan: Plan): DayRow[] {
  const collapse = plan.days.length > 7
  return plan.days.map((day) =>
    collapse && day.tasks.length === 0 && day.date > plan.today
      ? { type: 'empty', day }
      : { type: 'day', day },
  )
}

export function overdueLabel(t: TaskView): string {
  return t.overdue_days > 0
    ? `Carried over · ${String(t.overdue_days)}d overdue`
    : 'Carried over'
}
