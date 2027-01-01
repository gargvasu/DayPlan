import { Fingerprint } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import { ApiError } from '@/lib/api'
import { useAuth } from './auth-context.ts'
import { AuthLayout } from './AuthLayout.tsx'
import {
  PasskeyError,
  passkeysSupported,
  signInWithPasskey,
} from './passkeys.ts'

const APPLE_ERRORS: Record<string, string> = {
  apple_cancelled: 'Apple sign-in was cancelled.',
  apple_unlinked: 'This Apple Account is not linked to DayPlan.',
  apple_expired: 'The sign-in attempt expired. Please try again.',
  apple_unreachable: 'Could not reach Apple right now. Please try again.',
  apple_unavailable: 'Sign in with Apple is not available.',
  apple_failed: 'Apple sign-in failed. Please try again.',
  reauth_required: 'Verify your passkey first to link your Apple Account.',
}

function readAuthErrorFromUrl(): string | null {
  try {
    const code = new URLSearchParams(window.location.search).get('auth_error')
    if (!code) return null
    return APPLE_ERRORS[code] ?? 'Sign-in failed. Please try again.'
  } catch {
    return null
  }
}

function AppleLogo() {
  return (
    <svg
      viewBox="0 0 24 24"
      className="size-4 shrink-0 fill-current"
      aria-hidden="true"
    >
      <path d="M16.365 1.43c0 1.14-.493 2.27-1.177 3.08-.744.9-1.99 1.57-2.987 1.57-.12 0-.23-.02-.3-.03-.01-.06-.04-.22-.04-.39 0-1.15.572-2.27 1.206-2.98.804-.94 2.142-1.64 3.248-1.68.03.13.05.28.05.43zm4.565 15.71c-.03.07-.463 1.58-1.518 3.12-.945 1.34-1.94 2.71-3.43 2.71-1.517 0-1.9-.88-3.63-.88-1.698 0-2.302.91-3.67.91-1.377 0-2.332-1.26-3.428-2.8-1.287-1.82-2.323-4.63-2.323-7.28 0-4.28 2.797-6.55 5.552-6.55 1.448 0 2.675.95 3.6.95.865 0 2.222-1.01 3.902-1.01.613 0 2.886.06 4.374 2.19-.13.09-2.383 1.37-2.383 4.19 0 3.26 2.854 4.42 2.955 4.45z" />
    </svg>
  )
}

export function LoginScreen({
  appleLoginAvailable = false,
}: {
  appleLoginAvailable?: boolean
}) {
  const { setState } = useAuth()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(() =>
    readAuthErrorFromUrl(),
  )
  const supported = passkeysSupported()
  const prompted = useRef(false)

  const signIn = async (silentCancel: boolean) => {
    setBusy(true)
    setError(null)
    try {
      setState(await signInWithPasskey())
    } catch (e) {
      if (e instanceof PasskeyError) {
        if (!(silentCancel && e.kind === 'cancelled')) setError(e.message)
      } else if (e instanceof ApiError) {
        setError(e.message)
      } else {
        setError('Sign-in failed. Please try again.')
      }
    } finally {
      setBusy(false)
    }
  }

  // Prompt once on arrival; if the browser blocks it (needs a gesture) the button still works.
  useEffect(() => {
    if (prompted.current || !supported || error) return
    prompted.current = true
    void signIn(true)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  return (
    <AuthLayout title="DayPlan" subtitle="Sign in to see your plan.">
      <div className="flex flex-col gap-3">
        <Button
          variant="tint"
          size="touch"
          disabled={busy || !supported}
          onClick={() => {
            void signIn(false)
          }}
        >
          {busy ? <Spinner className="text-white" /> : <Fingerprint />}
          Sign in with passkey
        </Button>
        {appleLoginAvailable && (
          <a
            href="/api/v1/auth/apple/login"
            className="inline-flex h-11 w-full items-center justify-center gap-2 rounded-xl bg-black px-4 text-[17px] font-medium text-white transition-opacity outline-none hover:opacity-90 focus-visible:ring-3 focus-visible:ring-ring/50 dark:border dark:border-white/20"
          >
            <AppleLogo />
            Sign in with Apple
          </a>
        )}
        {!supported && !appleLoginAvailable && (
          <p role="alert" className="text-sm text-destructive">
            This browser does not support passkeys.
          </p>
        )}
        {!supported && appleLoginAvailable && (
          <p className="text-xs text-muted-foreground">
            Passkeys are not supported in this browser. Use Sign in with Apple
            above.
          </p>
        )}
        <p
          role="alert"
          aria-live="assertive"
          className="min-h-5 text-sm text-destructive"
        >
          {error}
        </p>
      </div>
    </AuthLayout>
  )
}
