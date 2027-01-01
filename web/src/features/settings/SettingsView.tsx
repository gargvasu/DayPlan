import { useState, type SyntheticEvent, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Input, Label } from '@/components/ui/input'
import { Spinner } from '@/components/ui/spinner'
import { ApiError, api } from '@/lib/api'
import { clampDays } from '@/lib/horizon'
import { MAX_HORIZON } from '@/lib/types'
import { useAuth } from '../auth/auth-context.ts'
import { useNotice } from '../notice/notice-context.ts'
import { useApp } from '../shell/app-context.ts'
import { SecuritySettings } from './SecuritySettings.tsx'

function timeZones(): string[] {
  try {
    return Intl.supportedValuesOf('timeZone')
  } catch {
    return []
  }
}

function Card({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-3 rounded-2xl border bg-card p-4">
      <h2 className="text-base font-semibold">{title}</h2>
      {children}
    </section>
  )
}

export function SettingsView() {
  const { settings, setSettings } = useApp()
  const { setState } = useAuth()
  const notice = useNotice()

  const [tz, setTz] = useState(settings.timezone)
  const [days, setDays] = useState(String(settings.default_horizon_days))
  const [saving, setSaving] = useState(false)
  const [formError, setFormError] = useState<string | null>(null)

  const dirty =
    tz.trim() !== settings.timezone ||
    clampDays(Number(days)) !== settings.default_horizon_days

  const save = async (e: SyntheticEvent) => {
    e.preventDefault()
    setSaving(true)
    setFormError(null)
    try {
      const saved = await api.saveSettings({
        timezone: tz.trim(),
        default_horizon_days: clampDays(Number(days)),
      })
      setSettings(saved)
      setTz(saved.timezone)
      setDays(String(saved.default_horizon_days))
      notice.info('Settings saved')
    } catch (err) {
      setFormError(
        err instanceof ApiError ? err.message : 'Could not save settings.',
      )
      if (err instanceof ApiError && err.outcomeUnknown) notice.error(err)
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="flex flex-col gap-4 pb-6">
      <header className="pt-[max(1.25rem,env(safe-area-inset-top))]">
        <h1 className="text-[2rem] leading-tight font-bold tracking-tight">
          Settings
        </h1>
      </header>

      <Card title="Planning">
        <form
          onSubmit={(e) => {
            void save(e)
          }}
          className="flex flex-col gap-4"
        >
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="s-tz">Timezone</Label>
            <Input
              id="s-tz"
              value={tz}
              list="tz-list"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
              onChange={(e) => {
                setTz(e.target.value)
              }}
            />
            <datalist id="tz-list">
              {timeZones().map((z) => (
                <option key={z} value={z} />
              ))}
            </datalist>
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="s-days">Default horizon (days)</Label>
            <Input
              id="s-days"
              type="number"
              inputMode="numeric"
              min={1}
              max={MAX_HORIZON}
              value={days}
              onChange={(e) => {
                setDays(e.target.value)
              }}
            />
          </div>
          <p
            role="alert"
            aria-live="assertive"
            className="text-sm text-destructive empty:hidden"
          >
            {formError}
          </p>
          <Button
            type="submit"
            variant="tint"
            size="touch"
            disabled={!dirty || saving}
          >
            {saving && <Spinner className="text-white" />}
            Save settings
          </Button>
        </form>
      </Card>

      <SecuritySettings
        appName="DayPlan"
        storageHealth={{
          label: 'Database',
          healthy: true,
          detail: 'Local SQLite authoritative store',
        }}
        onSignedOut={() => {
          setState('login_required')
        }}
      />
    </div>
  )
}
