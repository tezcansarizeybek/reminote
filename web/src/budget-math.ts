// Arithmetic behind budgets and the summary screen. Kept free of browser and app imports
// so it runs under plain node tests.

import { budgetRank } from './core.ts';
import { isDone, isScheduled, timesOf, type HabitPlan } from './streaks.ts';

export type Entry = { id: string; amount: number; currency: string; category: string; spent_at: string; note?: string };
export type BudgetLike = { id: string; category: string; amount: number; currency: string; updated_at?: string; _space?: unknown };
export type Level = 'ok' | 'warn' | 'over';
export type Progress = { category: string; limit: number; currency: string; spent: number; ratio: number; level: Level };

/** The overall budget's category key; it counts every spending category. */
export const TOTAL = 'total';
const LEVELS: Level[] = ['ok', 'warn', 'over'];

const time = (iso: unknown) => (typeof iso === 'string' ? Date.parse(iso) : NaN);

/** Records with a usable amount and date; currency upper-cased, TRY when missing or odd. */
export function cleanEntries(docs: Record<string, unknown>[]): Entry[] {
  const out: Entry[] = [];
  for (const d of docs) {
    const amount = Number(d.amount);
    if (!Number.isFinite(amount) || !Number.isFinite(time(d.spent_at))) continue;
    const currency = typeof d.currency === 'string' && /^[A-Za-z]{3}$/.test(d.currency) ? d.currency.toUpperCase() : 'TRY';
    out.push({
      id: String(d.id ?? ''), amount, currency, category: String(d.category ?? 'other'),
      spent_at: d.spent_at as string, note: typeof d.note === 'string' ? d.note : '',
    });
  }
  return out;
}

export const within = (iso: unknown, start: Date, end: Date) => {
  const at = time(iso);
  return at >= start.getTime() && at < end.getTime();
};

/** The currency most entries use; the given fallback when there are none. */
export function mainCurrency(entries: Entry[], fallback = 'TRY') {
  const counts = new Map<string, number>();
  for (const e of entries) counts.set(e.currency, (counts.get(e.currency) ?? 0) + 1);
  return [...counts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0] ?? fallback;
}

/** Spending per category in one currency between start (inclusive) and end (exclusive). */
export function byCategory(spending: Entry[], start: Date, end: Date, currency: string) {
  const sums = new Map<string, number>();
  for (const e of spending) {
    if (e.currency !== currency || !within(e.spent_at, start, end)) continue;
    sums.set(e.category, (sums.get(e.category) ?? 0) + e.amount);
  }
  return sums;
}

export function totalIn(entries: Entry[], start: Date, end: Date, currency: string) {
  let sum = 0;
  for (const e of entries) if (e.currency === currency && within(e.spent_at, start, end)) sum += e.amount;
  return Math.round(sum * 100) / 100;
}

/** Change from previous to current in percent; null when there is nothing to compare with. */
export function percentChange(current: number, previous: number): number | null {
  if (!(previous > 0)) return null;
  return Math.round(((current - previous) / previous) * 100);
}

export function largest(spending: Entry[], start: Date, end: Date, count = 5) {
  return spending.filter((e) => within(e.spent_at, start, end)).sort((a, b) => b.amount - a.amount).slice(0, count);
}

/**
 * One budget per category. Records can exist in several spaces; the one in `space` wins,
 * then the most recently edited. Zero or negative limits mean "no budget".
 */
export function activeBudgets<B extends BudgetLike>(budgets: B[], space: string | null): Map<string, B> {
  const here = (b: B) => (typeof b._space === 'string' && b._space ? b._space : null) === space;
  const picked = new Map<string, B>();
  for (const b of budgets) {
    if (!b.category || !(Number(b.amount) > 0)) continue;
    const current = picked.get(b.category);
    if (!current || (here(b) && !here(current)) || (here(b) === here(current) && String(b.updated_at ?? '') > String(current.updated_at ?? ''))) {
      picked.set(b.category, b);
    }
  }
  return picked;
}

