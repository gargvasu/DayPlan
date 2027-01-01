import type {
  AppleStatus,
  AuthStatusInfo,
  HistoryPage,
  Plan,
  Revision,
  Settings,
  SettingsInput,
  StorageHealth,
} from './types.ts'

export class ApiError extends Error {
  readonly status: number
  readonly code: string

  constructor(status: number, code: string, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.code = code
  }

  /** The server could not confirm whether the write reached storage. */
  get outcomeUnknown(): boolean {
    return this.code === 'outcome_unknown'
  }
}

type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE'

let unauthorizedHandler: (() => void) | null = null

/** Registers the callback fired when a non-auth call returns 401 (session expired). */
export function setUnauthorizedHandler(handler: (() => void) | null): void {
  unauthorizedHandler = handler
}

interface ErrorBody {
  error?: { code?: unknown; message?: unknown }
}

function fallbackMessage(status: number): string {
  if (status === 401) return 'Your session has expired. Please sign in again.'
  if (status === 429) return 'Too many requests. Please wait a moment.'
  if (status >= 500) return 'The server had a problem. Please try again.'
  return 'The request failed.'
}

async function toApiError(res: Response): Promise<ApiError> {
  let code = 'unknown'
  let message = fallbackMessage(res.status)
  try {
    const body = (await res.json()) as ErrorBody | null
    const err = body?.error
    if (typeof err?.code === 'string') code = err.code
    if (typeof err?.message === 'string' && err.message !== '') {
      message = err.message
    }
  } catch {
    // Non-JSON error body (proxy page, empty 502): keep the fallback message.
  }
  return new ApiError(res.status, code, message)
}

export async function request<T>(
  method: Method,
  path: string,
  body?: unknown,
  signal?: AbortSignal,
): Promise<T> {
  const headers: Record<string, string> = { Accept: 'application/json' }
  if (body !== undefined) headers['Content-Type'] = 'application/json'
  let res: Response
  try {
    res = await fetch(`/api/v1${path}`, {
      method,
      headers,
      credentials: 'same-origin',
      cache: 'no-store',
      body: body === undefined ? undefined : JSON.stringify(body),
      signal,
    })
  } catch (e) {
    if (e instanceof DOMException && e.name === 'AbortError') throw e
    throw new ApiError(
      0,
      'network',
      "Can't reach the server. Check your connection and try again.",
    )
  }
  if (res.ok) {
    const text = await res.text()
    return (text === '' ? undefined : JSON.parse(text)) as T
  }
  const error = await toApiError(res)
  if (error.status === 401 && !path.startsWith('/auth/')) {
    unauthorizedHandler?.()
  }
  throw error
}

export function isAbort(e: unknown): boolean {
  return e instanceof DOMException && e.name === 'AbortError'
}

const enc = encodeURIComponent

export const api = {
  plan: (q: { start?: string; days: number }, signal?: AbortSignal) => {
    const p = new URLSearchParams({ days: String(q.days) })
    if (q.start) p.set('start', q.start)
    return request<Plan>('GET', `/plan?${p.toString()}`, undefined, signal)
  },
  history: (limit: number, offset: number, signal?: AbortSignal) =>
    request<HistoryPage>(
      'GET',
      `/history?limit=${String(limit)}&offset=${String(offset)}`,
      undefined,
      signal,
    ),
  settings: (signal?: AbortSignal) =>
    request<Settings>('GET', '/settings', undefined, signal),
  saveSettings: (s: SettingsInput) => request<Settings>('PUT', '/settings', s),
  storageHealth: (signal?: AbortSignal) =>
    request<StorageHealth>('GET', '/storage/health', undefined, signal),
  createTask: (t: {
    id: string
    title: string
    notes?: string
    date: string
  }) => request<Revision>('POST', '/tasks', t),
  editTask: (id: string, patch: { title?: string; notes?: string }) =>
    request<Revision>('PATCH', `/tasks/${enc(id)}`, patch),
  deleteTask: (id: string) => request<Revision>('DELETE', `/tasks/${enc(id)}`),
  completeTask: (id: string) =>
    request<Revision>('POST', `/tasks/${enc(id)}/complete`),
  reopenTask: (id: string) =>
    request<Revision>('POST', `/tasks/${enc(id)}/reopen`),
  rescheduleTask: (id: string, date: string) =>
    request<Revision>('POST', `/tasks/${enc(id)}/reschedule`, { date }),
  reorder: (ids: string[]) => request<Revision>('POST', '/reorder', { ids }),

  authStatus: (signal?: AbortSignal) =>
    request<AuthStatusInfo>('GET', '/auth/status', undefined, signal),
  appleStatus: (signal?: AbortSignal) =>
    request<AppleStatus>('GET', '/auth/apple/status', undefined, signal),
  appleUnlink: () => request<undefined>('POST', '/auth/apple/unlink', {}),
  logout: () => request<undefined>('POST', '/auth/logout'),
}
