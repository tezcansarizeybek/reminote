// Habit progress: which days a habit is due, streaks and how often it was kept.
// Days are local calendar days written as 'YYYY-MM-DD'; the maths runs in UTC so
// daylight-saving changes never make a day 23 or 25 hours long.

import { calculate } from './core.ts';

export type Schedule = 'daily' | 'weekdays' | 'weekly';

export type HabitPlan = {
  schedule: Schedule;
  /** Weekdays it is due on (0 = Sunday), for 'weekdays'. */
  days: number[];
  /** Days a week it should be done, for 'weekly'. */
  times: number;
  /** Count that makes a day done: 1 for a plain check, 8 for "8 glasses". */
  target: number;
  /** Count per day. */
  done: Record<string, number>;
};

const DAY = 86400000;
const pad = (n: number) => String(n).padStart(2, '0');
const parse = (key: string) => {
  const [y, m, d] = key.split('-').map(Number);
  return Date.UTC(y, m - 1, d);
};
const format = (ms: number) => new Date(ms).toISOString().slice(0, 10);

export const dayKey = (d = new Date()) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
export const addDays = (key: string, n: number) => format(parse(key) + n * DAY);
export const weekday = (key: string) => new Date(parse(key)).getUTCDay();
/** Monday of the key's week. */
export const weekStart = (key: string) => addDays(key, -((weekday(key) + 6) % 7));

export const targetOf = (h: HabitPlan) => Math.max(1, Math.round(Number(h.target) || 1));
export const timesOf = (h: HabitPlan) => Math.min(7, Math.max(1, Math.round(Number(h.times) || 1)));
export const countOn = (h: HabitPlan, key: string) => Math.max(0, Number(h.done?.[key]) || 0);
export const isDone = (h: HabitPlan, key: string) => countOn(h, key) >= targetOf(h);
/** Whether missing this day counts against the habit (weekly habits have no fixed days). */
export const isScheduled = (h: HabitPlan, key: string) =>
  h.schedule === 'weekdays' ? (h.days ?? []).includes(weekday(key)) : h.schedule === 'daily';

export function doneInWeek(h: HabitPlan, key: string) {
  const start = weekStart(key);
  let n = 0;
  for (let i = 0; i < 7; i++) if (isDone(h, addDays(start, i))) n++;
  return n;
}

/** Shown in today's list: scheduled days, and weekly habits until the week's quota is met. */
export function isDueOn(h: HabitPlan, key: string) {
  if (h.schedule === 'weekly') return isDone(h, key) || doneInWeek(h, key) < timesOf(h);
  return isScheduled(h, key);
}

/** Weekdays that count when missed, as bits (Sunday first). */
const dayMask = (h: HabitPlan) => {
  if (h.schedule === 'daily') return 127;
  return h.schedule === 'weekdays' ? [0, 1, 2, 3, 4, 5, 6].reduce((mask, d) => mask | ((h.days ?? []).includes(d) ? 1 << d : 0), 0) : 0;
};

/**
 * Completed days in a row (weeks, for weekly habits): up to today, and the longest ever. Days the
 * habit isn't scheduled on are skipped, and today (or this week) only adds — it is still open.
 */
export const streaks = (h: HabitPlan, today: string) => calculate<{ current: number; best: number }>('streaks', {
  today, schedule: h.schedule, times: timesOf(h), days: dayMask(h),
  done: Object.keys(h.done ?? {}).filter((key) => /^\d{4}-\d\d-\d\d$/.test(key) && isDone(h, key)),
});

/**
 * Share of the expected days kept over the last `span` days (0–1), not counting days before
 * `since` (when the habit was made) or today while it is still open. Null with nothing expected yet.
 */
export function completion(h: HabitPlan, today: string, span = 30, since?: string | null): number | null {
  let from = addDays(today, -(span - 1));
  if (since && since > from) from = since;
  const to = isDone(h, today) ? today : addDays(today, -1);
  if (to < from) return isDone(h, today) ? 1 : null;
  let expected = 0, kept = 0;
  for (let key = from; key <= to; key = addDays(key, 1)) {
    const done = isDone(h, key);
    if (h.schedule === 'weekly') kept += done ? 1 : 0;
    else if (isScheduled(h, key)) {
      expected++;
      if (done) kept++;
    }
  }
  if (h.schedule === 'weekly') {
    const days = (parse(to) - parse(from)) / DAY + 1;
    expected = (timesOf(h) * days) / 7;
  }
  return expected > 0 ? Math.min(1, kept / expected) : null;
}

/** Heat map shade 0–4 for a day. */
export const level = (h: HabitPlan, key: string) => Math.min(4, Math.ceil((countOn(h, key) / targetOf(h)) * 4));
