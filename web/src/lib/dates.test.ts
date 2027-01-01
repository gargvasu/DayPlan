import { describe, expect, it } from 'vitest'
import {
  addDays,
  dateOfInstant,
  dayHeading,
  diffDays,
  isYmd,
  msUntilMidnight,
  todayInTz,
} from './dates.ts'

describe('date arithmetic', () => {
  it('adds days across month, year and leap boundaries', () => {
    expect(addDays('2027-01-31', 1)).toBe('2027-02-01')
    expect(addDays('2026-12-31', 1)).toBe('2027-01-01')
    expect(addDays('2028-02-28', 1)).toBe('2028-02-29')
    expect(addDays('2027-03-01', -1)).toBe('2027-02-28')
  })

  it('diffs in whole days regardless of DST', () => {
    expect(diffDays('2027-03-13', '2027-03-15')).toBe(2)
    expect(diffDays('2027-01-05', '2027-01-01')).toBe(-4)
  })

  it('validates calendar dates', () => {
    expect(isYmd('2027-02-28')).toBe(true)
    expect(isYmd('2027-02-30')).toBe(false)
    expect(isYmd('27-02-01')).toBe(false)
    expect(isYmd('')).toBe(false)
  })
})

describe('timezone helpers', () => {
  const instant = new Date('2027-01-01T03:30:00Z')

  it('computes the local date in a timezone', () => {
    expect(todayInTz('UTC', instant)).toBe('2027-01-01')
    expect(todayInTz('America/New_York', instant)).toBe('2026-12-31')
    expect(todayInTz('Pacific/Auckland', instant)).toBe('2027-01-01')
    expect(dateOfInstant('2027-01-01T03:30:00Z', 'America/New_York')).toBe(
      '2026-12-31',
    )
  })

  it('falls back to UTC for an unknown timezone', () => {
    expect(todayInTz('Not/AZone', instant)).toBe('2027-01-01')
  })

  it('measures the time to the next local midnight', () => {
    expect(msUntilMidnight('UTC', new Date('2027-01-01T23:59:30Z'))).toBe(
      30_000,
    )
    expect(msUntilMidnight('UTC', new Date('2027-01-01T12:00:00Z'))).toBe(
      43_200_000,
    )
    // 03:30 UTC is 22:30 the previous day in New York: 90 minutes to go.
    expect(msUntilMidnight('America/New_York', instant)).toBe(5_400_000)
  })
})

describe('dayHeading', () => {
  it('labels today, tomorrow, yesterday and later days', () => {
    const today = '2027-01-01'
    expect(dayHeading('2027-01-01', today, 'en-US')).toEqual({
      title: 'Today',
      subtitle: 'Fri, Jan 1',
    })
    expect(dayHeading('2027-01-02', today, 'en-US').title).toBe('Tomorrow')
    expect(dayHeading('2026-12-31', today, 'en-US').title).toBe('Yesterday')
    expect(dayHeading('2027-01-06', today, 'en-US')).toEqual({
      title: 'Wednesday',
      subtitle: 'Jan 6',
    })
    expect(dayHeading('2028-01-06', today, 'en-US').subtitle).toBe(
      'Jan 6, 2028',
    )
  })
})
