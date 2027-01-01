// Questions about dates and the web client's answers to them, for src/plan/dates.rs:
//   TZ=Europe/Istanbul node --experimental-strip-types rust/app/tests/dates.mts
import { writeFileSync } from 'node:fs';
import { nextOccurrence, repeatDay, type Repeat } from '../../../web/src/recurrence.ts';
import { dayKey, fromKey, monthGrid, moveToDay, occurrences } from '../../../web/src/calendar-grid.ts';

let seed = 7;
const random = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
const REPEATS: Repeat[] = ['none', 'daily', 'weekdays', 'weekly', 'monthly', 'yearly'];
const time = () => new Date(2023 + random(6), random(12), random(3) ? 1 + random(28) : 27 + random(5), random(24), random(60)).toISOString();
const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
const at = new Date('2027-07-01T00:00:00Z'), pad = (n: number) => String(n).padStart(2, '0'), off = -at.getTimezoneOffset();
const clock = `${dayKey(at)}T${pad(at.getHours())}:${pad(at.getMinutes())}:00${off < 0 ? '-' : '+'}${pad(Math.abs(off) / 60 | 0)}:${pad(Math.abs(off) % 60)}`;
const many = <T>(n: number, make: () => T) => Array.from({ length: n }, make);
const out = {
  zone, clock,
  next: many(400, () => {
    const due = time(), now = time(), repeat = REPEATS[random(6)], day = random(2) ? 28 + random(4) : undefined;
    return { due, now, repeat, day, next: nextOccurrence(due, repeat, new Date(now), day), repeat_day: repeatDay(due, day) };
  }),
  days: many(300, () => {
    const due = time(), repeat = REPEATS[random(6)], from = dayKey(new Date(time())), to = new Date(fromKey(from));
    to.setDate(to.getDate() + (random(2) ? 42 : 7));
    return { due, repeat, from, to: dayKey(to), days: occurrences(due, repeat, fromKey(from), to) };
  }),
  grids: many(60, () => {
    const d = new Date(time()), first = [0, 1, 6][random(3)];
    return { day: dayKey(d), first, days: monthGrid(d.getFullYear(), d.getMonth(), first).map(dayKey) };
  }),
  moves: many(60, () => {
    const due = time(), to = dayKey(new Date(time()));
    return { due, to, at: moveToDay(due, to) };
  }),
};
writeFileSync(new URL('./dates.json', import.meta.url), JSON.stringify(out));
