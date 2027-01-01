import { Fingerprint, LogOut, ShieldCheck } from 'lucide-react'
import { useEffect, useState, type SyntheticEvent, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Input, Label } from '@/components/ui/input'
import { Segmented } from '@/components/ui/segmented'
import { Spinner } from '@/components/ui/spinner'
import { ApiError, api, isAbort } from '@/lib/api'
import { clampDays } from '@/lib/horizon'
import { setThemePref, useThemePref, type ThemePref } from '@/lib/theme'
import { MAX_HORIZON, type AppleStatus } from '@/lib/types'
import { useAuth } from '../auth/auth-context.ts'
import {
  PasskeyError,
  passkeysSupported,
  reauthenticateWithPasskey,
  registerPasskey,
} from '../auth/passkeys.ts'
import { useNotice } from '../notice/notice-context.ts'
import { useApp } from '../shell/app-context.ts'

const THEMES: { value: ThemePref; label: string }[] = [
  { value: 'system', label: 'System' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
]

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
  const { signOut } = useAuth()
  const notice = useNotice()
  const theme = useThemePref()

  const [tz, setTz] = useState(settings.timezone)
  const [days, setDays] = useState(String(settings.default_horizon_days))
  const [saving, setSaving] = useState(false)
  const [formError, setFormError] = useState<string | null>(null)
  const [passkeyBusy, setPasskeyBusy] = useState(false)
  const [appleStatus, setAppleStatus] = useState<AppleStatus | null>(null)
  const [appleBusy, setAppleBusy] = useState(false)

  useEffect(() => {
    const ctrl = new AbortController()
    api
      .appleStatus(ctrl.signal)
      .then((s) => {
        setAppleStatus(s)
      })
      .catch((e: unknown) => {
        if (isAbort(e)) return
      })
    return () => {
      ctrl.abort()
    }
  }, [])

  const linkApple = async () => {
    setAppleBusy(true)
    try {
      await reauthenticateWithPasskey()
      window.location.assign('/api/auth/apple/link')
    } catch (err) {
      if (err instanceof PasskeyError && err.kind === 'cancelled') {
        notice.info(err.message)
      } else {
        notice.error(err, "Couldn't verify passkey to link Apple Account")
      }
      setAppleBusy(false)
    }
  }

  const unlinkApple = async () => {
    setAppleBusy(true)
    try {
      await reauthenticateWithPasskey()
      await api.appleUnlink()
      const fresh = await api.appleStatus()
      setAppleStatus(fresh)
      notice.info('Apple Account unlinked')
    } catch (err) {
      if (err instanceof PasskeyError && err.kind === 'cancelled') {
        notice.info(err.message)
      } else {
        notice.error(err, "Couldn't unlink Apple Account")
      }
    } finally {
      setAppleBusy(false)
    }
  }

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

  const addPasskey = async () => {
    setPasskeyBusy(true)
    try {
      await registerPasskey()
      notice.info('Passkey added to this device')
    } catch (err) {
      if (err instanceof PasskeyError && err.kind === 'cancelled') {
        notice.info(err.message)
      } else if (err instanceof PasskeyError || err instanceof ApiError) {
        notice.error(err, "Couldn't add passkey")
      } else {
        notice.error(err, "Couldn't add passkey")
      }
    } finally {
      setPasskeyBusy(false)
    }
  }

  const logout = async () => {
    try {
      await signOut()
    } catch (err) {
      notice.error(err, "Couldn't sign out")
    }
  }

  return (
    <div className="flex flex-col gap-4 pb-6">
      <header className="pt-[max(1.25rem,env(safe-area-inset-top))]">
        <h1 className="text-[2rem] leading-tight font-bold tracking-tight">
          Settings
        </h1>
      </header>

      <Card title="Appearance">
        <Segmented
          label="Theme"
          options={THEMES}
          value={theme}
          onChange={setThemePref}
        />
      </Card>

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

      <Card title="Security">
        <p className="text-sm text-muted-foreground">
          Register a passkey on this device so you can sign in here too.
        </p>
        <Button
          variant="outline"
          size="touch"
          disabled={passkeyBusy || !passkeysSupported()}
          onClick={() => {
            void addPasskey()
          }}
        >
          {passkeyBusy ? <Spinner /> : <Fingerprint />}
          Add a passkey on this device
        </Button>
        {appleStatus?.enabled && (
          <div className="flex flex-col gap-2 rounded-xl border bg-muted/40 p-3">
            <div className="flex items-center gap-2 text-sm font-medium">
              <ShieldCheck className="size-4 text-tint" />
              Sign in with Apple
            </div>
            <p className="text-xs text-muted-foreground">
              {appleStatus.linked
                ? `Linked${appleStatus.email_hint ? ` (${appleStatus.email_hint})` : ''}.`
                : 'Not linked. Verify with a passkey to link your Apple Account.'}
            </p>
            {appleStatus.linked ? (
              <Button
                variant="outline"
                size="touch"
                disabled={
                  appleBusy ||
                  !passkeysSupported() ||
                  appleStatus.passkey_count === 0
                }
                onClick={() => {
                  void unlinkApple()
                }}
              >
                {appleBusy && <Spinner />}
                Unlink Apple Account
              </Button>
            ) : (
              <Button
                variant="outline"
                size="touch"
                disabled={appleBusy || !passkeysSupported()}
                onClick={() => {
                  void linkApple()
                }}
              >
                {appleBusy && <Spinner />}
                Link Apple Account
              </Button>
            )}
          </div>
        )}
        <Button
          variant="destructive"
          size="touch"
          onClick={() => {
            void logout()
          }}
        >
          <LogOut /> Sign out
        </Button>
      </Card>

      <p className="text-center text-xs text-muted-foreground">
        DayPlan web {__APP_VERSION__}
      </p>
    </div>
  )
}
