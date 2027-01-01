import { addDays } from './dates.ts'
import { MAX_HORIZON } from './types.ts'

export type Horizon =
  | { kind: 'today' }
  | { kind: 'tomorrow' }
  | { kind: 'days'; days: 3 | 7 | 14 | 30 }
  | { kind: 'custom'; days: number }

export const PRESET_DAYS = [3, 7, 14, 30] as const
const STORAGE_KEY = 'dayplan.horizon'

export function horizonDays(h: Horizon): number {
  switch (h.kind) {
    case 'today':
    case 'tomorrow':
      return 1
    default:
      return h.days
  }
}

export function horizonLabel(h: Horizon): string {
  switch (h.kind) {
    case 'today':
      return 'Today'
    case 'tomorrow':
      return 'Tomorrow'
    case 'days':
      return `${String(h.days)} days`
    case 'custom':
      return `${String(h.days)} days`
  }
}

export function clampDays(n: number): number {
  if (!Number.isFinite(n)) return 7
  return Math.min(MAX_HORIZON, Math.max(1, Math.trunc(n)))
}

/** Maps the server-side default horizon (days) onto a selector choice. */
export function horizonFromDays(days: number): Horizon {
  const n = clampDays(days)
  if (n === 1) return { kind: 'today' }
  const preset = PRESET_DAYS.find((p) => p === n)
  if (preset !== undefined) return { kind: 'days', days: preset }
  return { kind: 'custom', days: n }
}

/** Query for GET /api/plan. `start` is omitted when the window begins today. */
export function horizonQuery(
  h: Horizon,
  today: string,
): { start?: string; days: number } {
  if (h.kind === 'tomorrow') return { start: addDays(today, 1), days: 1 }
  return { days: horizonDays(h) }
}

export function parseHorizon(raw: unknown): Horizon | null {
  if (typeof raw !== 'object' || raw === null) return null
  const o = raw as Record<string, unknown>
  switch (o.kind) {
    case 'today':
      return { kind: 'today' }
    case 'tomorrow':
      return { kind: 'tomorrow' }
    case 'days': {
      const p = PRESET_DAYS.find((d) => d === o.days)
      return p === undefined ? null : { kind: 'days', days: p }
    }
    case 'custom':
      return typeof o.days === 'number' && Number.isInteger(o.days)
        ? { kind: 'custom', days: clampDays(o.days) }
        : null
    default:
      return null
  }
}

export function loadHorizon(storage: Storage = localStorage): Horizon | null {
  try {
    const raw = storage.getItem(STORAGE_KEY)
    return raw === null ? null : parseHorizon(JSON.parse(raw))
  } catch {
    return null
  }
}

export function saveHorizon(h: Horizon, storage: Storage = localStorage): void {
  try {
    storage.setItem(STORAGE_KEY, JSON.stringify(h))
  } catch {
    // Private mode / quota: the choice just is not remembered.
  }
}
