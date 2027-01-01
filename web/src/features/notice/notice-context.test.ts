import { describe, expect, it } from 'vitest'
import { ApiError } from '@/lib/api'
import { PasskeyError } from '../auth/passkeys.ts'
import { describeError, OUTCOME_UNKNOWN_MESSAGE } from './notice-context.ts'

describe('describeError', () => {
  it('shows the passkey failure message instead of a generic one', () => {
    const e = new PasskeyError('failed', 'A passkey already exists here.')
    expect(describeError(e, "Couldn't add passkey")).toEqual({
      kind: 'error',
      message: "Couldn't add passkey: A passkey already exists here.",
    })
  })

  it('keeps unknown errors generic and outcome_unknown distinct', () => {
    expect(describeError(new Error('secret detail'), 'X').message).toBe(
      'X: something went wrong.',
    )
    expect(
      describeError(new ApiError(502, 'outcome_unknown', 'x')).message,
    ).toBe(OUTCOME_UNKNOWN_MESSAGE)
  })
})
