import { createContext, useContext } from 'react'
import type { AuthState } from '@/lib/types'

export interface AuthApi {
  setState: (s: AuthState) => void
  signOut: () => Promise<void>
}

export const AuthContext = createContext<AuthApi | null>(null)

export function useAuth(): AuthApi {
  const ctx = useContext(AuthContext)
  if (!ctx) throw new Error('useAuth must be used inside <AuthGate>')
  return ctx
}
