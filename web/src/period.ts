export function periodDay(uid: string | null): number {
  try {
    const value = Number(localStorage.getItem('expenses.period_start_day:' + uid));
    if (Number.isInteger(value) && value >= 1 && value <= 31) return value;
  } catch { /* Storage may be blocked. */ }
  return sessionDay.get(uid) ?? 1;
}

const sessionDay = new Map<string | null, number>();

export function setPeriodDay(uid: string | null, day: number) {
  if (!Number.isInteger(day) || day < 1 || day > 31) return;
  sessionDay.set(uid, day);
  try {
    localStorage.setItem('expenses.period_start_day:' + uid, String(day));
  } catch { /* The setting remains active for this session. */ }
}

export function periodBoundary(month: Date, day: number, offset = 0) {
  const first = new Date(month.getFullYear(), month.getMonth() + offset, 1);
  const last = new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate();
  first.setDate(Math.min(day, last));
  return first;
}

export function currentPeriod(date: Date, day: number) {
  return periodBoundary(date, day) <= date
    ? new Date(date.getFullYear(), date.getMonth(), 1)
    : new Date(date.getFullYear(), date.getMonth() - 1, 1);
}
