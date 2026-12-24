import assert from 'node:assert/strict';
import test from 'node:test';
import {
  advance, asSettings, asState, clock, dailyMinutes, DEFAULT_SETTINGS, idleState, pause, progress, remainingMs, reset, skip, start,
} from './focus-timer.ts';

const s = DEFAULT_SETTINGS;
const MIN = 60_000;

test('a started phase ends at a fixed time, whatever happens meanwhile', () => {
  const running = start(idleState(), s, 1000);
  assert.equal(running.endsAt, 1000 + 25 * MIN);
  assert.equal(remainingMs(running, s, 1000 + 10 * MIN), 15 * MIN);
  assert.equal(progress(running, s, 1000 + 5 * MIN), 0.2);
  // A reload reads back the same moment.
  assert.deepEqual(asState(JSON.parse(JSON.stringify(running))), running);
});

test('pause keeps what is left and resume moves the end', () => {
  const running = start(idleState(), s, 0);
  const paused = pause(running, 10 * MIN);
  assert.equal(paused.status, 'paused');
  assert.equal(remainingMs(paused, s, 99 * MIN), 15 * MIN);
  const resumed = start(paused, s, 50 * MIN);
  assert.equal(resumed.endsAt, 65 * MIN);
  assert.equal(resumed.startedAt, 0);
});

test('four focus sessions earn a long break, then the cycle starts over', () => {
  let state = idleState();
  const phases: string[] = [];
  let now = 0;
  for (let i = 0; i < 9; i++) {
    state = start(state, s, now);
    now = state.endsAt!;
    const r = advance(state, s, now);
    assert.equal(r.finished.length, 1);
    phases.push(r.finished[0].phase);
    state = r.state;
  }
  assert.deepEqual(phases, ['focus', 'short', 'focus', 'short', 'focus', 'short', 'focus', 'long', 'focus']);
  assert.equal(state.phase, 'short');
  assert.equal(state.round, 1);
});

test('auto-start chains phases from the exact end time, but not after a long absence', () => {
  const auto = { ...s, autoStart: true };
  const running = start(idleState(), auto, 0);
  const soon = advance(running, auto, 25 * MIN + 2000);
  assert.equal(soon.state.status, 'running');
  assert.equal(soon.state.phase, 'short');
  assert.equal(soon.state.endsAt, 30 * MIN);

  const later = advance(running, auto, 5 * 60 * MIN);
  assert.equal(later.finished.length, 1);
  assert.equal(later.state.status, 'idle');
  assert.equal(later.state.phase, 'short');
});

test('a finished focus session reports its planned minutes', () => {
  const running = start(idleState(), { ...s, focus: 50 }, 0);
  const { finished } = advance(running, s, 51 * MIN);
  assert.deepEqual(finished, [{ phase: 'focus', startedAt: 0, endedAt: 50 * MIN, minutes: 50 }]);
});

test('skip moves on without recording; reset restarts the phase, then the cycle', () => {
  const skipped = skip(start(idleState(), s, 0), s);
  assert.equal(skipped.phase, 'short');
  assert.equal(skipped.status, 'idle');
  const restarted = reset(start(skipped, s, 0));
  assert.equal(restarted.phase, 'short');
  assert.equal(restarted.status, 'idle');
  assert.equal(reset(restarted).phase, 'focus');
  assert.equal(reset(restarted).round, 0);
});

test('damaged stored data falls back to safe values', () => {
  assert.deepEqual(asState('nope'), idleState());
  assert.equal(asState({ status: 'running' }).status, 'idle');
  assert.deepEqual(asSettings({ focus: '40', short: -3, every: 0, sound: false }), { ...s, focus: 40, sound: false });
});

test('clock and daily totals', () => {
  assert.equal(clock(25 * MIN), '25:00');
  assert.equal(clock(61_001), '01:02');
  assert.equal(clock(2 * 60 * MIN), '2:00:00');
  const now = new Date(2026, 11, 22, 15, 0);
  const days = dailyMinutes([
    { started_at: new Date(2026, 11, 22, 9, 0).toISOString(), minutes: 25, kind: 'focus' },
    { started_at: new Date(2026, 11, 22, 10, 0).toISOString(), minutes: 25, kind: 'focus' },
    { started_at: new Date(2026, 11, 16, 23, 30).toISOString(), minutes: 50, kind: 'focus' },
    { started_at: new Date(2026, 11, 15, 10, 0).toISOString(), minutes: 25, kind: 'focus' },
  ], now);
  assert.equal(days.length, 7);
  assert.deepEqual(days.map((d) => d.minutes), [50, 0, 0, 0, 0, 0, 50]);
  assert.equal(days[6].sessions, 2);
});
