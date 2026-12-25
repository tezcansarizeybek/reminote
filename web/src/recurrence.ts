// Repeating to-dos: when one is done it moves to its next time.

export type Repeat = 'none' | 'daily' | 'weekdays' | 'weekly' | 'monthly' | 'yearly';

/**
 * The day of the month a monthly or yearly task belongs to. In a short month it falls on the last
 * day; `stored` (the note's `repeat_day`) remembers the real one, and counts only then.
 */
export function repeatDay(dueIso: string, stored?: unknown): number {
  const d = new Date(dueIso);
  const last = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
  const day = Number(stored);
  return d.getDate() === last && day > last && day <= 31 ? day : d.getDate();
}

/** The next due time after a repeating task is done: always in the future. */
export function nextOccurrence(dueIso: string, repeat: Repeat, now = new Date(), anchor?: unknown): string | null {
  if (repeat === 'none') return null;
  const d = new Date(dueIso);
  if (!Number.isFinite(d.getTime())) return null;
  const day = repeatDay(dueIso, anchor);
  const addMonths = (n: number) => {
    d.setDate(1);
    d.setMonth(d.getMonth() + n);
    d.setDate(Math.min(day, new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate()));
  };
  const step = () => {
    if (repeat === 'daily') d.setDate(d.getDate() + 1);
    else if (repeat === 'weekdays') {
      do d.setDate(d.getDate() + 1);
      while (d.getDay() === 0 || d.getDay() === 6);
    } else if (repeat === 'weekly') d.setDate(d.getDate() + 7);
    else if (repeat === 'monthly') addMonths(1);
    else addMonths(12);
  };
  step();
  for (let guard = 0; d <= now && guard < 5000; guard++) step();
  return d.toISOString();
}
