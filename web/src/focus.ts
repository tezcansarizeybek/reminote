// Focus timer (Pomodoro): focus, short break, and a long break after every few sessions.
// The timer lives here for the whole app, so the header pill, the tray and the page title
// follow it on every screen; finished focus sessions are kept in the private `focus` collection.

import './focus.css';
import pauseSvg from 'lucide-static/icons/pause.svg?raw';
import skipSvg from 'lucide-static/icons/skip-forward.svg?raw';
import resetSvg from 'lucide-static/icons/rotate-ccw.svg?raw';
import { desktop } from './desktop';
import {
  advance, asSettings, asState, clock, dailyMinutes, dayKey, pause, progress, remainingMs, reset, skip, start,
  type Finished, type LinkedTask, type Phase, type TimerSettings, type TimerState,
} from './focus-timer';
import { isTask } from './folders';
import { locale, t } from './i18n';
import { icons } from './icons';
import { exactAlarms, isNative, nativeNotificationState, requestNativeNotifications } from './native';
import type { Plan } from './planning';
import { bindRecordMenu, deleteAction, recordMenuButton, type MenuAction } from './record-menu';
import { enableNotifications, notificationsAllowed, notificationsAsk } from './reminders';
import { routes } from './routes';
import { activeCipher, currentUid, draft, save, snapshot, watch, type Doc, type NoteDoc } from './sync';
import { duration } from './tasks';
import { esc, fmtDate, toast } from './ui';

export type { LinkedTask } from './focus-timer';

export type FocusRecord = Doc & {
  started_at: string;
  minutes: number;
  kind: 'focus';
  task_id?: string;
  task_coll?: 'notes' | 'plans';
  task_title?: string;
};

const svg = (raw: string) => raw.replace('<svg', '<svg aria-hidden="true" focusable="false"');
const ui = { pause: svg(pauseSvg), skip: svg(skipSvg), reset: svg(resetSvg) };

const STATE_KEY = 'reminote.focus.state';
const SETTINGS_KEY = 'reminote.focus.settings';
const PENDING_KEY = 'reminote.focus.pending';
const RANG_KEY = 'reminote.focus.rang';
/** An end noticed later than this (the app was closed) is recorded, but not announced. */
const ANNOUNCE_MS = 5 * 60_000;
/** The phone's alarm for the end of the running phase. It also carries extra.focus, so reminder syncing can tell it from its own. */
const NATIVE_ID = 0x0f0c05;

const read = (key: string): unknown => {
  try {
    return JSON.parse(localStorage.getItem(key) ?? 'null');
  } catch {
    return null;
  }
};
const write = (key: string, value: unknown) => {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch { /* Storage full or blocked: the timer still runs for this session. */ }
};

let settings: TimerSettings = asSettings(read(SETTINGS_KEY));
let state: TimerState = asState(read(STATE_KEY));
const listeners = new Set<() => void>();
// In the desktop app the quick-add and Today windows only show the timer; the main window rings and records.
const leader = !desktop || desktop.kind === 'main';

export const focusState = () => state;
export const focusSettings = () => settings;

export const phaseLabel = (p: Phase) =>
  ({ focus: t('focus.phase_focus'), short: t('focus.phase_short'), long: t('focus.phase_long') })[p];

function onFocusChange(cb: () => void) {
  listeners.add(cb);
  return () => void listeners.delete(cb);
}

function commit(next: TimerState) {
  const before = state;
  state = next;
  write(STATE_KEY, state);
  if (before.status !== state.status || before.endsAt !== state.endsAt || before.phase !== state.phase) void syncNativeAlarm();
  changed();
}

function changed() {
  runTicker();
  paintChrome();
  listeners.forEach((cb) => cb());
}

export function setFocusSettings(next: Partial<TimerSettings>) {
  settings = asSettings({ ...settings, ...next });
  write(SETTINGS_KEY, settings);
  changed();
}

// Ticking

let ticker = 0;
function runTicker() {
  const want = state.status === 'running';
  if (want && !ticker) ticker = window.setInterval(tick, 1000);
  if (!want && ticker) {
    clearInterval(ticker);
    ticker = 0;
  }
}

