import assert from 'node:assert/strict';
import test from 'node:test';
import { dayKey, firstDayOfWeek, monthGrid, moveToDay, occurrences, weekDays } from './calendar-grid.ts';

test('a month grid is six weeks from the start of the first week', () => {
  const monday = monthGrid(2026, 11, 1);
  assert.equal(monday.length, 42);
  assert.equal(dayKey(monday[0]), '2026-11-30');
  assert.equal(dayKey(monday[41]), '2027-01-10');
  const sunday = monthGrid(2026, 11, 0);
  assert.equal(dayKey(sunday[0]), '2026-11-29');
  // A month starting on the first day of the week begins the grid itself.
  assert.equal(dayKey(monthGrid(2027, 2, 1)[0]), '2027-03-01');
});

test('a week holds the given day', () => {
  const days = weekDays(new Date(2026, 11, 27), 1).map(dayKey);
  assert.deepEqual([days[0], days[6]], ['2026-12-21', '2026-12-27']);
  assert.equal(weekDays(new Date(2026, 11, 27), 0).map(dayKey)[0], '2026-12-27');
});

test('the first day of the week follows the locale', () => {
  assert.equal(firstDayOfWeek('tr'), 1);
  assert.ok([0, 1].includes(firstDayOfWeek('en-US')));
  assert.equal(firstDayOfWeek('not a locale'), 1);
});

test('moving to another day keeps the time of day', () => {
  const moved = new Date(moveToDay(new Date(2026, 11, 22, 14, 30).toISOString(), '2027-01-05'));
  assert.deepEqual([moved.getFullYear(), moved.getMonth(), moved.getDate(), moved.getHours(), moved.getMinutes()], [2027, 0, 5, 14, 30]);
});

test('repeating items fall on every matching day in range', () => {
  const from = new Date(2026, 11, 1);
  const to = new Date(2027, 0, 1);
  const at = (y: number, m: number, d: number) => new Date(y, m, d, 9).toISOString();
  assert.deepEqual(occurrences(at(2026, 11, 22), 'none', from, to), ['2026-12-22']);
  assert.deepEqual(occurrences(at(2027, 0, 2), 'none', from, to), []);
  // Birthdays point at next year's date but still show this year.
  assert.deepEqual(occurrences(at(2027, 11, 5), 'yearly', from, to), ['2026-12-05']);
  assert.deepEqual(occurrences(at(2026, 10, 30), 'weekly', from, to), ['2026-12-07', '2026-12-14', '2026-12-21', '2026-12-28']);
  assert.equal(occurrences(at(2026, 11, 29), 'daily', from, to).length, 3);
  assert.equal(occurrences(at(2026, 11, 1), 'weekdays', from, to).length, 23);
  assert.deepEqual(occurrences(at(2026, 0, 31), 'monthly', new Date(2027, 1, 1), new Date(2027, 2, 1)), ['2027-02-28']);
  // Nothing before the first time of a non-yearly item.
  assert.deepEqual(occurrences(at(2026, 11, 20), 'weekly', from, to), ['2026-12-20', '2026-12-27']);
});
