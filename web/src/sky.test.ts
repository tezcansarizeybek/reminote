import assert from 'node:assert/strict';
import { test } from 'node:test';
import { moonAt, sunTimes } from './sky.ts';

const near = (got: Date | null, utc: string, minutes = 3) =>
  assert.ok(got && Math.abs(got.getTime() - Date.parse(utc)) <= minutes * 60_000, `${got?.toISOString()} is not ${utc}`);

test('sunrise and sunset match the almanac', () => {
  const paris = sunTimes(new Date(2024, 5, 21), 48.8566, 2.3522);
  near(paris.rise, '2024-06-21T03:47:00Z');
  near(paris.set, '2024-06-21T19:58:00Z');
  const quito = sunTimes(new Date(2024, 2, 20), -0.1807, -78.4678);
  assert.ok(Math.abs(quito.length - 727) <= 3);
});

test('the day belongs to the place, east and west', () => {
  const tokyo = sunTimes(new Date(2024, 0, 1), 35.6762, 139.6503);
  near(tokyo.rise, '2023-12-31T21:51:00Z');
  near(tokyo.set, '2024-01-01T07:38:00Z');
});

test('at the poles the sun stays up or down', () => {
  assert.deepEqual([sunTimes(new Date(2024, 5, 21), 78, 15).rise, sunTimes(new Date(2024, 5, 21), 78, 15).length], [null, 1440]);
  assert.equal(sunTimes(new Date(2024, 11, 21), 78, 15).length, 0);
});

test('knows full and new moons', () => {
  const full = moonAt(new Date('2024-02-24T12:30:00Z'));
  assert.equal(full.phase, 4);
  assert.ok(full.lit > 0.98);
  const fresh = moonAt(new Date('2024-04-08T18:21:00Z'));
  assert.equal(fresh.phase, 0);
  assert.ok(fresh.lit < 0.02);
  const quarter = moonAt(new Date('2024-05-15T11:48:00Z'));
  assert.equal(quarter.phase, 2);
  assert.ok(quarter.waxing);
  assert.ok(quarter.nextFull.getTime() > Date.parse('2024-05-21') && quarter.nextFull.getTime() < Date.parse('2024-05-25'));
});
