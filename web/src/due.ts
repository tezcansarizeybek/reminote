// When something with a due time counts as late. No browser imports, so it runs under node's tests.

/** Planning items without a time of day are stored at noon. */
export const isNoon = (iso: string) => {
  const d = new Date(iso);
  return d.getHours() === 12 && d.getMinutes() === 0;
};

/** To-dos that belong to a whole day: birthdays and the like, and all-day calendar events. */
export function isAllDay(n: { occasion?: unknown; all_day?: unknown; source?: unknown; remind?: unknown; due_at?: string | null }): boolean {
  if ((n.occasion && typeof n.occasion === 'object') || n.all_day === true) return true;
  // Events brought in before `all_day` was kept: they were put at 09:00 with a reminder at that time.
  if (typeof n.source !== 'string' || !n.source.startsWith('google:event:') || n.remind !== 0 || !n.due_at) return false;
  const d = new Date(n.due_at);
  return d.getHours() === 9 && d.getMinutes() === 0;
}

export function overdue(iso: string, wholeDay: boolean, now = new Date()): boolean {
  const due = new Date(iso);
  return due < (wholeDay ? new Date(now.getFullYear(), now.getMonth(), now.getDate()) : now);
}
