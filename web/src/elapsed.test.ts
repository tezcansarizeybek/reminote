import assert from 'node:assert/strict';
import test from 'node:test';
import { addMonths, calendarDays, counterAlerts, nextMilestone, parseMoment, span } from './elapsed.ts';

const d = (s: string) => parseMoment(s)!;
const ymd = (x: Date) => `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, '0')}-${String(x.getDate()).padStart(2, '0')}`;

test('reads dates with and without a time, and rejects impossible ones', () => {
  assert.equal(d('2024-02-29').getDate(), 29);
  assert.equal(d('2024-05-01T14:30').getHours(), 14);
  assert.equal(parseMoment('2023-02-29'), null);
  assert.equal(parseMoment('soon'), null);
});

test('adding months never spills into the next month', () => {
  assert.equal(ymd(addMonths(d('2025-01-31'), 1)), '2025-02-28');
  assert.equal(ymd(addMonths(d('2024-01-31'), 1)), '2024-02-29');
  assert.equal(ymd(addMonths(d('2024-02-29'), 12)), '2025-02-28');
  assert.equal(ymd(addMonths(d('2024-02-29'), 48)), '2028-02-29');
  assert.equal(ymd(addMonths(d('2025-03-31'), -1)), '2025-02-28');
});

test('spans are counted in calendar years, months and days', () => {
  const s = span(d('2021-08-10'), d('2024-12-22'));
  assert.deepEqual([s.years, s.months, s.days], [3, 4, 12]);
  assert.equal(s.totalDays, calendarDays(d('2021-08-10'), d('2024-12-22')));
  // Month end: Jan 31 → Feb 28 is one month, not 28 days.
  const e = span(d('2025-01-31'), d('2025-02-28'));
  assert.deepEqual([e.years, e.months, e.days], [0, 1, 0]);
  // A leap day birthday is a year old on Feb 28.
  assert.deepEqual([span(d('2024-02-29'), d('2025-02-28')).years, span(d('2024-02-29'), d('2025-02-27')).months], [1, 11]);
  assert.equal(span(d('2024-01-01'), d('2025-01-01')).totalDays, 366);
  // The order doesn't matter (countdowns).
  assert.deepEqual(span(d('2026-12-25'), d('2026-12-22')), span(d('2026-12-22'), d('2026-12-25')));
});

test('hours and minutes for short spans, across a DST change', () => {
  const s = span(d('2026-12-21T20:15'), new Date(2026, 11, 22, 23, 40, 5));
  assert.deepEqual([s.days, s.hours, s.minutes, s.seconds, s.totalDays], [1, 3, 25, 5, 1]);
  const late = span(d('2026-12-21T20:15'), new Date(2026, 11, 22, 8, 0));
  assert.deepEqual([late.days, late.hours, late.totalDays], [0, 11, 0]);
  // Spring forward in most of Europe: still one calendar day apart.
  assert.equal(calendarDays(d('2026-03-28'), d('2026-03-30')), 2);
});

test('the next milestone is the closest round number, anniversary or first-year month', () => {
  const m = nextMilestone(d('2024-04-01'), d('2026-12-22'))!;
  assert.equal(m.kind, 'days');
  assert.equal(m.n, 1000);
  assert.equal(ymd(m.at), '2026-12-27');
  assert.equal(m.inDays, 5);
  const month = nextMilestone(d('2026-10-31'), d('2026-12-22'))!;
  assert.deepEqual([month.kind, month.n, ymd(month.at)], ['months', 2, '2026-12-31']);
  const year = nextMilestone(d('2010-12-22'), d('2026-12-22'))!;
  assert.deepEqual([year.kind, year.n, year.inDays], ['years', 16, 0]);
  const next = nextMilestone(d('2010-12-20'), d('2026-12-22'))!;
  assert.deepEqual([next.kind, next.n, ymd(next.at)], ['years', 17, '2027-12-20']);
});

const when = (list: { at: Date; kind: string }[]) => list.map((a) => `${a.kind} ${ymd(a.at)} ${String(a.at.getHours()).padStart(2, '0')}:${String(a.at.getMinutes()).padStart(2, '0')}`);

test('a countdown rings before its day, then before the milestones after it', () => {
  assert.deepEqual(when(counterAlerts('2026-03-10', 1, '08:30', d('2026-03-01T12:00'))).slice(0, 2), ['day 2026-03-09 08:30', 'milestone 2026-04-09 08:30']);
  assert.equal(when(counterAlerts('2026-03-10', 0, '09:00', d('2026-03-10T10:00')))[0], 'day 2026-03-10 09:00');
});

test('a counter that runs rings before round days and anniversaries', () => {
  const list = counterAlerts('2025-01-10', 7, '09:00', d('2025-12-20T12:00'));
  assert.deepEqual(when(list)[0], 'milestone 2026-01-03 09:00');
  assert.equal(list[0].milestone!.inDays, 7);
});

test('every day means the coming week; no reminder means none', () => {
  const list = when(counterAlerts('2025-01-10', 'daily', '', d('2026-02-27T12:00')));
  assert.equal(list.length, 8);
  assert.equal(list[2], 'daily 2026-03-01 09:00');
  assert.deepEqual(counterAlerts('2025-01-10', null, '09:00', new Date()), []);
  assert.deepEqual(counterAlerts('', 0, '09:00', new Date()), []);
});
