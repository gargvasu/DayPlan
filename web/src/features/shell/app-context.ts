import { createContext, useContext } from 'react'
import type { Settings } from '@/lib/types'

export interface AppApi {
  settings: Settings
  today: string
  setSettings: (s: Settings) => void
}

export const AppContext = createContext<AppApi | null>(null)

export function useApp(): AppApi {
  const ctx = useContext(AppContext)
  if (!ctx) throw new Error('useApp must be used inside <Shell>')
  return ctx
}
