import { useEffect } from 'react'

/** Calls `refresh` when the tab becomes visible, the window regains focus or the network returns. */
export function useRefreshOnFocus(refresh: () => void): void {
  useEffect(() => {
    let last = Date.now()
    const trigger = () => {
      if (document.visibilityState === 'hidden') return
      const now = Date.now()
      if (now - last < 1000) return
      last = now
      refresh()
    }
    document.addEventListener('visibilitychange', trigger)
    window.addEventListener('focus', trigger)
    window.addEventListener('online', trigger)
    return () => {
      document.removeEventListener('visibilitychange', trigger)
      window.removeEventListener('focus', trigger)
      window.removeEventListener('online', trigger)
    }
  }, [refresh])
}
