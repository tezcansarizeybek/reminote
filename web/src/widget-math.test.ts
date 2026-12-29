import assert from 'node:assert/strict';
import { test } from 'node:test';
import { sunTimes } from './sky.ts';
import { calculate, convert, gone, UNITS } from './widget-math.ts';

test('the calculator keeps the order of operations', () => {
  assert.equal(calculate('2+3×4'), 14);
  assert.equal(calculate('(2+3)*4−-1'), 21);
  assert.equal(calculate('0,1+0.2'), 0.3);
  assert.equal(calculate('200×15%'), 30);
  assert.equal(calculate('8÷2÷2'), 2);
  assert.equal(calculate('2×(3+4'), 14);
});

test('what is not a sum has no value', () => {
  for (const text of ['', '2+', '1÷0', '2 3', 'alert(1)', '1.2.3', ')', '()']) assert.equal(calculate(text), null, text);
});

test('units convert there and back', () => {
  assert.equal(convert(100, 'celsius', 'fahrenheit'), 212);
  assert.ok(Math.abs(convert(1, 'mile', 'kilometer')! - 1.609344) < 1e-9);
  assert.equal(convert(1, 'mile', 'kilogram'), null);
  for (const kind of Object.values(UNITS)) for (const a of Object.keys(kind)) for (const b of Object.keys(kind)) {
    assert.ok(Math.abs(convert(convert(7, a, b)!, b, a)! - 7) < 1e-9, `${a} ${b}`);
    // The names have to be ones Intl can write.
    new Intl.NumberFormat('en', { style: 'unit', unit: a });
  }
});

test('knows how much of the time has gone', () => {
  const noon = gone(new Date(2026, 0, 7, 12), 1); // a Wednesday
  assert.equal(noon.day, 0.5);
  assert.ok(Math.abs(noon.week - 2.5 / 7) < 1e-9);
  assert.equal(gone(new Date(2026, 5, 1), 0).month, 0);
  // On a Sunday a week that begins on Monday is nearly over, one that begins on Sunday has just begun.
  assert.ok(gone(new Date(2026, 0, 11, 12), 1).week > 0.9 && gone(new Date(2026, 0, 11, 12), 0).week < 0.1);
});

test('the golden hour lies around sunrise and sunset', () => {
  const day = new Date(2026, 8, 20), at = (height?: number) => sunTimes(day, 41, 29, height);
  assert.ok(at(-6).rise! < at(-4).rise! && at(-4).rise! < at().rise! && at().rise! < at(6).rise!);
  assert.ok(at(6).set! < at().set! && at().set! < at(-4).set! && at(-4).set! < at(-6).set!);
});
