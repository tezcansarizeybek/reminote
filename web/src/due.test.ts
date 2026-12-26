import assert from 'node:assert/strict';
import test from 'node:test';
import { isAllDay, overdue } from './due.ts';

test('what is due on a day is late only the day after', () => {
  const due = new Date(2026, 11, 25, 9).toISOString();
  assert.equal(overdue(due, false, new Date(2026, 11, 25, 15)), true);
  assert.equal(overdue(due, true, new Date(2026, 11, 25, 15)), false);
  assert.equal(overdue(due, true, new Date(2026, 11, 26, 0, 1)), true);
});

test('occasions and all-day events belong to the whole day', () => {
  const due_at = new Date(2026, 11, 25, 9).toISOString();
  assert.equal(isAllDay({ occasion: { name: 'x' }, due_at }), true);
  assert.equal(isAllDay({ source: 'google:event:1', remind: 0, due_at }), true);
  assert.equal(isAllDay({ source: 'google:event:1', remind: 30, due_at }), false);
  assert.equal(isAllDay({ due_at }), false);
});
