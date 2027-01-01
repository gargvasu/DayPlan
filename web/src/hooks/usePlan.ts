import { useCallback, useEffect, useRef, useState } from 'react'
import { ApiError, api, isAbort } from '@/lib/api'
import type { Plan } from '@/lib/types'

interface State {
  key: string
  plan: Plan | null
  error: ApiError | null
}

function asApiError(e: unknown): ApiError {
  return e instanceof ApiError
    ? e
    : new ApiError(0, 'unknown', 'Something went wrong loading your plan.')
}

/**
 * Loads the plan for one window. `reload` refetches silently (the old plan stays visible);
 * `setPlan` lets callers apply optimistic edits, which also discard any in-flight fetch so a
 * stale response cannot overwrite them.
 */
export function usePlan(start: string | undefined, days: number) {
  const key = `${start ?? ''}|${String(days)}`
  const [state, setState] = useState<State>({
    key: '',
    plan: null,
    error: null,
  })
  const seq = useRef(0)

  const reload = useCallback(async () => {
    seq.current += 1
    const id = seq.current
    try {
      const plan = await api.plan({ start, days })
      if (id === seq.current) setState({ key, plan, error: null })
    } catch (e) {
      if (id !== seq.current || isAbort(e)) return
      setState((s) => ({
        key,
        plan: s.key === key ? s.plan : null,
        error: asApiError(e),
      }))
    }
  }, [start, days, key])

  useEffect(() => {
    void reload()
  }, [reload])

  const setPlan = useCallback((fn: (p: Plan) => Plan) => {
    seq.current += 1
    setState((s) => (s.plan ? { ...s, plan: fn(s.plan) } : s))
  }, [])

  const current = state.key === key ? state : null
  return {
    plan: current?.plan ?? null,
    error: current?.error ?? null,
    loading: current === null,
    reload,
    setPlan,
  }
}
