import assert from 'node:assert/strict';
import test from 'node:test';
import { mustLock, validPin, waitAfter } from './lock-rules.ts';

test('locks after the chosen time away', () => {
  const now = 1_000_000_000;
  assert.equal(mustLock(5, now - 4 * 60_000, now), false);
  assert.equal(mustLock(5, now - 6 * 60_000, now), true);
  assert.equal(mustLock(0, now, now), true);
  // Never used here, or a clock that was turned back.
  assert.equal(mustLock(60, 0, now), true);
  assert.equal(mustLock(60, NaN, now), true);
  assert.equal(mustLock(60, now + 1, now), true);
});
test('guessing gets slower', () => {
  assert.deepEqual([0, 4, 5, 6, 7, 40].map((n) => waitAfter(n) / 1000), [0, 0, 30, 60, 120, 3600]);
});
test('pins', () => {
  assert.deepEqual(['1234', '123', '12a4', '1234567890123', ''].map(validPin), [true, false, false, false, false]);
});
