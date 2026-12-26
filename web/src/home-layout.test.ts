import assert from 'node:assert/strict';
import { test } from 'node:test';
import { moved, nextSize, readLayout, reordered, type Known } from './home-layout.ts';

const known: Known[] = [{ id: 'clock', size: 3, start: true }, { id: 'notes', size: 2, start: true }, { id: 'moon', size: 1 }];
const ids = (list: { id: string }[]) => list.map((p) => p.id).join(' ');

test('starts with the default widgets, also when what is saved cannot be read', () => {
  for (const saved of [null, '', '{', '{"a":1}', 'null']) assert.equal(ids(readLayout(saved, known)), 'clock notes');
});

test('keeps an emptied home empty', () => assert.deepEqual(readLayout('[]', known), []));

test('drops unknown and repeated widgets and mends sizes', () => {
  const saved = JSON.stringify([{ id: 'moon', size: 2 }, null, { id: 'gone', size: 1 }, { id: 'moon', size: 1 }, { id: 'notes', size: 9 }]);
  assert.deepEqual(readLayout(saved, known), [{ id: 'moon', size: 2 }, { id: 'notes', size: 2 }]);
});

test('moves, reorders and resizes', () => {
  const list = readLayout(JSON.stringify(known), known);
  assert.equal(ids(moved(list, 'moon', -1)), 'clock moon notes');
  assert.equal(ids(moved(list, 'clock', -1)), 'clock notes moon');
  assert.equal(ids(moved(list, 'nothing', 1)), 'clock notes moon');
  assert.equal(ids(reordered(list, ['moon', 'clock'])), 'moon clock notes');
  assert.deepEqual([nextSize(1), nextSize(2), nextSize(3)], [2, 3, 1]);
});
