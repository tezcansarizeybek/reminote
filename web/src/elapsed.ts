// Calendar maths for day counters: time since or until a date in years, months and days,
// and the next round number worth celebrating. All in local time.

const DAY = 86400000;

/** A local Date from 'YYYY-MM-DD' or 'YYYY-MM-DDTHH:MM'; null when unreadable. */
export function parseMoment(value: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2}))?/.exec(value ?? '');
  if (!m) return null;
  const d = new Date(+m[1], +m[2] - 1, +m[3], +(m[4] ?? 0), +(m[5] ?? 0));
  return Number.isFinite(d.getTime()) && d.getDate() === +m[3] ? d : null;
}

const daysInMonth = (y: number, m: number) => new Date(y, m + 1, 0).getDate();

/** Adds calendar months, keeping the day but never spilling over: Jan 31 + 1 month = Feb 28 (29). */
export function addMonths(date: Date, n: number): Date {
  const y = date.getFullYear(), m = date.getMonth() + n;
  const d = new Date(y, m, 1, date.getHours(), date.getMinutes(), date.getSeconds(), date.getMilliseconds());
  d.setDate(Math.min(date.getDate(), daysInMonth(d.getFullYear(), d.getMonth())));
  return d;
}

export function addCalendarDays(date: Date, n: number): Date {
  const d = new Date(date);
  d.setDate(d.getDate() + n);
  return d;
}

/** Calendar days from a's date to b's date, ignoring the time of day (and DST). */
export const calendarDays = (a: Date, b: Date) =>
  Math.round((Date.UTC(b.getFullYear(), b.getMonth(), b.getDate()) - Date.UTC(a.getFullYear(), a.getMonth(), a.getDate())) / DAY);

const clock = (d: Date) => d.getHours() * 3600000 + d.getMinutes() * 60000 + d.getSeconds() * 1000 + d.getMilliseconds();

/** Whole days that have passed from `from` to `to` (from <= to). */
export const wholeDays = (from: Date, to: Date) => calendarDays(from, to) - (clock(to) < clock(from) ? 1 : 0);

export type Span = { years: number; months: number; days: number; hours: number; minutes: number; seconds: number; totalDays: number };

/** The gap between two moments in calendar units; the order of the arguments doesn't matter. */
export function span(a: Date, b: Date): Span {
  const [from, to] = a <= b ? [a, b] : [b, a];
  let months = (to.getFullYear() - from.getFullYear()) * 12 + to.getMonth() - from.getMonth();
  if (addMonths(from, months) > to) months--;
  const anchor = addMonths(from, months);
  const days = wholeDays(anchor, to);
  const rest = to.getTime() - addCalendarDays(anchor, days).getTime();
  return {
    years: Math.floor(months / 12),
    months: months % 12,
    days,
    hours: Math.floor(rest / 3600000),
    minutes: Math.floor((rest % 3600000) / 60000),
    seconds: Math.floor((rest % 60000) / 1000),
    totalDays: wholeDays(from, to),
  };
}

export type Milestone = { kind: 'days' | 'months' | 'years'; n: number; at: Date; inDays: number };

export const DAY_MILESTONES = [100, 500, 1000, 5000, 10000];

/**
 * The next milestone of a "since" counter from today on (today included): a round number of days,
 * an anniversary, or a month birthday during the first year.
 */
export function nextMilestone(start: Date, now: Date): Milestone | null {
  const found: Milestone[] = [];
  const add = (kind: Milestone['kind'], n: number, at: Date) => {
    const inDays = calendarDays(now, at);
    if (inDays >= 0) found.push({ kind, n, at, inDays });
  };
  for (const n of DAY_MILESTONES) add('days', n, addCalendarDays(start, n));
  for (let n = 1; n < 12; n++) add('months', n, addMonths(start, n));
  const years = Math.max(1, now.getFullYear() - start.getFullYear());
  for (let n = years; n <= years + 1; n++) add('years', n, addMonths(start, n * 12));
  // Days before months before years when two fall on the same day.
  const order = { days: 0, months: 1, years: 2 };
  found.sort((x, y) => x.inDays - y.inDays || order[x.kind] - order[y.kind]);
  return found[0] ?? null;
}

/** Days before the day itself (or a milestone), or every day; null is no reminder. */
export type CounterRemind = number | 'daily' | null;
export type CounterAlert = { at: Date; kind: 'daily' | 'day' | 'milestone'; milestone?: Milestone };

/**
 * When a counter rings: before the day it counts down to and, once that has passed, before each
 * milestone; or every day at `time` for the coming week.
 */
export function counterAlerts(date: string, remind: CounterRemind, time: string, now: Date): CounterAlert[] {
  const start = parseMoment(date);
  const clock = /^(\d{2}):(\d{2})$/.exec(time ?? '') ?? ['', '09', '00'];
  if (!start || remind === null) return [];
  const on = (day: Date, add: number) => new Date(day.getFullYear(), day.getMonth(), day.getDate() + add, +clock[1], +clock[2]);
  if (remind === 'daily') return Array.from({ length: 8 }, (_, i): CounterAlert => ({ at: on(now, i), kind: 'daily' }));
  // Ones from the last two days stay listed: they may have been put off until tomorrow.
  const since = addCalendarDays(now, -2);
  const out: CounterAlert[] = [{ at: on(start, -remind), kind: 'day' }];
  let from = since > start ? since : start;
  for (let i = 0; i < 4; i++) {
    const m = nextMilestone(start, from);
    if (!m) break;
    out.push({ at: on(m.at, -remind), kind: 'milestone', milestone: { ...m, inDays: remind } });
    from = addCalendarDays(m.at, 1);
  }
  return out.filter((a) => a.at >= since);
}

export type TimeUnit = 'year' | 'month' | 'week' | 'day' | 'hour' | 'minute' | 'second';

/** "1.234 gün", "3 years": a number with its unit, pluralised the way the language does it. */
export function formatUnit(n: number, unit: TimeUnit, lang: string, display: 'long' | 'short' | 'narrow' = 'long') {
  try {
    return new Intl.NumberFormat(lang, { style: 'unit', unit, unitDisplay: display }).format(n);
  } catch {
    return `${n} ${unit}`;
  }
}
