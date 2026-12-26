import assert from 'node:assert/strict';
import test from 'node:test';
import { nextOccurrence, repeatDay } from './recurrence.ts';

const now = new Date('2026-12-20T09:00:00');
const at = (s: string) => new Date(s).toISOString();

test('a repeating task moves to its next time in the future', () => {
  assert.equal(nextOccurrence(at('2026-12-20T08:00:00'), 'daily', now), at('2026-12-21T08:00:00'));
  // Done late: skips the missed days instead of landing in the past.
  assert.equal(nextOccurrence(at('2026-12-10T08:00:00'), 'daily', now), at('2026-12-21T08:00:00'));
  assert.equal(nextOccurrence(at('2026-12-18T10:00:00'), 'weekly', now), at('2026-12-25T10:00:00'));
  // Friday → Monday on weekdays.
  assert.equal(nextOccurrence(at('2026-12-18T10:00:00'), 'weekdays', now), at('2026-12-21T10:00:00'));
  assert.equal(nextOccurrence(at('2026-12-20T10:00:00'), 'monthly', now), at('2027-01-20T10:00:00'));
  assert.equal(nextOccurrence(at('2026-12-20T10:00:00'), 'none', now), null);
});

test('month ends are kept in short months and return after them', () => {
  const start = at('2026-01-31T09:00:00');
  const feb = nextOccurrence(start, 'monthly', new Date('2026-01-31T10:00:00'))!;
  assert.equal(feb, at('2026-02-28T09:00:00'));
  assert.equal(nextOccurrence(feb, 'monthly', new Date('2026-02-28T10:00:00'), repeatDay(start)), at('2026-03-31T09:00:00'));
  assert.equal(nextOccurrence(at('2028-02-29T09:00:00'), 'yearly', new Date('2028-02-29T10:00:00')), at('2029-02-28T09:00:00'));
  // Moved to another day by hand: the old day no longer counts.
  assert.equal(repeatDay(at('2026-02-15T09:00:00'), 31), 15);
});