export const budgetLevel = (spent: number, limit: number): Level => LEVELS[budgetRank(spent, limit)];

/** Spent against each budget for a period: the overall budget first, then the fullest. */
export function budgetProgress(budgets: Iterable<BudgetLike>, spending: Entry[], start: Date, end: Date): Progress[] {
  const rows: Progress[] = [];
  for (const b of budgets) {
    const limit = Number(b.amount);
    const currency = String(b.currency || 'TRY').toUpperCase();
    const spent = b.category === TOTAL
      ? totalIn(spending, start, end, currency)
      : Math.round((byCategory(spending, start, end, currency).get(b.category) ?? 0) * 100) / 100;
    rows.push({ category: b.category, limit, currency, spent, ratio: limit > 0 ? spent / limit : 0, level: budgetLevel(spent, limit) });
  }
  return rows.sort((a, b) => (a.category === TOTAL ? -1 : b.category === TOTAL ? 1 : b.ratio - a.ratio));
}

/** The level worth announcing: one higher than any announced before, never 'ok'. */
export function newAlert(announced: Level | undefined, now: Level): Level | null {
  return now !== 'ok' && LEVELS.indexOf(now) > LEVELS.indexOf(announced ?? 'ok') ? now : null;
}

// Weeks

/** Local calendar day as YYYY-MM-DD. */
export const dayKey = (date: Date) =>
  `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;

/** Midnight of the Monday that starts the week holding `date`, shifted by whole weeks. */
export function weekStart(date: Date, offsetWeeks = 0) {
  const start = new Date(date.getFullYear(), date.getMonth(), date.getDate());
  start.setDate(start.getDate() - ((start.getDay() + 6) % 7) + offsetWeeks * 7);
  return start;
}

const addDays = (date: Date, days: number) => new Date(date.getFullYear(), date.getMonth(), date.getDate() + days);

/** Records whose `field` timestamp falls in [start, end). */
export const countBetween = (docs: Record<string, unknown>[], field: string, start: Date, end: Date) =>
  docs.filter((d) => within(d[field], start, end)).length;

/**
 * Share of the expected habit-days kept from `start` through `today` (inclusive), counting each habit
 * only from the day it was created: its scheduled days, or its times a week in proportion to the days
 * gone by. Null when nothing is due yet.
 */
export function habitRate(habits: Record<string, unknown>[], start: Date, today: Date): number | null {
  let due = 0;
  let done = 0;
  for (const h of habits) {
    const plan = { schedule: 'daily', times: 3, ...h, done: h.done && typeof h.done === 'object' ? h.done : {} } as HabitPlan;
    let days = 0;
    let kept = 0;
    const born = time(h.created_at);
    for (let day = start; day <= today; day = addDays(day, 1)) {
      if (Number.isFinite(born) && addDays(day, 1).getTime() <= born) continue;
      const key = dayKey(day);
      if (plan.schedule !== 'weekly' && !isScheduled(plan, key)) continue;
      days++;
      if (isDone(plan, key)) kept++;
    }
    const expected = plan.schedule === 'weekly' ? (timesOf(plan) * days) / 7 : days;
    due += expected;
    done += Math.min(kept, expected);
  }
  return due ? Math.round((done / due) * 100) : null;
}

/** Focus minutes for each of the seven days from `start`. */
export function minutesPerDay(sessions: Record<string, unknown>[], start: Date) {
  const days = [0, 0, 0, 0, 0, 0, 0];
  const end = addDays(start, 7);
  for (const s of sessions) {
    const minutes = Number(s.minutes);
    if (!Number.isFinite(minutes) || minutes <= 0 || !within(s.started_at, start, end)) continue;
    const at = new Date(time(s.started_at));
    const index = Math.round((new Date(at.getFullYear(), at.getMonth(), at.getDate()).getTime() - start.getTime()) / 86400000);
    if (index >= 0 && index < 7) days[index] += minutes;
  }
  return days.map((m) => Math.round(m));
}
