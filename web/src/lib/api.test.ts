import { afterEach, describe, expect, it, vi } from 'vitest'
import { ApiError, api, request, setUnauthorizedHandler } from './api.ts'

function respond(status: number, body?: unknown, raw?: string): Response {
  return new Response(
    raw ?? (body === undefined ? null : JSON.stringify(body)),
    {
      status,
    },
  )
}

afterEach(() => {
  vi.unstubAllGlobals()
  setUnauthorizedHandler(null)
})

describe('request', () => {
  it('maps the server error envelope onto ApiError', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(() =>
        Promise.resolve(
          respond(409, {
            error: { code: 'conflict', message: 'Task changed' },
          }),
        ),
      ),
    )
    const err = await request('POST', '/tasks').catch((e: unknown) => e)
    expect(err).toBeInstanceOf(ApiError)
    expect(err).toMatchObject({
      status: 409,
      code: 'conflict',
      message: 'Task changed',
    })
  })

  it('flags outcome_unknown distinctly', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(() =>
        Promise.resolve(
          respond(503, { error: { code: 'outcome_unknown', message: 'x' } }),
        ),
      ),
    )
    const err = (await request('POST', '/reorder').catch(
      (e: unknown) => e,
    )) as ApiError
    expect(err.outcomeUnknown).toBe(true)
    expect(err.status).toBe(503)
  })

  it('falls back to a generic message for non-JSON error bodies', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(() =>
        Promise.resolve(respond(502, undefined, '<html>bad gateway</html>')),
      ),
    )
    const err = (await request('GET', '/plan').catch(
      (e: unknown) => e,
    )) as ApiError
    expect(err.code).toBe('unknown')
    expect(err.status).toBe(502)
    expect(err.message).not.toContain('<html>')
  })

  it('maps network failures to status 0', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(() => Promise.reject(new TypeError('offline'))),
    )
    const err = (await request('GET', '/plan').catch(
      (e: unknown) => e,
    )) as ApiError
    expect(err).toMatchObject({ status: 0, code: 'network' })
  })

  it('calls the unauthorized handler on 401 outside /auth', async () => {
    const handler = vi.fn()
    setUnauthorizedHandler(handler)
    vi.stubGlobal(
      'fetch',
      vi.fn(() =>
        Promise.resolve(
          respond(401, { error: { code: 'unauthorized', message: 'no' } }),
        ),
      ),
    )
    await request('GET', '/plan').catch(() => undefined)
    expect(handler).toHaveBeenCalledTimes(1)
    await request('POST', '/auth/login/finish', {}).catch(() => undefined)
    expect(handler).toHaveBeenCalledTimes(1)
  })

  it('handles 204 and sends JSON bodies with credentials', async () => {
    const fetchMock = vi.fn(() => Promise.resolve(respond(204)))
    vi.stubGlobal('fetch', fetchMock)
    await expect(api.logout()).resolves.toBeUndefined()
    await api.reorder(['a', 'b'])
    const calls = fetchMock.mock.calls as unknown as [string, RequestInit][]
    expect(calls[1]?.[0]).toBe('/api/v1/reorder')
    expect(calls[1]?.[1]).toMatchObject({
      method: 'POST',
      credentials: 'same-origin',
      body: '{"ids":["a","b"]}',
    })
  })

  it('builds plan queries', async () => {
    const fetchMock = vi.fn(() => Promise.resolve(respond(200, { days: [] })))
    vi.stubGlobal('fetch', fetchMock)
    await api.plan({ start: '2027-01-02', days: 1 })
    const calls = fetchMock.mock.calls as unknown as [string][]
    expect(calls[0]?.[0]).toBe('/api/v1/plan?days=1&start=2027-01-02')
  })
})
