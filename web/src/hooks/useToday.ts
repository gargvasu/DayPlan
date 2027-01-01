import { useEffect, useState } from 'react'
import { msUntilMidnight, todayInTz } from '@/lib/dates'

/** The current date in `tz`, updated at local midnight and whenever the app regains focus. */
export function useToday(tz: string): string {
  const [today, setToday] = useState(() => todayInTz(tz))

  useEffect(() => {
    const sync = () => {
      setToday(todayInTz(tz))
    }
    sync()
    let timer = 0
    const arm = () => {
      timer = window.setTimeout(
        () => {
          sync()
          arm()
        },
        msUntilMidnight(tz) + 250,
      )
    }
    arm()
    const onVisible = () => {
      if (document.visibilityState === 'visible') {
        sync()
        window.clearTimeout(timer)
        arm()
      }
    }
    document.addEventListener('visibilitychange', onVisible)
    window.addEventListener('focus', onVisible)
    return () => {
      window.clearTimeout(timer)
      document.removeEventListener('visibilitychange', onVisible)
      window.removeEventListener('focus', onVisible)
    }
  }, [tz])

  return today
}
