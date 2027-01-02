import { useCallback, useEffect, useMemo, useState } from 'react'
import { ErrorState } from '@/components/ErrorState'
import { Skeleton } from '@/components/ui/skeleton'
import { ApiError, api, isAbort } from '@/lib/api'
import {
  horizonFromDays,
  loadHorizon,
  saveHorizon,
  type Horizon,
} from '@/lib/horizon'
import type { Settings } from '@/lib/types'
import { useToday } from '@/hooks/useToday'
import { HistoryView } from '../history/HistoryView.tsx'
import { NoticeProvider } from '../notice/NoticeProvider.tsx'
import { PlannerView } from '../planner/PlannerView.tsx'
import { SettingsView } from '../settings/SettingsView.tsx'
import { AppContext, type AppApi } from './app-context.ts'
import { Sidebar, TabBar, type Tab } from './Nav.tsx'
import { PwaBanner } from './PwaBanner.tsx'
import { StorageStatusBanner } from './StorageStatus.tsx'

/** Authenticated app: loads settings, then renders the three tabs. */
export function Shell() {
  const [settings, setSettings] = useState<Settings | null>(null)
  const [error, setError] = useState<ApiError | null>(null)
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    const ctrl = new AbortController()
    api
      .settings(ctrl.signal)
      .then((s) => {
        setSettings(s)
        setError(null)
      })
      .catch((e: unknown) => {
        if (isAbort(e)) return
        setError(
          e instanceof ApiError
            ? e
            : new ApiError(0, 'unknown', 'Could not load settings.'),
        )
      })
    return () => {
      ctrl.abort()
    }
  }, [attempt])

  if (!settings) {
    return (
      <div className="min-h-screen-safe mx-auto flex w-full max-w-[720px] flex-col gap-4 px-4 pt-6 xl:max-w-[780px]">
        {error ? (
          <ErrorState
            error={error}
            title="Couldn't load DayPlan"
            onRetry={() => {
              setError(null)
              setAttempt((n) => n + 1)
            }}
          />
        ) : (
          <>
            <Skeleton className="h-10 w-40" />
            <Skeleton className="h-24 rounded-2xl" />
            <Skeleton className="h-12 rounded-xl" />
            <Skeleton className="h-48 rounded-2xl" />
          </>
        )}
      </div>
    )
  }
  return <ShellReady settings={settings} onSettings={setSettings} />
}

function ShellReady({
  settings,
  onSettings,
}: {
  settings: Settings
  onSettings: (s: Settings) => void
}) {
  const today = useToday(settings.timezone)
  const [tab, setTab] = useState<Tab>('planner')
  const [horizon, setHorizonState] = useState<Horizon>(
    () => loadHorizon() ?? horizonFromDays(settings.default_horizon_days),
  )

  const setHorizon = useCallback((h: Horizon) => {
    setHorizonState(h)
    saveHorizon(h)
  }, [])

  const app = useMemo<AppApi>(
    () => ({ settings, today, setSettings: onSettings }),
    [settings, today, onSettings],
  )

  return (
    <AppContext.Provider value={app}>
      <NoticeProvider>
        {/* Keeps content out from under the status bar when installed as a PWA. */}
        <div
          aria-hidden="true"
          className="fixed inset-x-0 top-0 z-30 h-[env(safe-area-inset-top)] bg-background"
        />
        <div className="lg:flex">
          <Sidebar tab={tab} onTab={setTab} />
          <main className="safe-px min-w-0 flex-1 pb-[calc(3.5rem+env(safe-area-inset-bottom))] lg:pb-0">
            <div className="mx-auto w-full max-w-[720px] xl:max-w-[780px]">
              <PwaBanner />
              <StorageStatusBanner />
              <div hidden={tab !== 'planner'}>
                <PlannerView
                  today={today}
                  horizon={horizon}
                  onHorizon={setHorizon}
                />
              </div>
              {tab === 'history' && <HistoryView />}
              {tab === 'settings' && <SettingsView />}
            </div>
          </main>
        </div>
        <TabBar tab={tab} onTab={setTab} />
      </NoticeProvider>
    </AppContext.Provider>
  )
}
