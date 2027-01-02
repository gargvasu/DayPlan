import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { Plan, TaskView } from '@/lib/types'
import { TaskSheet } from './TaskSheet'
import type { TaskActions } from './useTaskActions.ts'

const today = '2027-01-02'

function makeTask(overrides: Partial<TaskView> = {}): TaskView {
  return {
    id: 't-1',
    title: 'Learn Raft consensus',
    notes: '## Overview\n\n- Leader election\n- Log replication',
    scheduled_date: today,
    original_scheduled_date: today,
    effective_date: today,
    overdue_days: 0,
    completed: false,
    completed_at: null,
    carried_over: false,
    created_at: '2027-01-02T00:00:00Z',
    updated_at: '2027-01-02T00:00:00Z',
    ...overrides,
  }
}

function makePlan(tasks: TaskView[]): Plan {
  const completed = tasks.filter((t) => t.completed).length
  return {
    revision: 1,
    timezone: 'UTC',
    today,
    start: today,
    progress: { completed, total: tasks.length },
    days: [
      {
        date: today,
        is_today: true,
        progress: { completed, total: tasks.length },
        tasks,
      },
    ],
  }
}

function makeActions(overrides: Partial<TaskActions> = {}): TaskActions {
  return {
    pendingIds: new Set<string>(),
    create: vi.fn().mockResolvedValue(true),
    toggle: vi.fn().mockResolvedValue(true),
    edit: vi.fn().mockResolvedValue(true),
    reschedule: vi.fn().mockResolvedValue(true),
    move: vi.fn().mockResolvedValue(true),
    remove: vi.fn().mockResolvedValue(true),
    ...overrides,
  }
}

describe('TaskSheet', () => {
  it('opens in view mode with rendered Markdown and no editor inputs', async () => {
    const task = makeTask()
    render(
      <TaskSheet
        taskId={task.id}
        plan={makePlan([task])}
        today={today}
        actions={makeActions()}
        onClose={vi.fn()}
      />,
    )

    expect(
      screen.getByRole('heading', { level: 2, name: task.title }),
    ).toBeInTheDocument()
    expect(screen.queryByRole('textbox')).toBeNull()
    expect(screen.queryByRole('button', { name: 'Save changes' })).toBeNull()
    expect(
      await screen.findByRole('heading', { level: 2, name: 'Overview' }),
    ).toBeInTheDocument()
  })

  it('supports editing, previewing, and saving changes', async () => {
    const user = userEvent.setup()
    const task = makeTask()
    const actions = makeActions()

    render(
      <TaskSheet
        taskId={task.id}
        plan={makePlan([task])}
        today={today}
        actions={actions}
        onClose={vi.fn()}
      />,
    )

    await user.click(screen.getByRole('button', { name: /Edit/i }))
    const titleBox = screen.getByLabelText('Title')
    const notesBox = screen.getByLabelText('Notes (Markdown)')

    await user.clear(titleBox)
    await user.type(titleBox, '  Learn Paxos  ')
    await user.clear(notesBox)
    await user.type(notesBox, '# Paxos\n\n**Quorum**')

    await user.click(screen.getByRole('button', { name: /Preview/i }))
    expect(
      await screen.findByRole('heading', { level: 1, name: 'Paxos' }),
    ).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Save changes' }))
    await waitFor(() => {
      expect(actions.edit).toHaveBeenCalledWith('t-1', {
        title: 'Learn Paxos',
        notes: '# Paxos\n\n**Quorum**',
      })
    })
  })

  it('preserves unsaved content when save fails', async () => {
    const user = userEvent.setup()
    const task = makeTask()
    const actions = makeActions({
      edit: vi.fn().mockResolvedValue(false),
    })

    render(
      <TaskSheet
        taskId={task.id}
        plan={makePlan([task])}
        today={today}
        actions={actions}
        onClose={vi.fn()}
      />,
    )

    await user.click(screen.getByRole('button', { name: /Edit/i }))
    const notesBox = screen.getByLabelText('Notes (Markdown)')
    await user.clear(notesBox)
    await user.type(notesBox, 'Unsaved draft text')

    await user.click(screen.getByRole('button', { name: 'Save changes' }))
    await waitFor(() => {
      expect(actions.edit).toHaveBeenCalledTimes(1)
    })

    // Still in edit mode with user's draft intact
    expect(screen.getByLabelText('Notes (Markdown)')).toHaveValue(
      'Unsaved draft text',
    )
  })

  it('confirms before discarding unsaved edits on Cancel', async () => {
    const user = userEvent.setup()
    const task = makeTask()

    render(
      <TaskSheet
        taskId={task.id}
        plan={makePlan([task])}
        today={today}
        actions={makeActions()}
        onClose={vi.fn()}
      />,
    )

    await user.click(screen.getByRole('button', { name: /Edit/i }))
    await user.type(screen.getByLabelText('Notes (Markdown)'), ' extra')
    await user.click(screen.getByRole('button', { name: 'Cancel' }))

    expect(
      screen.getByRole('alertdialog', { name: 'Discard unsaved changes' }),
    ).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Keep editing' }))
    expect(screen.getByLabelText('Notes (Markdown)')).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Cancel' }))
    await user.click(screen.getByRole('button', { name: 'Discard' }))
    expect(screen.queryByRole('textbox')).toBeNull()
  })

  it('supports complete, reschedule, reorder, and delete confirmation', async () => {
    const user = userEvent.setup()
    const t1 = makeTask({ id: 't-1' })
    const t2 = makeTask({ id: 't-2', title: 'Second task' })
    const actions = makeActions()
    const onClose = vi.fn()

    render(
      <TaskSheet
        taskId={t1.id}
        plan={makePlan([t1, t2])}
        today={today}
        actions={actions}
        onClose={onClose}
      />,
    )

    await user.click(screen.getByRole('button', { name: 'Move down' }))
    expect(actions.move).toHaveBeenCalledWith('t-1', 1)

    await user.click(screen.getByRole('button', { name: 'Tomorrow' }))
    expect(actions.reschedule).toHaveBeenCalledWith('t-1', '2027-01-03')

    await user.click(screen.getByRole('button', { name: 'Delete task' }))
    expect(
      screen.getByRole('alertdialog', { name: 'Confirm delete' }),
    ).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: /^Delete$/ }))
    expect(actions.remove).toHaveBeenCalledWith('t-1')
    expect(onClose).toHaveBeenCalled()
  })
})
