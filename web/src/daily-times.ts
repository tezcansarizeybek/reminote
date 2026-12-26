// Reminder times spread over a day: "eight glasses of water between nine and nine". No browser imports.

/** More than this in a day is noise, and phones keep a limited number of alarms. */
export const MOST_TIMES = 24;

/** Minutes after midnight for 'HH:MM', or null. */
export function minutesOf(time: unknown): number | null {
  const m = /^(\d{2}):(\d{2})$/.exec(String(time ?? ''));
  return m && +m[1] < 24 && +m[2] < 60 ? +m[1] * 60 + +m[2] : null;
}

export const clockText = (minutes: number) =>
  `${String(Math.floor(minutes / 60)).padStart(2, '0')}:${String(minutes % 60).padStart(2, '0')}`;

/** `count` moments from the first time to the last one, evenly apart; both ends ring. */
export function spreadTimes(from: unknown, until: unknown, count: number): number[] {
  const first = minutesOf(from), last = minutesOf(until);
  if (first === null) return [];
  const n = Math.min(MOST_TIMES, Math.max(1, Math.round(count)));
  if (last === null || last <= first || n === 1) return [first];
  const times = Array.from({ length: n }, (_, i) => Math.round(first + ((last - first) * i) / (n - 1)));
  return [...new Set(times)];
}

/**
 * Which of the day's reminders still matter: those for amounts not reached yet, and of the ones whose
 * time has passed only the latest, so that opening the app in the evening does not ring six times.
 */
export function openSlots(times: number[], reached: number, now: number | null): number[] {
  const open = times.map((_, i) => i).filter((i) => i >= reached);
  if (now === null) return open;
  const passed = open.filter((i) => times[i] <= now);
  return open.filter((i) => times[i] > now || i === passed.at(-1));
}
