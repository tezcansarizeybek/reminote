// The focus timer as plain data: phases end at a wall-clock time instead of counting
// down, so a reload, a sleeping laptop or a closed app still lands on the right moment.

import { calculate } from './core.ts';

export type Phase = 'focus' | 'short' | 'long';
export type Status = 'idle' | 'running' | 'paused';
export type LinkedTask = { id: string; coll: 'notes' | 'plans'; title: string };

export type TimerSettings = {
  /** Minutes of each phase. */
  focus: number;
  short: number;
  long: number;
  /** Focus sessions before a long break. */
  every: number;
  autoStart: boolean;
  sound: boolean;
};

export type TimerState = {
  phase: Phase;
  status: Status;
  /** Focus sessions finished since the last long break. */
  round: number;
  /** Running: when the phase ends (ms since epoch). */
  endsAt: number | null;
  /** Paused: what was left (ms). */
  left: number | null;
  /** Length of the phase in progress (ms); settings changed meanwhile do not move it. */
  total: number | null;
  /** When the phase in progress was first started. */
  startedAt: number | null;
  task: LinkedTask | null;
};

/** A phase that ran to its end. */
export type Finished = { phase: Phase; startedAt: number; endedAt: number; minutes: number };

export const DEFAULT_SETTINGS: TimerSettings = { focus: 25, short: 5, long: 15, every: 4, autoStart: false, sound: true };

export const idleState = (task: LinkedTask | null = null): TimerState =>
  ({ phase: 'focus', status: 'idle', round: 0, endsAt: null, left: null, total: null, startedAt: null, task });

const clampMinutes = (v: unknown, fallback: number, max: number) => {
  const n = Math.round(Number(v));
  return Number.isFinite(n) && n >= 1 ? Math.min(n, max) : fallback;
};

export function asSettings(v: unknown): TimerSettings {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<Record<keyof TimerSettings, unknown>>;
  return {
    focus: clampMinutes(o.focus, DEFAULT_SETTINGS.focus, 180),
    short: clampMinutes(o.short, DEFAULT_SETTINGS.short, 60),
    long: clampMinutes(o.long, DEFAULT_SETTINGS.long, 120),
    every: clampMinutes(o.every, DEFAULT_SETTINGS.every, 12),
    autoStart: typeof o.autoStart === 'boolean' ? o.autoStart : DEFAULT_SETTINGS.autoStart,
    sound: typeof o.sound === 'boolean' ? o.sound : DEFAULT_SETTINGS.sound,
  };
}

const PHASES: Phase[] = ['focus', 'short', 'long'];
const STATUSES: Status[] = ['idle', 'running', 'paused'];
const num = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) ? v : null);

/** A stored state, or a fresh one when it is missing or damaged. */
export function asState(v: unknown): TimerState {
  if (!v || typeof v !== 'object') return idleState();
  const o = v as Record<string, unknown>;
  const phase = PHASES.includes(o.phase as Phase) ? (o.phase as Phase) : 'focus';
  let status = STATUSES.includes(o.status as Status) ? (o.status as Status) : 'idle';
  const endsAt = num(o.endsAt);
  const left = num(o.left);
  if ((status === 'running' && endsAt === null) || (status === 'paused' && left === null)) status = 'idle';
  const t = o.task as Record<string, unknown> | null;
  const task = t && typeof t.id === 'string' && (t.coll === 'notes' || t.coll === 'plans')
    ? { id: t.id, coll: t.coll, title: typeof t.title === 'string' ? t.title : '' } as LinkedTask
    : null;
  return {
    phase, status, task,
    round: Math.max(0, Math.floor(num(o.round) ?? 0)),
    endsAt: status === 'running' ? endsAt : null,
    left: status === 'paused' ? left : null,
    total: status === 'idle' ? null : num(o.total),
    startedAt: status === 'idle' ? null : num(o.startedAt),
  };
}

export const phaseMs = (s: TimerSettings, phase: Phase) => s[phase] * 60_000;

