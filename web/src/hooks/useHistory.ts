import { useCallback, useEffect, useRef, useState } from 'react'
import { ApiError, api, isAbort } from '@/lib/api'
import type { TaskView } from '@/lib/types'

export const HISTORY_PAGE = 50

interface State {
  items: TaskView[]
  total: number
  loaded: boolean
  error: ApiError | null
  loadingMore: boolean
}

export function useHistory() {
  const [state, setState] = useState<State>({
    items: [],
    total: 0,
    loaded: false,
    error: null,
    loadingMore: false,
  })
  const seq = useRef(0)
  const count = useRef(0)

  // Refetch the first page (or as many items as are already shown) from scratch.
  const reload = useCallback(async () => {
    seq.current += 1
    const id = seq.current
    try {
      const page = await api.history(Math.max(HISTORY_PAGE, count.current), 0)
      if (id !== seq.current) return
      count.current = page.items.length
      setState({
        items: page.items,
        total: page.total,
        loaded: true,
        error: null,
        loadingMore: false,
      })
    } catch (e) {
      if (id !== seq.current || isAbort(e)) return
      setState((s) => ({
        ...s,
        error:
          e instanceof ApiError
            ? e
            : new ApiError(0, 'unknown', 'Could not load history.'),
        loadingMore: false,
      }))
    }
  }, [])

  useEffect(() => {
    void reload()
  }, [reload])

  const loadMore = useCallback(async () => {
    seq.current += 1
    const id = seq.current
    setState((s) => ({ ...s, loadingMore: true, error: null }))
    try {
      const page = await api.history(HISTORY_PAGE, count.current)
      if (id !== seq.current) return
      setState((s) => {
        const seen = new Set(s.items.map((t) => t.id))
        const items = [...s.items, ...page.items.filter((t) => !seen.has(t.id))]
        count.current = items.length
        return { ...s, items, total: page.total, loadingMore: false }
      })
    } catch (e) {
      if (id !== seq.current || isAbort(e)) return
      setState((s) => ({
        ...s,
        loadingMore: false,
        error:
          e instanceof ApiError
            ? e
            : new ApiError(0, 'unknown', 'Could not load more.'),
      }))
    }
  }, [])

  const removeLocal = useCallback((id: string) => {
    setState((s) => {
      const items = s.items.filter((t) => t.id !== id)
      count.current = items.length
      return { ...s, items, total: Math.max(0, s.total - 1) }
    })
  }, [])

  return { ...state, reload, loadMore, removeLocal }
}
