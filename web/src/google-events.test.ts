import assert from 'node:assert/strict';
import test from 'node:test';
import { isDayOf, keyOf, kindOf, repeatOf, startOf, type GoogleEvent } from './google-events.ts';

// 14 May 2020 was a Thursday.
const event = (rule: string | string[], more: Partial<GoogleEvent> = {}): GoogleEvent =>
  ({ id: 'a', summary: 'X', start: { date: '2020-05-14' }, recurrence: [rule].flat(), ...more });

test('yearly days repeat every year', () => {
  assert.equal(repeatOf(event('RRULE:FREQ=YEARLY')), 'yearly');
  assert.equal(repeatOf(event('RRULE:FREQ=YEARLY;WKST=MO;BYMONTH=5;BYMONTHDAY=14')), 'yearly');
});

test('simple series keep their rhythm', () => {
  assert.equal(repeatOf(event('RRULE:FREQ=DAILY')), 'daily');
  assert.equal(repeatOf(event('RRULE:FREQ=WEEKLY;BYDAY=TH')), 'weekly');
  assert.equal(repeatOf(event('RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR')), 'weekdays');
  assert.equal(repeatOf(event('RRULE:FREQ=MONTHLY;BYMONTHDAY=14')), 'monthly');
});

test('series that no repeat here stands for come in day by day', () => {
  for (const rule of ['RRULE:FREQ=YEARLY;BYDAY=2SU;BYMONTH=5', 'RRULE:FREQ=WEEKLY;INTERVAL=2', 'RRULE:FREQ=WEEKLY;BYDAY=TU,TH',
    'RRULE:FREQ=YEARLY;COUNT=3', 'RRULE:FREQ=DAILY;UNTIL=20270101', 'RRULE:FREQ=MONTHLY;BYDAY=1MO', 'RRULE:FREQ=HOURLY']) assert.equal(repeatOf(event(rule)), null, rule);
  assert.equal(repeatOf(event(['RRULE:FREQ=WEEKLY', 'EXDATE:20260101'])), null);
  assert.equal(repeatOf({ id: 'a', start: { date: '2020-05-14' } }), null);
});

test('what a yearly day is about', () => {
  assert.equal(kindOf(event('', { summary: 'Annemin DOĞUM GÜNÜ' })), 'birthday');
  assert.equal(kindOf(event('', { summary: 'Evlilik yıl dönümü' })), 'anniversary');
  assert.equal(kindOf(event('', { summary: 'X', birthdayProperties: { type: 'anniversary' } })), 'anniversary');
  assert.equal(kindOf(event('', { summary: 'Cumhuriyet Bayramı' })), 'other');
});

test('keys', () => {
  assert.equal(keyOf(event('')), 'google:event:a');
  assert.equal(keyOf(event('', { birthdayProperties: { type: 'birthday', contact: 'people/c1' } })), 'google:people/c1');
  assert.ok(isDayOf('google:event:a_20260514', 'a'));
  assert.ok(!isDayOf('google:event:a', 'a') && !isDayOf('google:event:ab_1', 'a') && !isDayOf(undefined, 'a'));
});

test('whole days stand at nine', () => {
  assert.equal(startOf(event(''))!.getHours(), 9);
  assert.equal(startOf({ id: 'a' }), null);
});