/** The length of the current phase: fixed once started, else from the settings. */
export const totalMs = (state: TimerState, s: TimerSettings) =>
  state.status !== 'idle' && state.total ? state.total : phaseMs(s, state.phase);

export function remainingMs(state: TimerState, s: TimerSettings, now: number) {
  if (state.status === 'running') return Math.max(0, state.endsAt! - now);
  if (state.status === 'paused') return Math.max(0, state.left!);
  return phaseMs(s, state.phase);
}

/** 0 at the start of a phase, 1 at its end. */
export const progress = (state: TimerState, s: TimerSettings, now: number) => {
  const total = totalMs(state, s);
  return total > 0 ? Math.min(1, Math.max(0, (total - remainingMs(state, s, now)) / total)) : 0;
};

export function start(state: TimerState, s: TimerSettings, now: number): TimerState {
  if (state.status === 'running') return state;
  if (state.status === 'paused') return { ...state, status: 'running', endsAt: now + state.left!, left: null };
  const total = phaseMs(s, state.phase);
  return { ...state, status: 'running', endsAt: now + total, left: null, total, startedAt: now };
}

export function pause(state: TimerState, now: number): TimerState {
  if (state.status !== 'running') return state;
  return { ...state, status: 'paused', left: Math.max(0, state.endsAt! - now), endsAt: null };
}

/** Restarts the current phase; when nothing is in progress, the whole cycle starts over. */
export function reset(state: TimerState): TimerState {
  if (state.status === 'idle') return { ...idleState(state.task) };
  return { ...state, status: 'idle', endsAt: null, left: null, total: null, startedAt: null };
}

/** Leaves the current phase early; skipped phases are not recorded. */
export function skip(state: TimerState, s: TimerSettings): TimerState {
  let phase: Phase;
  let round = state.round;
  if (state.phase === 'focus') {
    round += 1;
    phase = round >= s.every ? 'long' : 'short';
  } else {
    if (state.phase === 'long') round = 0;
    phase = 'focus';
  }
  return { ...state, phase, round, status: 'idle', endsAt: null, left: null, total: null, startedAt: null };
}

/**
 * Brings a running timer up to `now`: a phase whose end has passed is finished and the next
 * one follows, started from the exact moment the last one ended if auto-start is on.
 */
export function advance(state: TimerState, s: TimerSettings, now: number): { state: TimerState; finished: Finished[] } {
  // Asked every tick; most of the time nothing has ended.
  if (state.status !== 'running' || state.endsAt! > now) return { state, finished: [] };
  return calculate('advance', { state, settings: s, now });
}

/** "mm:ss", or "h:mm:ss" past an hour; a started second counts as a whole one. */
export function clock(ms: number) {
  const total = Math.max(0, Math.ceil(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const sec = total % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  return h ? `${h}:${pad(m)}:${pad(sec)}` : `${pad(m)}:${pad(sec)}`;
}

/** Local calendar day of a moment, as YYYY-MM-DD. */
export const dayKey = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

export type SessionLike = { started_at?: unknown; minutes?: unknown; kind?: unknown };

/** Focus minutes per day for the `days` days ending today, oldest first. */
export function dailyMinutes(records: SessionLike[], now: Date, days = 7) {
  const out: { day: string; date: Date; minutes: number; sessions: number }[] = [];
  const index = new Map<string, number>();
  for (let i = days - 1; i >= 0; i--) {
    const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() - i);
    index.set(dayKey(date), out.length);
    out.push({ day: dayKey(date), date, minutes: 0, sessions: 0 });
  }
  for (const r of records) {
    if (r.kind !== undefined && r.kind !== 'focus') continue;
    const at = typeof r.started_at === 'string' ? new Date(r.started_at) : null;
    const minutes = Number(r.minutes);
    if (!at || !Number.isFinite(at.getTime()) || !Number.isFinite(minutes)) continue;
    const i = index.get(dayKey(at));
    if (i === undefined) continue;
    out[i].minutes += minutes;
    out[i].sessions += 1;
  }
  return out;
}
