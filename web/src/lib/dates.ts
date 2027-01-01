/**
 * Calendar-date helpers. Dates from the server are `YYYY-MM-DD` strings in the plan's timezone;
 * all logic here is string / UTC arithmetic and never builds a local-timezone Date from them.
 */

const YMD = /^(\d{4})-(\d{2})-(\d{2})$/

export function isYmd(s: string): boolean {
  const m = YMD.exec(s)
  if (!m) return false
  return addDays(s, 0) === s
}

function toUtcMs(ymd: string): number {
  const m = YMD.exec(ymd)
  if (!m) throw new RangeError(`Invalid date: ${ymd}`)
  return Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]))
}

export function addDays(ymd: string, n: number): string {
  return new Date(toUtcMs(ymd) + n * 86_400_000).toISOString().slice(0, 10)
}

/** `b - a` in whole days. */
export function diffDays(a: string, b: string): number {
  return Math.round((toUtcMs(b) - toUtcMs(a)) / 86_400_000)
}

function noonUtc(ymd: string): Date {
  return new Date(toUtcMs(ymd) + 12 * 3_600_000)
}

function fmt(
  ymd: string,
  opts: Intl.DateTimeFormatOptions,
  locale?: string,
): string {
  return new Intl.DateTimeFormat(locale, { ...opts, timeZone: 'UTC' }).format(
    noonUtc(ymd),
  )
}

function usableTimeZone(tz: string): string {
  try {
    new Intl.DateTimeFormat(undefined, { timeZone: tz })
    return tz
  } catch {
    return 'UTC'
  }
}

/** The calendar date in `tz` at instant `now`. */
export function todayInTz(tz: string, now: Date = new Date()): string {
  const parts = new Intl.DateTimeFormat('en-US', {
    timeZone: usableTimeZone(tz),
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
  }).formatToParts(now)
  const get = (t: string) => parts.find((p) => p.type === t)?.value ?? '01'
  return `${get('year').padStart(4, '0')}-${get('month')}-${get('day')}`
}

/** Milliseconds until the next local midnight in `tz` (at least 1 s). */
export function msUntilMidnight(tz: string, now: Date = new Date()): number {
  const parts = new Intl.DateTimeFormat('en-US', {
    timeZone: usableTimeZone(tz),
    hourCycle: 'h23',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  }).formatToParts(now)
  const get = (t: string) => Number(parts.find((p) => p.type === t)?.value ?? 0)
  const elapsed =
    (get('hour') * 3600 + get('minute') * 60 + get('second')) * 1000 +
    now.getMilliseconds()
  return Math.max(1000, 86_400_000 - elapsed)
}

export interface DayHeading {
  title: string
  subtitle: string
}

export function dayHeading(
  date: string,
  today: string,
  locale?: string,
): DayHeading {
  const sameYear = date.slice(0, 4) === today.slice(0, 4)
  const short = fmt(
    date,
    sameYear
      ? { month: 'short', day: 'numeric' }
      : { month: 'short', day: 'numeric', year: 'numeric' },
    locale,
  )
  const diff = diffDays(today, date)
  if (diff === 0) {
    return {
      title: 'Today',
      subtitle: fmt(date, { weekday: 'short' }, locale) + ', ' + short,
    }
  }
  if (diff === 1) {
    return {
      title: 'Tomorrow',
      subtitle: fmt(date, { weekday: 'short' }, locale) + ', ' + short,
    }
  }
  if (diff === -1) {
    return {
      title: 'Yesterday',
      subtitle: fmt(date, { weekday: 'short' }, locale) + ', ' + short,
    }
  }
  return { title: fmt(date, { weekday: 'long' }, locale), subtitle: short }
}

export function formatDate(date: string, locale?: string): string {
  return fmt(
    date,
    { weekday: 'short', month: 'short', day: 'numeric', year: 'numeric' },
    locale,
  )
}

export function formatShort(date: string, locale?: string): string {
  return fmt(date, { month: 'short', day: 'numeric' }, locale)
}

/** `Wed, Jan 6` style label for collapsed days. */
export function formatCompact(date: string, locale?: string): string {
  return fmt(date, { weekday: 'short', month: 'short', day: 'numeric' }, locale)
}

export function formatTime(iso: string, tz: string, locale?: string): string {
  return new Intl.DateTimeFormat(locale, {
    timeZone: usableTimeZone(tz),
    hour: 'numeric',
    minute: '2-digit',
  }).format(new Date(iso))
}

/** The `YYYY-MM-DD` of an RFC 3339 instant as seen in `tz`. */
export function dateOfInstant(iso: string, tz: string): string {
  return todayInTz(tz, new Date(iso))
}

/** The same weekday one week after `today`. */
export function nextWeek(today: string): string {
  return addDays(today, 7)
}
