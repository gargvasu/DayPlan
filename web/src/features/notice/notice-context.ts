import { createContext, useContext } from 'react'
import { ApiError } from '@/lib/api'
import { PasskeyError } from '../auth/passkeys.ts'

export interface Notice {
  id: number
  kind: 'info' | 'error' | 'unknown'
  message: string
}

export const OUTCOME_UNKNOWN_MESSAGE =
  'The change may not have been saved — reload to check.'

export function describeError(
  e: unknown,
  prefix?: string,
): { kind: Notice['kind']; message: string } {
  if (e instanceof ApiError) {
    if (e.outcomeUnknown) {
      return { kind: 'unknown', message: OUTCOME_UNKNOWN_MESSAGE }
    }
    return {
      kind: 'error',
      message: prefix ? `${prefix}: ${e.message}` : e.message,
    }
  }
  if (e instanceof PasskeyError) {
    return {
      kind: 'error',
      message: prefix ? `${prefix}: ${e.message}` : e.message,
    }
  }
  return {
    kind: 'error',
    message: prefix
      ? `${prefix}: something went wrong.`
      : 'Something went wrong.',
  }
}

export interface NoticeApi {
  /** Transient confirmation or hint. */
  info: (message: string) => void
  /** Reports a failed call; `outcome_unknown` gets a distinct "reload to check" message. */
  error: (e: unknown, prefix?: string) => void
}

export const NoticeContext = createContext<NoticeApi | null>(null)

export function useNotice(): NoticeApi {
  const ctx = useContext(NoticeContext)
  if (!ctx) throw new Error('useNotice must be used inside <NoticeProvider>')
  return ctx
}
