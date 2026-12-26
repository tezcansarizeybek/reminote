import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clockText, MOST_TIMES, openSlots, spreadTimes } from './daily-times.ts';

const texts = (from: string, until: string, n: number) => spreadTimes(from, until, n).map(clockText);

test('spreads the reminders evenly, both ends included', () => {
  assert.deepEqual(texts('09:00', '21:00', 5), ['09:00', '12:00', '15:00', '18:00', '21:00']);
  const eight = texts('09:00', '23:00', 8);
  assert.equal(eight.length, 8);
  assert.deepEqual([eight[0], eight[1], eight[7]], ['09:00', '11:00', '23:00']);
});

test('one a day, a missing end or a wrong order ring once', () => {
  assert.deepEqual(texts('09:00', '21:00', 1), ['09:00']);
  assert.deepEqual(texts('09:00', '', 8), ['09:00']);
  assert.deepEqual(texts('21:00', '09:00', 8), ['21:00']);
  assert.deepEqual(texts('', '09:00', 8), []);
  assert.deepEqual(texts('25:00', '', 8), []);
});

test('has a ceiling and never rings twice in a minute', () => {
  assert.equal(texts('09:00', '21:00', 500).length, MOST_TIMES);
  assert.deepEqual(texts('09:00', '09:02', 8), ['09:00', '09:01', '09:02']);
});

test('leaves out what is reached, and all but the latest that passed', () => {
  const times = spreadTimes('09:00', '21:00', 5);
  assert.deepEqual(openSlots(times, 0, null), [0, 1, 2, 3, 4]);
  assert.deepEqual(openSlots(times, 2, null), [2, 3, 4]);
  assert.deepEqual(openSlots(times, 0, 16 * 60), [2, 3, 4]);
  assert.deepEqual(openSlots(times, 4, 16 * 60), [4]);
  assert.deepEqual(openSlots(times, 5, 16 * 60), []);
});
