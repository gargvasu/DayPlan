import { describe, expect, it } from 'vitest'
import {
  applyComplete,
  applyCreate,
  applyDelete,
  applyOrder,
  dayRows,
  groupHistory,
  makeTask,
  moveId,
  overdueLabel,
  splitTasks,
} from './plan.ts'
import type { DayView, Plan, TaskView } from './types.ts'

function task(id: string, over: Partial<TaskView> = {}): TaskView {
  return {
    ...makeTask({
      id,
      title: id,
      date: '2027-01-01',
      today: '2027-01-01',
      nowIso: '2027-01-01T08:00:00Z',
    }),
    ...over,
  }
}

function day(date: string, today: string, tasks: TaskView[]): DayView {
  return {
    date,
    is_today: date === today,
    tasks,
    progress: {
      completed: tasks.filter((t) => t.completed).length,
      total: tasks.length,
    },
  }
}

function plan(days: DayView[], today = '2027-01-01'): Plan {
  const all = days.flatMap((d) => d.progress)
  return {
    revision: 1,
    timezone: 'UTC',
    today,
    start: days[0]?.date ?? today,
    days,
    progress: {
      completed: all.reduce((n, p) => n + p.completed, 0),
      total: all.reduce((n, p) => n + p.total, 0),
    },
  }
}

describe('plan transforms', () => {
  const base = () =>
    plan([day('2027-01-01', '2027-01-01', [task('a'), task('b'), task('c')])])

  it('splits pending and completed', () => {
    const { pending, completed } = splitTasks([
      task('a'),
      task('b', { completed: true }),
    ])
    expect(pending.map((t) => t.id)).toEqual(['a'])
    expect(completed.map((t) => t.id)).toEqual(['b'])
  })

  it('completes a task: moves it to the bottom and bumps both progress counters', () => {
    const next = applyComplete(base(), 'a', '2027-01-01T09:00:00Z')
    const d = next.days[0]
    expect(d?.tasks.map((t) => t.id)).toEqual(['b', 'c', 'a'])
    expect(d?.tasks[2]?.completed_at).toBe('2027-01-01T09:00:00Z')
    expect(d?.progress).toEqual({ completed: 1, total: 3 })
    expect(next.progress).toEqual({ completed: 1, total: 3 })
  })

  it('creates and deletes with progress bookkeeping', () => {
    const created = applyCreate(base(), task('d'))
    expect(created.days[0]?.tasks.map((t) => t.id)).toEqual([
      'a',
      'b',
      'c',
      'd',
    ])
    expect(created.progress.total).toBe(4)
    const gone = applyDelete(created, 'a')
    expect(gone.days[0]?.tasks.map((t) => t.id)).toEqual(['b', 'c', 'd'])
    expect(gone.progress.total).toBe(3)
  })

  it('ignores creation outside the window', () => {
    const p = base()
    expect(applyCreate(p, task('z', { effective_date: '2030-01-01' }))).toBe(p)
  })

  it('reorders pending tasks only', () => {
    const next = applyOrder(base(), '2027-01-01', ['c', 'a', 'b'])
    expect(next.days[0]?.tasks.map((t) => t.id)).toEqual(['c', 'a', 'b'])
  })

  it('moves ids within bounds', () => {
    expect(moveId(['a', 'b', 'c'], 'b', -1)).toEqual(['b', 'a', 'c'])
    expect(moveId(['a', 'b', 'c'], 'c', 1)).toBeNull()
    expect(moveId(['a', 'b', 'c'], 'a', -1)).toBeNull()
    expect(moveId(['a'], 'x', 1)).toBeNull()
  })
})

describe('rollover helpers', () => {
  it('builds an optimistic task whose effective date never precedes today', () => {
    const t = makeTask({
      id: 'x',
      title: 'Old',
      date: '2026-12-30',
      today: '2027-01-01',
      nowIso: '2027-01-01T00:00:00Z',
    })
    expect(t.effective_date).toBe('2027-01-01')
    expect(t.scheduled_date).toBe('2026-12-30')
  })

  it('labels carried-over tasks', () => {
    expect(overdueLabel(task('a', { overdue_days: 3 }))).toBe(
      'Carried over · 3d overdue',
    )
    expect(overdueLabel(task('a', { overdue_days: 0 }))).toBe('Carried over')
  })

  it('collapses empty future days only for windows longer than 7 days', () => {
    const mk = (n: number) =>
      plan(
        Array.from({ length: n }, (_, i) =>
          day(`2027-01-${String(i + 1).padStart(2, '0')}`, '2027-01-01', []),
        ),
      )
    expect(dayRows(mk(7)).every((r) => r.type === 'day')).toBe(true)
    const rows = dayRows(mk(8))
    expect(rows[0]?.type).toBe('day') // today is never collapsed
    expect(rows.slice(1).every((r) => r.type === 'empty')).toBe(true)
  })
})

describe('groupHistory', () => {
  it('groups newest-first items by completion date in the plan timezone', () => {
    const items = [
      task('a', { completed: true, completed_at: '2027-01-02T01:00:00Z' }),
      task('b', { completed: true, completed_at: '2027-01-01T23:00:00Z' }),
      task('c', { completed: true, completed_at: '2027-01-01T10:00:00Z' }),
    ]
    const utc = groupHistory(items, 'UTC')
    expect(utc.map((g) => [g.date, g.items.map((t) => t.id)])).toEqual([
      ['2027-01-02', ['a']],
      ['2027-01-01', ['b', 'c']],
    ])
    // In New York 01:00Z on Jan 2 is still the evening of Jan 1.
    const ny = groupHistory(items, 'America/New_York')
    expect(ny.map((g) => g.date)).toEqual(['2027-01-01'])
  })
})
