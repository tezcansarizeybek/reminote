import assert from 'node:assert/strict';
import test from 'node:test';
import { isStale, rootKey, snoozeId, snoozeUntil, withSnoozed } from './snooze.ts';

const now = new Date(2026, 11, 31, 22, 30);

test('snooze times', () => {
  assert.equal(snoozeUntil('10m', now), new Date(2026, 11, 31, 22, 40).getTime());
  assert.equal(snoozeUntil('1h', now), new Date(2026, 11, 31, 23, 30).getTime());
  assert.equal(snoozeUntil('tomorrow', now), new Date(2027, 0, 1, 9).getTime());
});
test('a snoozed reminder follows its task', () => {
  const item = { key: 'n:a@5', at: 5, title: 'x' };
  const [, again] = withSnoozed([item], { 'n:a@5': 50, 'n:gone@1': 60 });
  assert.deepEqual(again, { key: 'z:n:a@5@50', at: 50, title: 'x' });
  assert.equal(rootKey(again.key), item.key);
  assert.equal(rootKey(item.key), item.key);
  // Done, deleted or moved to another time: nothing rings.
  assert.equal(withSnoozed([], { 'n:a@5': 50 }).length, 0);
});
test('old ones are forgotten', () => {
  const at = now.getTime();
  assert.deepEqual([at - 3 * 86_400_000, at - 1000, at + 1000].map((u) => isStale(u, at)), [true, false, false]);
  // The server takes these characters only.
  assert.match(snoozeId('n:0a1b@1798219000000'), /^[A-Za-z0-9_-]{1,128}$/);
  assert.notEqual(snoozeId('n:a@1'), snoozeId('n:a@2'));
});
