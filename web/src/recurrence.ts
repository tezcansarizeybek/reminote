// Repeating to-dos: when one is done it moves to its next time.

export type Repeat = 'none' | 'daily' | 'weekdays' | 'weekly' | 'monthly' | 'yearly';

/** The next due time after a repeating task is done: always in the future. */
export function nextOccurrence(dueIso: string, repeat: Repeat, now = new Date()): string | null {
  if (repeat === 'none') return null;
  const d = new Date(dueIso);
  if (!Number.isFinite(d.getTime())) return null;
  const step = () => {
    if (repeat === 'daily') d.setDate(d.getDate() + 1);
    else if (repeat === 'weekdays') {
      do d.setDate(d.getDate() + 1);
      while (d.getDay() === 0 || d.getDay() === 6);
    } else if (repeat === 'weekly') d.setDate(d.getDate() + 7);
    else if (repeat === 'monthly') d.setMonth(d.getMonth() + 1);
    else d.setFullYear(d.getFullYear() + 1);
  };
  step();
  for (let guard = 0; d <= now && guard < 5000; guard++) step();
  return d.toISOString();
}
