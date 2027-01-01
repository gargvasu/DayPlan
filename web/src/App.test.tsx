import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import App from './App.tsx'
import type { DayView, Plan, TaskView } from './lib/types.ts'

function task(
  id: string,
  title: string,
  over: Partial<TaskView> = {},
): TaskView {
  return {
    id,
    title,
    notes: null,
    original_scheduled_date: '2027-01-01',
    scheduled_date: '2027-01-01',
    effective_date: '2027-01-01',
    carried_over: false,
    overdue_days: 0,
    completed: false,
    completed_at: null,
    created_at: '2027-01-01T08:00:00Z',
    updated_at: '2027-01-01T08:00:00Z',
    ...over,
  }
}

function plan(completeT1 = false): Plan {
  const today: DayView = {
    date: '2027-01-01',
    is_today: true,
    progress: { completed: 1, total: 3 },
    tasks: [
      task(
        't1',
        'Buy milk',
        completeT1
          ? { completed: true, completed_at: '2027-01-01T09:00:00Z' }
          : {},
      ),
      task('t2', 'Call plumber', {
        carried_over: true,
        overdue_days: 3,
        original_scheduled_date: '2026-12-29',
        scheduled_date: '2026-12-29',
      }),
      task('t3', 'Pay rent', {
        completed: true,
        completed_at: '2027-01-01T07:00:00Z',
      }),
    ],
  }
  const tomorrow: DayView = {
    date: '2027-01-02',
    is_today: false,
    progress: { completed: 0, total: 0 },
    tasks: [],
  }
  return {
    revision: 4,
    timezone: 'UTC',
    today: '2027-01-01',
    start: '2027-01-01',
    days: [today, tomorrow],
    progress: { completed: 1, total: 3 },
  }
}

type Route = (url: string, init: RequestInit | undefined) => unknown

function mockFetch(authState: string, extra: Route = () => undefined) {
  const calls: { url: string; method: string }[] = []
  const impl = vi.fn((input: string, init?: RequestInit) => {
    const method = init?.method ?? 'GET'
    calls.push({ url: input, method })
    const custom = extra(input, init)
    if (custom instanceof Response) return Promise.resolve(custom)
    let body = custom
    if (custom === undefined) {
      if (input === '/api/v1/auth/status') body = { state: authState }
      else if (input === '/api/v1/settings')
        body = { schema_version: 1, timezone: 'UTC', default_horizon_days: 7 }
      else if (input.startsWith('/api/v1/plan')) body = plan()
      else body = { revision: 5 }
    }
    return Promise.resolve(new Response(JSON.stringify(body), { status: 200 }))
  })
  vi.stubGlobal('fetch', impl)
  return calls
}

beforeEach(() => {
  localStorage.clear()
  vi.useRealTimers()
})
afterEach(() => {
  vi.unstubAllGlobals()
})

describe('App', () => {
  it('shows the setup screen when no passkey exists yet', async () => {
    mockFetch('setup_required')
    render(<App />)
    expect(
      await screen.findByRole('heading', { name: 'Set up DayPlan' }),
    ).toBeInTheDocument()
    expect(screen.getByLabelText('Setup code')).toBeInTheDocument()
  })

  it('shows the sign-in button when login is required', async () => {
    mockFetch('login_required')
    render(<App />)
    expect(
      await screen.findByRole('button', { name: /sign in with passkey/i }),
    ).toBeInTheDocument()
  })

  it('renders day sections, progress and carried-over badges for the planner', async () => {
    const calls = mockFetch('authenticated')
    render(<App />)
    expect(
      await screen.findByRole('heading', { name: /Today/ }),
    ).toBeInTheDocument()
    expect(screen.getByText('Buy milk')).toBeInTheDocument()
    expect(screen.getByText('Carried over · 3d overdue')).toBeInTheDocument()
    expect(
      screen.getByRole('heading', { name: /Tomorrow/ }),
    ).toBeInTheDocument()
    expect(screen.getByText('1 of 3 done')).toBeInTheDocument()
    // First run: horizon comes from settings.default_horizon_days (7).
    await waitFor(() => {
      expect(calls.some((c) => c.url === '/api/v1/plan?days=7')).toBe(true)
    })
  })

  it('completing a task calls the endpoint and updates the row', async () => {
    const user = userEvent.setup()
    let done = false
    const calls = mockFetch('authenticated', (url, init) => {
      if (init?.method === 'POST' && url === '/api/v1/tasks/t1/complete') {
        done = true
        return { revision: 5 }
      }
      return url.startsWith('/api/v1/plan') ? plan(done) : undefined
    })
    render(<App />)
    const toggle = await screen.findByRole('checkbox', {
      name: 'Complete: Buy milk',
    })
    await user.click(toggle)
    expect(
      await screen.findByRole('checkbox', { name: 'Reopen: Buy milk' }),
    ).toBeInTheDocument()
    expect(
      calls.some(
        (c) => c.method === 'POST' && c.url === '/api/v1/tasks/t1/complete',
      ),
    ).toBe(true)
  })

  it('shows the server message and a retry button when the plan fails', async () => {
    mockFetch('authenticated', (url) =>
      url.startsWith('/api/v1/plan')
        ? new Response(
            JSON.stringify({
              error: {
                code: 'storage_unavailable',
                message: 'Storage is down',
              },
            }),
            { status: 503 },
          )
        : undefined,
    )
    render(<App />)
    expect(await screen.findByText('Storage is down')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /retry/i })).toBeInTheDocument()
  })
})