function tick() {
  if (state.status === 'running' && state.endsAt! <= Date.now()) {
    if (!leader) return changed();
    const { state: next, finished } = advance(state, settings, Date.now());
    commit(next);
    finished.filter((f) => f.phase === 'focus').forEach(record);
    const last = finished.at(-1);
    if (last) announce(last, next);
  } else {
    changed();
  }
  void flushPending();
}

// Records

type Pending = Pick<FocusRecord, 'id' | 'started_at' | 'minutes' | 'kind' | 'task_id' | 'task_coll' | 'task_title'>;

function record(f: Finished) {
  const task = state.task;
  // The id comes from the start time, so a second window or tab saving the same session overwrites instead of duplicating.
  const item: Pending = {
    id: `focus-${f.startedAt}`, started_at: new Date(f.startedAt).toISOString(), minutes: f.minutes, kind: 'focus',
    ...(task ? { task_id: task.id, task_coll: task.coll, task_title: task.title } : {}),
  };
  const pending = (read(PENDING_KEY) as Pending[] | null) ?? [];
  if (!pending.some((p) => p.id === item.id)) write(PENDING_KEY, [...pending, item].slice(-200));
  void flushPending();
}

let flushing = false;
/** Saves finished sessions once the account is open; until then they wait on this device. */
async function flushPending() {
  if (flushing || !currentUid() || !activeCipher()) return;
  const pending = (read(PENDING_KEY) as Pending[] | null) ?? [];
  if (!pending.length) return;
  flushing = true;
  try {
    for (const p of pending) {
      await save('focus', draft<FocusRecord>('focus', { ...p, _space: null }));
      const left = ((read(PENDING_KEY) as Pending[] | null) ?? []).filter((x) => x.id !== p.id);
      write(PENDING_KEY, left);
    }
  } catch (e) {
    console.warn('Focus sessions', e);
  } finally {
    flushing = false;
  }
}

// Announcing the end of a phase

let audio: AudioContext | null = null;
/** Browsers let sound play only after a tap; the start button calls this so the chime can ring later. */
export function primeAudio() {
  try {
    audio ??= new AudioContext();
    if (audio.state === 'suspended') void audio.resume();
  } catch { /* No Web Audio here: the end stays silent. */ }
}

export function chime() {
  primeAudio();
  if (!audio) return;
  const at = audio.currentTime + 0.05;
  [659.25, 880, 1318.5].forEach((freq, i) => {
    const osc = audio!.createOscillator();
    const gain = audio!.createGain();
    osc.type = 'sine';
    osc.frequency.value = freq;
    const start = at + i * 0.18;
    gain.gain.setValueAtTime(0.0001, start);
    gain.gain.exponentialRampToValueAtTime(0.25, start + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, start + 1.1);
    osc.connect(gain).connect(audio!.destination);
    osc.start(start);
    osc.stop(start + 1.2);
  });
}

const endMessage = (f: Finished, next: TimerState) => ({
  title: f.phase === 'focus' ? t('focus.focus_done') : t('focus.break_done'),
  body: next.status === 'running'
    ? t('focus.next_started', { p0: phaseLabel(next.phase) })
    : t('focus.next_up', { p0: phaseLabel(next.phase) }),
});

function announce(f: Finished, next: TimerState) {
  if (Date.now() - f.endedAt > ANNOUNCE_MS) return;
  // Several tabs may notice the same end; only the first one rings.
  if (Number(read(RANG_KEY)) >= f.endedAt) return;
  write(RANG_KEY, f.endedAt);
  if (settings.sound) chime();
  const { title, body } = endMessage(f, next);
  const away = document.visibilityState !== 'visible' || !document.hasFocus();
  // On the phone the alarm set at the start already shows the notification.
  if (away && !isNative() && notificationsAllowed()) {
    try {
      const n = new Notification(title, { body, tag: 'reminote-focus', icon: '/icon.png' });
      n.onclick = () => {
        window.focus();
        void desktop?.show('#/focus');
        location.hash = '#/focus';
        n.close();
      };
    } catch { /* Notifications only through a service worker here: the toast below still shows. */ }
  }
  toast(`${title} · ${body}`);
}

