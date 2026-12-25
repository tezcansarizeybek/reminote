import assert from 'node:assert/strict';
import test from 'node:test';
import { due, following, paymentId, perMonth, remindTime } from './recurring-dates.ts';

const at = (y: number, m: number, d: number) => new Date(y, m - 1, d, 12).toISOString();

test('only payments that have come are added', () => {
  assert.deepEqual(due(at(2027, 1, 1), 'monthly', 1, new Date(2026, 11, 31)), { dates: [], next: at(2027, 1, 1) });
  assert.deepEqual(due(at(2026, 11, 5), 'monthly', 5, new Date(2027, 0, 5, 13)), {
    dates: [at(2026, 11, 5), at(2026, 12, 5), at(2027, 1, 5)], next: at(2027, 2, 5),
  });
});
test('the last day of the month stays the last day', () => {
  const dates = due(at(2027, 1, 31), 'monthly', 31, new Date(2027, 4, 1)).dates;
  assert.deepEqual(dates, [at(2027, 1, 31), at(2027, 2, 28), at(2027, 3, 31), at(2027, 4, 30)]);
  assert.equal(following(at(2028, 2, 29), 'yearly', 29), at(2029, 2, 28));
});
test('a long gap is caught up bit by bit', () => {
  const first = due(at(2020, 1, 1), 'weekly', 1, new Date(2026, 0, 1), 10);
  assert.equal(first.dates.length, 10);
  assert.equal(first.next, following(first.dates[9], 'weekly', 1));
});
test('ids, averages and reminders', () => {
  assert.equal(paymentId('ab12', at(2027, 1, 5)), 'ab12-2027-01-05');
  assert.equal(perMonth(1200, 'yearly'), 100);
  assert.equal(perMonth(120, 'weekly'), 520);
  assert.equal(remindTime(at(2027, 1, 1), 1), new Date(2026, 11, 31, 9).getTime());
});
