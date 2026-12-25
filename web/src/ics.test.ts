import assert from 'node:assert/strict';
import test from 'node:test';
import { calendarFile, foldLine, type CalendarEvent } from './ics.ts';

const event = (e: Partial<CalendarEvent>): CalendarEvent => ({ id: 'a1', title: 'x', start: new Date(2027, 0, 5, 9, 30).toISOString(), wholeDay: false, repeat: 'none', remind: null, ...e });
const lines = (e: Partial<CalendarEvent>) => calendarFile([event(e)], new Date(Date.UTC(2026, 11, 25, 18))).split('\r\n');

test('a timed event', () => {
  const out = lines({ title: 'Diş; kontrol, 1\\2\nnot', remind: 60, minutes: 45 });
  const start = new Date(2027, 0, 5, 9, 30), z = (d: Date) => d.toISOString().replace(/[-:]|\.000/g, '');
  assert.ok(out.includes('SUMMARY:Diş\\; kontrol\\, 1\\\\2\\nnot'));
  assert.ok(out.includes(`DTSTART:${z(start)}`) && out.includes(`DTEND:${z(new Date(start.getTime() + 45 * 60_000))}`));
  assert.ok(out.includes('TRIGGER:-PT60M') && out.includes('DTSTAMP:20261225T180000Z'));
});
test('whole days end on the next one and remind at their own time', () => {
  const out = lines({ wholeDay: true, start: new Date(2027, 0, 31, 9).toISOString(), repeat: 'yearly', remind: 1440 });
  assert.ok(out.includes('DTSTART;VALUE=DATE:20270131') && out.includes('DTEND;VALUE=DATE:20270201') && out.includes('RRULE:FREQ=YEARLY'));
  // Nine in the morning of the day before: fifteen hours before midnight.
  assert.ok(out.includes('TRIGGER:-PT900M'));
  assert.ok(lines({ wholeDay: true, start: new Date(2027, 0, 31, 9).toISOString(), remind: 0 }).includes('TRIGGER:PT540M'));
});
test('repeats', () => {
  assert.ok(lines({ repeat: 'weekdays' }).includes('RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR'));
  assert.ok(lines({ repeat: 'daily' }).includes('DTSTART:20270105T093000'));
  assert.ok(lines({ repeat: 'monthly', start: new Date(2027, 0, 31, 9).toISOString() }).includes('RRULE:FREQ=MONTHLY;BYMONTHDAY=28,29,30,31;BYSETPOS=-1'));
});
test('long lines are folded by bytes and read back the same', () => {
  const line = 'SUMMARY:' + 'şöğüt 🎂 '.repeat(20), folded = foldLine(line);
  assert.ok(folded.split('\r\n').every((l) => Buffer.byteLength(l) <= 75));
  assert.equal(folded.replace(/\r\n /g, ''), line);
});