let nativeQueue: Promise<unknown> = Promise.resolve();
/** The phone rings at the end of the running phase even while Reminote is in the background. */
function syncNativeAlarm() {
  if (!isNative() || !leader) return;
  const s = state;
  nativeQueue = nativeQueue.then(async () => {
    const { LocalNotifications } = await import('@capacitor/local-notifications');
    await LocalNotifications.cancel({ notifications: [{ id: NATIVE_ID }] }).catch(() => {});
    if (s.status !== 'running' || s.endsAt! <= Date.now()) return;
    if ((await LocalNotifications.checkPermissions()).display !== 'granted') return;
    const done = { phase: s.phase, startedAt: s.startedAt ?? 0, endedAt: s.endsAt!, minutes: 0 };
    const next = skip(s, settings);
    const { title, body } = endMessage(done, { ...next, status: settings.autoStart ? 'running' : 'idle' });
    await LocalNotifications.schedule({
      notifications: [{
        id: NATIVE_ID, title, body, isExactNotification: await exactAlarms(),
        schedule: { at: new Date(s.endsAt!), allowWhileIdle: true },
        extra: { href: '#/focus', focus: true },
        smallIcon: 'ic_stat_reminote',
      }],
    });
  }).catch((e) => console.warn('Focus alarm', e));
}

async function askNativePermission() {
  if (!isNative()) return;
  if ((await nativeNotificationState().catch(() => 'denied')) === 'prompt') await requestNativeNotifications().catch(() => false);
  void syncNativeAlarm();
}

// Controls

export function startFocus() {
  primeAudio();
  commit(start(state, settings, Date.now()));
  void askNativePermission();
}
export const pauseFocus = () => commit(pause(state, Date.now()));
export const skipFocus = () => commit(skip(state, settings));
export const resetFocus = () => commit(reset(state));
export const toggleFocus = () => (state.status === 'running' ? pauseFocus() : startFocus());

export function linkFocusTask(task: LinkedTask | null) {
  commit({ ...state, task });
}

/** "Focus on this": links the task, starts a focus session if nothing runs, and opens the timer. */
export function focusOn(task: LinkedTask) {
  const linked = { ...state, task };
  if (linked.status === 'idle' && linked.phase === 'focus') {
    primeAudio();
    commit(start(linked, settings, Date.now()));
    void askNativePermission();
  } else {
    commit(linked);
  }
  location.hash = '#/focus';
}

/** The "Focus" entry of a task's or card's menu. */
export const focusAction = (task: LinkedTask): MenuAction =>
  ({ label: t('focus.action'), icon: icons.timer, hint: 'F', run: () => focusOn(task) });

// Title bar, tray and header pill

let baseTitle: string | null = null;
let lastDesktopText: string | null | undefined;

/** "12:34 · Focus", or null when idle. */
export function focusStatusText(now = Date.now()) {
  if (state.status === 'idle') return null;
  const time = clock(remainingMs(state, settings, now));
  return state.status === 'paused' ? `⏸ ${time} · ${phaseLabel(state.phase)}` : `${time} · ${phaseLabel(state.phase)}`;
}

function paintChrome() {
  const text = focusStatusText();
  if (text) {
    baseTitle ??= document.title;
    document.title = `${text} – ${baseTitle}`;
  } else if (baseTitle !== null) {
    document.title = baseTitle;
    baseTitle = null;
  }
  if (leader && desktop?.setFocusStatus && text !== lastDesktopText) {
    lastDesktopText = text;
    void desktop.setFocusStatus(text).catch(() => {});
  }
}

/** A small header link that shows the running countdown and opens the timer. */
export function mountFocusPill(host: HTMLElement): () => void {
  const pill = document.createElement('a');
  pill.className = 'focus-pill';
  pill.href = '#/focus';
  host.append(pill);
  const paint = () => {
    const idle = state.status === 'idle';
    pill.hidden = idle;
    if (idle) return;
    const time = clock(remainingMs(state, settings, Date.now()));
    pill.className = `focus-pill phase-${state.phase}${state.status === 'paused' ? ' paused' : ''}`;
    pill.innerHTML = `${state.status === 'paused' ? ui.pause : icons.timer}<span>${esc(time)}</span>`;
    pill.title = t('focus.pill_label', { p0: `${phaseLabel(state.phase)} ${time}` });
    pill.setAttribute('aria-label', pill.title);
  };
  paint();
  const off = onFocusChange(paint);
  return () => {
    off();
    pill.remove();
  };
}

