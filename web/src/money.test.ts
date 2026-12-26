import assert from 'node:assert/strict';
import test from 'node:test';
import { parseMoney } from './money.ts';

test('typed amounts are read in Turkish and English notation', () => {
  for (const [text, amount] of [
    ['1.250', 1250], ['15.000', 15000], ['1.250.000', 1250000], ['1.250,50', 1250.5], ['1,250.50', 1250.5],
    ['1 250,5', 1250.5], ['129,90', 129.9], ['1234.5', 1234.5], ['0.125', 0.125], ['1250', 1250], ['0', 0],
  ] as const) assert.equal(parseMoney(text), amount, text);
  for (const text of ['', 'abc', '1.25,3.4', '12.34,5', '-5', '1e5']) assert.equal(parseMoney(text), null, text);
});
