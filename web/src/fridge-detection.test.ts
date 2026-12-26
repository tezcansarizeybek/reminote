import assert from 'node:assert/strict';
import test from 'node:test';
import { reviewMatches, suggestions, type Detection } from './fridge-detection.ts';

const hit: Detection = { label: 'cucumber', score: 0.48, box: { xmin: 0, ymin: 0.05, xmax: 0.4, ymax: 0.6 } };
const other = { xmin: 0.6, ymin: 0, xmax: 1, ymax: 0.5 };

test('overlapping predictions use the strongest label regardless of input order', () => {
  const weaker = { ...hit, label: 'zucchini', score: 0.36, box: { ...hit.box, xmin: 0.03 } };
  const result = suggestions([weaker, hit, { ...hit, label: 'apple', box: other }], true);
  assert.deepEqual(result.map((r) => r.name), ['Salatalık', 'Elma']);
  assert.deepEqual(result.map((r) => r.category), ['produce', 'fruits']);
});

test('several sightings of one product are a single suggestion, not a quantity', () => {
  const result = suggestions([hit, { ...hit, box: other }], false);
  assert.deepEqual(result, [{ name: 'cucumber', category: 'produce', box: hit.box }]);
});

test('invalid, unknown and weak predictions are ignored, valid crops stay inside the photo', () => {
  assert.deepEqual(suggestions([{ ...hit, score: 0.01 }, { ...hit, score: NaN }, { ...hit, label: 'door' },
    { ...hit, box: { ...hit.box, xmin: 1.1 } }], true), []);
  const [result] = suggestions([{ ...hit, box: { ...hit.box, xmin: -0.1, ymax: 1.2 } }], true);
  assert.deepEqual(result.box, { ...hit.box, ymin: 0.05, ymax: 1 });
});

test('crops come back from the Rust core with every decimal intact', () => {
  const box = { xmin: 0.24327035393973687, ymin: 0.5294593278163897, xmax: 0.6906480746872045, ymax: 0.9384588881359797 };
  assert.deepEqual(suggestions([{ ...hit, box }], true)[0].box, box);
});

test('repeated products still suppress a weaker guess at the second location', () => {
  const result = suggestions([hit, { ...hit, box: other }, { ...hit, box: other, label: 'zucchini', score: 0.35 }], true);
  assert.deepEqual(result.map((r) => r.name), ['Salatalık']);
});

test('another shelf keeps existing rows and never increments quantities', () => {
  const previous = ['  SALATALIK! ', 'Süt'];
  const result = suggestions([hit, { ...hit, label: 'apple', box: other }], true, previous);
  assert.deepEqual(result.map((r) => r.name), ['Elma']);
  assert.deepEqual(previous, ['  SALATALIK! ', 'Süt']);
});

test('only checked rows with the same normalized name conflict', () => {
  const rows = [{ name: 'İnek sütü', checked: true }, { name: ' inek  sütü ', checked: false }];
  assert.deepEqual(reviewMatches(rows, [], null).map((r) => r.duplicate), [false, false]);
  rows[1].checked = true;
  assert.deepEqual(reviewMatches(rows, [], null).map((r) => r.duplicate), [true, true]);
});

test('inventory warnings follow the selected space and include every matching batch', () => {
  const rows = [{ name: 'Limon', checked: true }];
  const inventory = [{ name: 'LİMON' }, { name: 'limon', _space: 'home' }, { name: 'Limon', _space: null }];
  assert.deepEqual(reviewMatches(rows, inventory, null)[0].matches, [inventory[0], inventory[2]]);
  assert.deepEqual(reviewMatches(rows, inventory, 'home')[0].matches, [inventory[1]]);
  assert.deepEqual(reviewMatches(rows, inventory, 'other')[0].matches, []);
});