// Another tab or window started, paused or finished the timer.
window.addEventListener('storage', (e) => {
  if (e.key === STATE_KEY) state = asState(read(STATE_KEY));
  else if (e.key === SETTINGS_KEY) settings = asSettings(read(SETTINGS_KEY));
  else return;
  changed();
});
// Timers slow down in the background; catch up as soon as the page is looked at again.
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible') tick();
});
tick();

// The focus screen

const RING_R = 92;
const RING_C = 2 * Math.PI * RING_R;

type TaskChoice = LinkedTask & { label: string };

function openTasks(): TaskChoice[] {
  const notes = snapshot<NoteDoc>('notes').filter((n) => isTask(n) && !n.is_done);
  const plans = snapshot<Plan>('plans');
  const boards = new Map(plans.filter((p) => p.type === 'board').map((b) => [b.id, b.title]));
  const titled = (s: string) => s.trim() || t('notes.gorev');
  return [
    ...notes.map((n) => ({ id: n.id, coll: 'notes' as const, title: titled(n.title), label: titled(n.title) })),
    ...plans.filter((p) => p.type === 'card' && !p.done).map((c) => {
      const board = boards.get(c.board_id ?? '');
      return { id: c.id, coll: 'plans' as const, title: titled(c.title), label: board ? `${titled(c.title)} — ${board}` : titled(c.title) };
    }),
  ];
}

function chart(days: ReturnType<typeof dailyMinutes>) {
  const W = 300, H = 140, top = 18, base = 112, slot = W / days.length, bar = Math.min(26, slot - 12);
  const max = Math.max(30, ...days.map((d) => d.minutes));
  const today = dayKey(new Date());
  const bars = days.map((d, i) => {
    const h = d.minutes ? Math.max(3, ((base - top) * d.minutes) / max) : 0;
    const x = i * slot + (slot - bar) / 2;
    const weekday = d.date.toLocaleDateString(locale(), { weekday: 'short' });
    const label = `${fmtDate(d.date.toISOString(), false)}: ${duration(d.minutes)}`;
    return `<g class="${d.day === today ? 'today' : ''}"><title>${esc(label)}</title>
      <rect class="track" x="${x}" y="${top}" width="${bar}" height="${base - top}" rx="6"></rect>
      ${h ? `<rect class="bar" x="${x}" y="${base - h}" width="${bar}" height="${h}" rx="6"></rect>` : ''}
      ${d.minutes ? `<text class="value" x="${x + bar / 2}" y="${base - h - 5}">${d.minutes}</text>` : ''}
      <text class="day" x="${x + bar / 2}" y="${H - 8}">${esc(weekday)}</text></g>`;
  }).join('');
  const total = days.reduce((sum, d) => sum + d.minutes, 0);
  return `<svg class="focus-chart" viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(`${t('focus.last_7_days')}: ${duration(total)}`)}">${bars}</svg>`;
}

