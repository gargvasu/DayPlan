import { request } from '@/lib/api'
import type { AuthState } from '@/lib/types'
import {
  prepareCreationOptions,
  prepareRequestOptions,
  serializeAuthentication,
  serializeRegistration,
  type CreationOptionsJSON,
  type RequestOptionsJSON,
} from '@/lib/webauthn'

export type PasskeyFailure = 'unsupported' | 'cancelled' | 'failed'

export class PasskeyError extends Error {
  readonly kind: PasskeyFailure

  constructor(kind: PasskeyFailure, message: string) {
    super(message)
    this.name = 'PasskeyError'
    this.kind = kind
  }
}

export function passkeysSupported(): boolean {
  return (
    typeof window !== 'undefined' &&
    'PublicKeyCredential' in window &&
    typeof navigator !== 'undefined' &&
    'credentials' in navigator &&
    typeof navigator.credentials.create === 'function'
  )
}

function ensureSupported(): void {
  if (!passkeysSupported()) {
    throw new PasskeyError(
      'unsupported',
      'This browser does not support passkeys. Use a current version of Safari, Chrome, Edge or Firefox over HTTPS.',
    )
  }
}

function mapDomError(e: unknown, registering: boolean): unknown {
  if (e instanceof DOMException) {
    if (e.name === 'NotAllowedError' || e.name === 'AbortError') {
      return new PasskeyError(
        'cancelled',
        'The passkey prompt was cancelled or timed out.',
      )
    }
    if (e.name === 'InvalidStateError' && registering) {
      return new PasskeyError(
        'failed',
        'A passkey for DayPlan already exists on this device.',
      )
    }
    if (e.name === 'SecurityError') {
      return new PasskeyError(
        'failed',
        'Passkeys need a secure (HTTPS) origin that matches the server configuration.',
      )
    }
    return new PasskeyError(
      'failed',
      e.message || 'The passkey operation failed.',
    )
  }
  return e
}

interface StartResponse<O> {
  token: string
  options: O
}

/** Registers a passkey. Pass the one-time setup code during first-run setup; omit when signed in. */
export async function registerPasskey(setupCode?: string): Promise<AuthState> {
  ensureSupported()
  const start = await request<StartResponse<CreationOptionsJSON>>(
    'POST',
    '/auth/register/start',
    setupCode === undefined ? {} : { setup_code: setupCode },
  )
  let cred: Credential | null
  try {
    cred = await navigator.credentials.create({
      publicKey: prepareCreationOptions(start.options),
    })
  } catch (e) {
    throw mapDomError(e, true)
  }
  if (!(cred instanceof PublicKeyCredential)) {
    throw new PasskeyError('cancelled', 'No passkey was created.')
  }
  const res = await request<{ state: AuthState }>(
    'POST',
    '/auth/register/finish',
    { token: start.token, credential: serializeRegistration(cred) },
  )
  return res.state
}

export async function signInWithPasskey(): Promise<AuthState> {
  ensureSupported()
  const start = await request<StartResponse<RequestOptionsJSON>>(
    'POST',
    '/auth/login/start',
    {},
  )
  let cred: Credential | null
  try {
    cred = await navigator.credentials.get({
      publicKey: prepareRequestOptions(start.options),
    })
  } catch (e) {
    throw mapDomError(e, false)
  }
  if (!(cred instanceof PublicKeyCredential)) {
    throw new PasskeyError('cancelled', 'No passkey was selected.')
  }
  const res = await request<{ state: AuthState }>(
    'POST',
    '/auth/login/finish',
    { token: start.token, credential: serializeAuthentication(cred) },
  )
  return res.state
}

/** Verifies a fresh passkey assertion for sensitive security actions (link/unlink Apple). */
export async function reauthenticateWithPasskey(): Promise<void> {
  ensureSupported()
  const start = await request<StartResponse<RequestOptionsJSON>>(
    'POST',
    '/auth/reauth/start',
    {},
  )
  let cred: Credential | null
  try {
    cred = await navigator.credentials.get({
      publicKey: prepareRequestOptions(start.options),
    })
  } catch (e) {
    throw mapDomError(e, false)
  }
  if (!(cred instanceof PublicKeyCredential)) {
    throw new PasskeyError('cancelled', 'No passkey was selected.')
  }
  await request<undefined>('POST', '/auth/reauth/finish', {
    token: start.token,
    credential: serializeAuthentication(cred),
  })
}
