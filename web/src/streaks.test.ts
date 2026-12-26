import assert from 'node:assert/strict';
import test from 'node:test';
import { addDays, completion, isDueOn, level, streaks, weekStart, type HabitPlan } from './streaks.ts';

const today = '2026-12-22'; // a Tuesday
const habit = (fields: Partial<HabitPlan>): HabitPlan => ({ schedule: 'daily', days: [], times: 3, target: 1, done: {}, ...fields });
const days = (...keys: string[]) => Object.fromEntries(keys.map((k) => [k, 1]));
const back = (n: number) => addDays(today, -n);

test('day keys and weeks', () => {
  assert.equal(addDays('2024-02-28', 1), '2024-02-29');
  assert.equal(addDays('2026-03-28', 2), '2026-03-30');
  assert.equal(weekStart(today), '2026-12-21');
  assert.equal(weekStart('2026-12-27'), '2026-12-21');
});

test('daily streaks: today is still open, a missed day breaks', () => {
  const h = habit({ done: days(back(1), back(2), back(3), back(5), back(6)) });
  assert.equal(streaks(h, today).current, 3);
  assert.equal(streaks({ ...h, done: { ...h.done, [today]: 1 } }, today).current, 4);
  assert.equal(streaks(h, today).best, 3);
  assert.equal(streaks(habit({ done: days(back(2)) }), today).current, 0);
});

test('count habits need the full target', () => {
  const h = habit({ target: 8, done: { [today]: 5, [back(1)]: 8 } });
  assert.equal(streaks(h, today).current, 1);
  assert.equal(level(h, today), 3);
  assert.equal(level(h, back(1)), 4);
});

test('days off the schedule never break a streak', () => {
  // Mon, Wed, Fri.
  const h = habit({ schedule: 'weekdays', days: [1, 3, 5], done: days('2026-12-21', '2026-12-18', '2026-12-16', '2026-12-14') });
  assert.equal(streaks(h, today).current, 4);
  assert.equal(isDueOn(h, today), false);
  assert.equal(isDueOn(h, '2026-12-23'), true);
  // Missing Wednesday the 16th breaks it.
  const missed = habit({ ...h, done: days('2026-12-21', '2026-12-18', '2026-12-14') });
  assert.equal(streaks(missed, today).current, 2);
});

test('weekly habits count weeks', () => {
  const h = habit({ schedule: 'weekly', times: 2, done: days('2026-12-21', '2026-12-15', '2026-12-17', '2026-12-08', '2026-12-10', '2026-12-01') });
  // This week isn't over (1 of 2): the two full weeks before count.
  assert.equal(streaks(h, today).current, 2);
  assert.equal(streaks(h, today).best, 2);
  assert.equal(isDueOn(h, today), true);
  const met = habit({ ...h, done: { ...h.done, [today]: 1 } });
  assert.equal(streaks(met, today).current, 3);
  // Done today still shows; the quota met hides it on other days.
  assert.equal(isDueOn(met, today), true);
  assert.equal(isDueOn(met, '2026-12-23'), false);
});

test('completion over the last 30 days', () => {
  const all = Object.fromEntries(Array.from({ length: 30 }, (_, i) => [back(i + 1), 1]));
  assert.equal(completion(habit({ done: all }), today), 1);
  const half = Object.fromEntries(Array.from({ length: 29 }, (_, i) => [back(i + 1), i % 2 ? 0 : 1]));
  assert.equal(Math.round(completion(habit({ done: half }), today)! * 100), 52);
  // A habit made yesterday is judged from then on.
  assert.equal(completion(habit({ done: days(back(1)) }), today, 30, back(1)), 1);
  assert.equal(completion(habit({}), today, 30, today), null);
});
