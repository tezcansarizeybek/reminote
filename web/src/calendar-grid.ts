// Date math for the calendar screen: grids, day keys and repeating items. No browser imports,
// so it can be tested with node directly.

export type Repeat = 'none' | 'daily' | 'weekdays' | 'weekly' | 'monthly' | 'yearly';

const pad = (n: number) => String(n).padStart(2, '0');

/** Local calendar day as YYYY-MM-DD. */
export const dayKey = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

export const fromKey = (key: string) => {
  const [y, m, d] = key.split('-').map(Number);
  return new Date(y, m - 1, d);
};

export const addDays = (d: Date, n: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);

/** First day of the week for a locale, 0 = Sunday … 6 = Saturday. Monday where the runtime cannot tell. */
export function firstDayOfWeek(locale: string): number {
  try {
    const l = new Intl.Locale(locale) as Intl.Locale & {
      weekInfo?: { firstDay: number };
      getWeekInfo?: () => { firstDay: number };
    };
    const first = (l.getWeekInfo?.() ?? l.weekInfo)?.firstDay;
    // weekInfo counts Monday = 1 … Sunday = 7.
    if (first && first >= 1 && first <= 7) return first % 7;
  } catch { /* Older engines: fall through. */ }
  return 1;
}

/** The first day of the week that contains `d`. */
export const startOfWeek = (d: Date, firstDay: number) => addDays(d, -((d.getDay() - firstDay + 7) % 7));

/** Six full weeks starting on the week that holds the 1st of the month. */
export const monthGrid = (year: number, month: number, firstDay: number) => {
  const start = startOfWeek(new Date(year, month, 1), firstDay);
  return Array.from({ length: 42 }, (_, i) => addDays(start, i));
};

export const weekDays = (d: Date, firstDay: number) => {
  const start = startOfWeek(d, firstDay);
  return Array.from({ length: 7 }, (_, i) => addDays(start, i));
};

/** The same time of day on another day (local time, so it survives a DST change). */
export function moveToDay(iso: string, key: string): string {
  const from = new Date(iso);
  const to = fromKey(key);
  to.setHours(from.getHours(), from.getMinutes(), from.getSeconds(), from.getMilliseconds());
  return to.toISOString();
}

/**
 * Days in [from, to) on which an item falls. A repeating item counts from its due day onwards;
 * yearly ones (birthdays) also in earlier years, since they always point at the next time.
 */
export function occurrences(iso: string, repeat: Repeat, from: Date, to: Date): string[] {
  const due = new Date(iso);
  if (!Number.isFinite(due.getTime())) return [];
  const day = new Date(due.getFullYear(), due.getMonth(), due.getDate());
  if (repeat === 'none') return day >= from && day < to ? [dayKey(day)] : [];
  const out: string[] = [];
  if (repeat === 'yearly') {
    for (let y = from.getFullYear(); y <= to.getFullYear(); y++) {
      const last = new Date(y, day.getMonth() + 1, 0).getDate();
      const d = new Date(y, day.getMonth(), Math.min(day.getDate(), last));
      if (d >= from && d < to) out.push(dayKey(d));
    }
    return out;
  }
  if (repeat === 'monthly') {
    for (let i = 0; ; i++) {
      const first = new Date(day.getFullYear(), day.getMonth() + i, 1);
      if (first >= to) break;
      const last = new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate();
      const d = new Date(first.getFullYear(), first.getMonth(), Math.min(day.getDate(), last));
      if (d >= from && d < to) out.push(dayKey(d));
    }
    return out;
  }
  const step = repeat === 'weekly' ? 7 : 1;
  let d = day;
  // Jump close to the visible range instead of walking from a due date years back.
  if (d < from) d = addDays(d, Math.floor((from.getTime() - d.getTime()) / 86400000 / step) * step);
  for (; d < to; d = addDays(d, step)) {
    if (d < from || d < day) continue;
    if (repeat === 'weekdays' && (d.getDay() === 0 || d.getDay() === 6)) continue;
    out.push(dayKey(d));
  }
  return out;
}
