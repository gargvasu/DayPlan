import { describe, expect, it } from 'vitest'
import {
  clampDays,
  horizonDays,
  horizonFromDays,
  horizonQuery,
  loadHorizon,
  parseHorizon,
  saveHorizon,
} from './horizon.ts'

describe('horizon', () => {
  it('maps server defaults onto selector choices', () => {
    expect(horizonFromDays(1)).toEqual({ kind: 'today' })
    expect(horizonFromDays(7)).toEqual({ kind: 'days', days: 7 })
    expect(horizonFromDays(10)).toEqual({ kind: 'custom', days: 10 })
    expect(horizonFromDays(9999)).toEqual({ kind: 'custom', days: 366 })
  })

  it('builds plan queries', () => {
    expect(horizonQuery({ kind: 'today' }, '2027-01-01')).toEqual({ days: 1 })
    expect(horizonQuery({ kind: 'tomorrow' }, '2027-01-31')).toEqual({
      start: '2027-02-01',
      days: 1,
    })
    expect(horizonQuery({ kind: 'custom', days: 45 }, '2027-01-01')).toEqual({
      days: 45,
    })
    expect(horizonDays({ kind: 'days', days: 14 })).toBe(14)
  })

  it('clamps custom day counts to 1..366', () => {
    expect(clampDays(0)).toBe(1)
    expect(clampDays(400)).toBe(366)
    expect(clampDays(12.9)).toBe(12)
    expect(clampDays(Number.NaN)).toBe(7)
  })

  it('rejects malformed stored values and round-trips good ones', () => {
    expect(parseHorizon({ kind: 'days', days: 5 })).toBeNull()
    expect(parseHorizon('nope')).toBeNull()
    expect(parseHorizon({ kind: 'custom', days: 1.5 })).toBeNull()
    localStorage.clear()
    expect(loadHorizon()).toBeNull()
    saveHorizon({ kind: 'custom', days: 21 })
    expect(loadHorizon()).toEqual({ kind: 'custom', days: 21 })
    localStorage.setItem('dayplan.horizon', '{bad json')
    expect(loadHorizon()).toBeNull()
  })
})