routes['focus'] = (host) => {
  let records: FocusRecord[] = [];
  let choices: TaskChoice[] = openTasks();

  host.innerHTML = `
    <div class="page-head"><h2 class="module-heading">${icons.timer} ${esc(t('nav.odak'))}</h2></div>
    <div class="focus-layout">
      <section class="focus-timer-card" aria-label="${esc(t('nav.odak'))}">
        <div class="focus-phases seg" role="group" aria-label="${esc(t('focus.phase'))}">
          ${(['focus', 'short', 'long'] as Phase[]).map((p) => `<span data-phase="${p}">${esc(phaseLabel(p))}</span>`).join('')}
        </div>
        <div class="focus-ring" id="ring">
          <svg viewBox="0 0 200 200" aria-hidden="true">
            <circle class="ring-track" cx="100" cy="100" r="${RING_R}"></circle>
            <circle class="ring-bar" id="ringBar" cx="100" cy="100" r="${RING_R}" stroke-dasharray="${RING_C}" stroke-dashoffset="${RING_C}"></circle>
          </svg>
          <div class="ring-center">
            <div class="ring-time" id="time" role="timer" aria-live="off"></div>
            <div class="ring-sub" id="sub"></div>
          </div>
        </div>
        <div class="focus-dots" id="dots" role="img"></div>
        <div class="focus-controls">
          <button type="button" class="icon-btn round" id="reset" title="${esc(t('focus.reset'))}" aria-label="${esc(t('focus.reset'))}">${ui.reset}</button>
          <button type="button" class="btn primary focus-main" id="main"></button>
          <button type="button" class="icon-btn round" id="skip" title="${esc(t('focus.skip'))}" aria-label="${esc(t('focus.skip'))}">${ui.skip}</button>
        </div>
        <label class="field focus-task">${esc(t('focus.task'))}
          <select id="task"></select>
        </label>
      </section>
      <div class="focus-side">
        <div class="stats focus-stats" id="stats"></div>
        <section class="focus-panel">
          <h3 class="section-title">${esc(t('focus.last_7_days'))}</h3>
          <div id="chart"></div>
        </section>
        <section class="focus-panel">
          <h3 class="section-title">${esc(t('focus.recent'))}</h3>
          <ul class="focus-recent" id="recent"></ul>
        </section>
        <details class="focus-panel focus-settings">
          <summary>${icons.settings}<span>${esc(t('focus.settings'))}</span></summary>
          <form id="settings" class="focus-settings-form">
            <label class="field">${esc(t('focus.focus_minutes'))}<input type="number" name="focus" min="1" max="180" inputmode="numeric"></label>
            <label class="field">${esc(t('focus.short_minutes'))}<input type="number" name="short" min="1" max="60" inputmode="numeric"></label>
            <label class="field">${esc(t('focus.long_minutes'))}<input type="number" name="long" min="1" max="120" inputmode="numeric"></label>
            <label class="field">${esc(t('focus.long_every'))}<input type="number" name="every" min="1" max="12" inputmode="numeric"></label>
            <label class="check-row"><input type="checkbox" name="autoStart"> ${esc(t('focus.auto_start'))}</label>
            <label class="check-row"><input type="checkbox" name="sound"> ${esc(t('focus.sound'))}</label>
            ${notificationsAsk() ? `<button type="button" class="btn" id="allow">${icons.bell} ${esc(t('tasks.bildirimleri_ac'))}</button>` : ''}
          </form>
        </details>
      </div>
    </div>`;

  const $ = <T extends HTMLElement>(sel: string) => host.querySelector<T>(sel)!;
  const ringBar = $<HTMLElement>('#ringBar');
  const main = $<HTMLButtonElement>('#main');
  const taskSelect = $<HTMLSelectElement>('#task');
  const form = $<HTMLFormElement>('#settings');

  let lastKey = '';
  function paint() {
    const now = Date.now();
    const remaining = remainingMs(state, settings, now);
    $('#time').textContent = clock(remaining);
    ringBar.setAttribute('stroke-dashoffset', String(RING_C * (1 - progress(state, settings, now))));
    // The rest only changes with the state, not every second.
    const key = JSON.stringify([state.phase, state.status, state.round, state.endsAt, state.task?.id, settings]);
    if (key === lastKey) return;
    lastKey = key;
    $('#ring').className = `focus-ring phase-${state.phase} ${state.status}`;
    host.querySelectorAll<HTMLElement>('.focus-phases [data-phase]').forEach((el) =>
      el.classList.toggle('on', el.dataset.phase === state.phase));
    $('#sub').textContent = state.status === 'running'
      ? t('focus.ends_at', { p0: new Date(state.endsAt!).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' }) })
      : state.status === 'paused' ? t('focus.paused') : phaseLabel(state.phase);
    main.innerHTML = state.status === 'running'
      ? `${ui.pause}<span>${esc(t('focus.pause'))}</span>`
      : `${icons.play}<span>${esc(state.status === 'paused' ? t('focus.resume') : t('focus.start'))}</span>`;
    const filled = Math.min(state.round, settings.every);
    $('#dots').innerHTML = Array.from({ length: settings.every }, (_, i) =>
      `<span class="${i < filled ? 'done' : i === filled && state.phase === 'focus' && state.status !== 'idle' ? 'now' : ''}"></span>`).join('');
    $('#dots').setAttribute('aria-label', t('focus.cycle', { p0: filled, p1: settings.every }));
    paintTasks();
  }

  function paintTasks() {
    const linked = state.task;
    const list = linked && !choices.some((c) => c.coll === linked.coll && c.id === linked.id)
      ? [{ ...linked, label: linked.title }, ...choices] : choices;
    const group = (coll: 'notes' | 'plans', label: string) => {
      const items = list.filter((c) => c.coll === coll);
      return items.length
        ? `<optgroup label="${esc(label)}">${items.map((c) => `<option value="${coll}:${esc(c.id)}">${esc(c.label)}</option>`).join('')}</optgroup>`
        : '';
    };
    taskSelect.innerHTML = `<option value="">${esc(t('focus.no_task'))}</option>${group('notes', t('focus.todos'))}${group('plans', t('focus.cards'))}`;
    taskSelect.value = linked ? `${linked.coll}:${linked.id}` : '';
  }

  function paintStats() {
    const days = dailyMinutes(records, new Date());
    const today = days.at(-1)!;
    const week = days.reduce((sum, d) => sum + d.minutes, 0);
    $('#stats').innerHTML = `
      <div class="stat"><div class="k">${esc(t('focus.today'))}</div><div class="v">${esc(duration(today.minutes))}</div></div>
      <div class="stat"><div class="k">${esc(t('focus.sessions_today'))}</div><div class="v">${today.sessions}</div></div>
      <div class="stat"><div class="k">${esc(t('focus.last_7_days'))}</div><div class="v">${esc(duration(week))}</div></div>`;
    $('#chart').innerHTML = chart(days);
    const recent = [...records].sort((a, b) => String(b.started_at).localeCompare(String(a.started_at))).slice(0, 12);
    $('#recent').innerHTML = recent.length
      ? recent.map((r) => `<li data-id="${esc(r.id)}" tabindex="0">
          <span class="when">${esc(fmtDate(r.started_at))}</span>
          <span class="what">${esc(r.task_title || t('focus.phase_focus'))}</span>
          <span class="mins">${esc(duration(Number(r.minutes) || 0))}</span>${recordMenuButton()}</li>`).join('')
      : `<li class="none">${esc(t('focus.no_sessions'))}</li>`;
  }

  function paintSettings() {
    for (const name of ['focus', 'short', 'long', 'every'] as const) {
      const input = form.elements.namedItem(name) as HTMLInputElement;
      if (document.activeElement !== input) input.value = String(settings[name]);
    }
    (form.elements.namedItem('autoStart') as HTMLInputElement).checked = settings.autoStart;
    (form.elements.namedItem('sound') as HTMLInputElement).checked = settings.sound;
  }

  main.addEventListener('click', toggleFocus);
  $('#skip').addEventListener('click', skipFocus);
  $('#reset').addEventListener('click', resetFocus);
  taskSelect.addEventListener('change', () => {
    const [coll, ...rest] = taskSelect.value.split(':');
    const id = rest.join(':');
    const choice = choices.find((c) => c.coll === coll && c.id === id) ?? (state.task?.id === id ? state.task : null);
    linkFocusTask(choice ? { id: choice.id, coll: choice.coll, title: choice.title } : null);
  });
  form.addEventListener('change', (e) => {
    const input = e.target as HTMLInputElement;
    if (input.type === 'checkbox') setFocusSettings({ [input.name]: input.checked });
    else if (input.value !== '') setFocusSettings({ [input.name]: Number(input.value) });
    paintSettings();
  });
  host.querySelector('#allow')?.addEventListener('click', async (e) => {
    if (await enableNotifications()) (e.target as HTMLElement).closest('button')?.remove();
  });
  bindRecordMenu<FocusRecord>($('#recent'), 'focus', (id) => records.find((r) => r.id === id), () => {},
    (r) => [deleteAction('focus', r)]);

  const onKey = (e: KeyboardEvent) => {
    if (e.key !== ' ' || e.ctrlKey || e.metaKey || e.altKey || document.querySelector('dialog[open]')) return;
    if ((e.target as Element).closest('input, select, textarea, button, a, summary, [contenteditable], [data-id]')) return;
    e.preventDefault();
    toggleFocus();
  };
  document.addEventListener('keydown', onKey);

  const refreshTasks = () => {
    choices = openTasks();
    paintTasks();
  };
  const stops = [
    onFocusChange(paint),
    watch<FocusRecord>('focus', (docs) => {
      records = docs.filter((d) => d.kind === 'focus' || d.kind === undefined);
      paintStats();
    }),
    watch<NoteDoc>('notes', refreshTasks),
    watch<Plan>('plans', refreshTasks),
  ];
  paint();
  paintStats();
  paintSettings();
  void flushPending();

  return {
    stop: () => {
      stops.forEach((s) => s());
      document.removeEventListener('keydown', onKey);
    },
  };
};
