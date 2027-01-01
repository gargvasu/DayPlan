import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import { ApiError, api, isAbort, setUnauthorizedHandler } from '@/lib/api'
import type { AuthState } from '@/lib/types'
import { AuthContext, type AuthApi } from './auth-context.ts'
import { AuthLayout } from './AuthLayout.tsx'
import { LoginScreen } from './LoginScreen.tsx'
import { SetupScreen } from './SetupScreen.tsx'

type Status =
  | { kind: 'loading' }
  | { kind: 'error'; message: string }
  | { kind: 'ready'; state: AuthState; appleLoginAvailable: boolean }

/** Decides between setup, login and the app from GET /api/auth/status. */
export function AuthGate({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<Status>({ kind: 'loading' })
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    const ctrl = new AbortController()
    api
      .authStatus(ctrl.signal)
      .then((r) => {
        setStatus({
          kind: 'ready',
          state: r.state,
          appleLoginAvailable: r.apple_login_available === true,
        })
      })
      .catch((e: unknown) => {
        if (isAbort(e)) return
        setStatus({
          kind: 'error',
          message:
            e instanceof ApiError
              ? e.message
              : 'Could not load sign-in status.',
        })
      })
    return () => {
      ctrl.abort()
    }
  }, [attempt])

  useEffect(() => {
    setUnauthorizedHandler(() => {
      setStatus((prev) => ({
        kind: 'ready',
        state: 'login_required',
        appleLoginAvailable:
          prev.kind === 'ready' ? prev.appleLoginAvailable : false,
      }))
    })
    return () => {
      setUnauthorizedHandler(null)
    }
  }, [])

  const setState = useCallback((state: AuthState) => {
    setStatus((prev) => ({
      kind: 'ready',
      state,
      appleLoginAvailable:
        prev.kind === 'ready' ? prev.appleLoginAvailable : false,
    }))
  }, [])

  const signOut = useCallback(async () => {
    await api.logout()
    setStatus((prev) => ({
      kind: 'ready',
      state: 'login_required',
      appleLoginAvailable:
        prev.kind === 'ready' ? prev.appleLoginAvailable : false,
    }))
  }, [])

  const value = useMemo<AuthApi>(
    () => ({ setState, signOut }),
    [setState, signOut],
  )

  if (status.kind === 'loading') {
    return (
      <div className="grid min-h-dvh place-items-center">
        <Spinner className="size-6" label="Loading" />
      </div>
    )
  }
  if (status.kind === 'error') {
    return (
      <AuthLayout title="DayPlan">
        <p role="alert" className="text-center text-destructive">
          {status.message}
        </p>
        <Button
          variant="tint"
          size="touch"
          onClick={() => {
            setStatus({ kind: 'loading' })
            setAttempt((n) => n + 1)
          }}
        >
          Try again
        </Button>
      </AuthLayout>
    )
  }
  return (
    <AuthContext.Provider value={value}>
      {status.state === 'setup_required' ? (
        <SetupScreen />
      ) : status.state === 'login_required' ? (
        <LoginScreen appleLoginAvailable={status.appleLoginAvailable} />
      ) : (
        children
      )}
    </AuthContext.Provider>
  )
}
