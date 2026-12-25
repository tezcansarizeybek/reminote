// Automatic reminders while Reminote is open: to-dos at their reminder time,
// planning cards (mine, or on my private boards) before their due time, and a
// note when someone gives me a card. Shown as system notifications when
// allowed, else as a toast.

import { myMentions, writerName } from './comments';
import { habitReminders } from './habits';
import { isNative, requestNativeNotifications, syncNativeReminders } from './native';
import { t } from './i18n';
import type { Plan } from './planning';
import { currentUid, currentUid as myUid, watch, type NoteDoc } from './sync';
import { asRemind, assigneesOf, isAssigned } from './tasks';
import { fmtDate, toast } from './ui';

type Due = { key: string; at: number; title: string; body: string; href: string };

/** Reminders missed while the app was closed still show if they are this recent. */
const CATCH_UP_MS = 12 * 3600_000;
/** Timers are set only this far ahead; the hourly pass sets the rest. */
const HORIZON_MS = 24 * 3600_000;

let notes: NoteDoc[] = [];
let plans: Plan[] = [];
let timers = new Map<string, number>();
let stops: (() => void)[] = [];
let uid: string | null = null;
let fired = new Set<string>();
let seenAssigned: Set<string> | null = null;
let toldMentions: Set<string> | null = null;

const store = (name: string) => `reminote.${name}.${uid}`;
const load = (name: string) => {
  try {
    return new Set<string>(JSON.parse(localStorage.getItem(store(name)) ?? '[]'));
  } catch {
    return new Set<string>();
  }
};
const keep = (name: string, set: Set<string>) => localStorage.setItem(store(name), JSON.stringify([...set].slice(-500)));

export const notificationsSupported = () => !isNative() && typeof window !== 'undefined' && 'Notification' in window;
export const notificationsAllowed = () => notificationsSupported() && Notification.permission === 'granted';
export const notificationsAsk = () => notificationsSupported() && Notification.permission === 'default';

export async function enableNotifications() {
  if (!notificationsSupported()) return false;
  const answer = await Notification.requestPermission();
  if (answer === 'granted') toast(t('tasks.bildirimler_acildi'));
  return answer === 'granted';
}

function show(title: string, body: string, href: string, tag: string) {
  if (notificationsAllowed()) {
    try {
      const n = new Notification(title, { body, tag, icon: '/icon.png' });
      n.onclick = () => {
        window.focus();
        // The desktop app's window may be hidden in the tray.
        (globalThis as { reminoteDesktop?: { show(hash?: string): void } }).reminoteDesktop?.show(href);
        location.hash = href;
        n.close();
      };
      if (document.visibilityState === 'visible') toast(`${title} · ${body}`);
      return;
    } catch {
      // Some mobile browsers only notify through a service worker: fall back to a toast.
    }
  }
  toast(`🔔 ${title}${body ? ` · ${body}` : ''}`);
}

function dueItems(): Due[] {
  const me = myUid();
  const out: Due[] = [];
  for (const n of notes) {
    if (n.kind !== 'todo' || n.is_done || !n.due_at) continue;
    const at = Date.parse(n.due_at) - (asRemind(n.remind, 0) ?? 0) * 60000;
    if (asRemind(n.remind, 0) === null || !Number.isFinite(at)) continue;
    out.push({ key: `n:${n.id}@${at}`, at, title: n.title || t('notes.gorev'), body: fmtDate(n.due_at), href: '#/agenda' });
  }
  const boards = new Map(plans.filter((p) => p.type === 'board').map((b) => [b.id, b]));
  for (const c of plans) {
    if (c.type !== 'card' || c.done || !c.due_at) continue;
    const mine = assigneesOf(c).length ? isAssigned(c, me) : !c._space;
    const remind = asRemind(c.remind, 0);
    if (!mine || remind === null) continue;
    const at = Date.parse(c.due_at) - remind * 60000;
    if (!Number.isFinite(at)) continue;
    const board = boards.get(c.board_id ?? '');
    out.push({
      key: `c:${c.id}@${at}`, at, title: c.title,
      body: `${board ? `${board.title} · ` : ''}${fmtDate(c.due_at)}`,
      href: `#/planning/${c.board_id}`,
    });
  }
  for (const h of habitReminders()) out.push({ key: h.id, at: h.at.getTime(), title: h.title, body: t('habits.hatirlatma'), href: '#/habits' });
  return out;
}

let nativeTimer = 0;

function schedule() {
  if (!uid) return;
  // On the phone the system keeps the alarms, so they ring with the app closed.
  if (isNative()) {
    clearTimeout(nativeTimer);
    nativeTimer = window.setTimeout(() => void syncNativeReminders(dueItems().filter((d) => !fired.has(d.key))).catch((e) => console.warn('Reminders', e)), 800);
  }
  const now = Date.now();
  const wanted = new Set<string>();
  for (const d of dueItems()) {
    if (fired.has(d.key) || d.at < now - CATCH_UP_MS || d.at > now + HORIZON_MS) continue;
    wanted.add(d.key);
    if (timers.has(d.key)) continue;
    timers.set(d.key, window.setTimeout(() => {
      timers.delete(d.key);
      fired.add(d.key);
      keep('fired', fired);
      show(d.title, d.body, d.href, d.key);
    }, Math.max(0, d.at - now)));
  }
  // Done, deleted or moved: drop the old timer.
  for (const [key, id] of timers) {
    if (!wanted.has(key)) {
      clearTimeout(id);
      timers.delete(key);
    }
  }
}

function checkAssignments() {
  const me = myUid();
  if (!me) return;
  const mine = plans.filter((c) => c.type === 'card' && !c.done && isAssigned(c, me) && c.assigned_by && c.assigned_by !== me);
  const first = seenAssigned === null;
  seenAssigned ??= load('assigned');
  // The first look after sign-in only learns what is already there.
  const quiet = first && !localStorage.getItem(store('assigned'));
  for (const c of mine) {
    if (seenAssigned.has(c.id)) continue;
    seenAssigned.add(c.id);
    if (!quiet) show(t('tasks.size_gorev_atandi'), c.title, `#/planning/${c.board_id}`, `a:${c.id}`);
  }
  keep('assigned', seenAssigned);
}

/** A notice when someone mentions me in a comment while the app is open. */
function checkMentions() {
  toldMentions ??= load('mentioned');
  for (const { comment: c, seen } of myMentions()) {
    if (toldMentions.has(c.id)) continue;
    toldMentions.add(c.id);
    // Old ones (a new device, a space just opened) only count in the menu.
    if (seen || Date.parse(c.edited_at || c.created_at) < Date.now() - CATCH_UP_MS) continue;
    show(t('comments.bahsetti', { p0: writerName(c) }), c.text.slice(0, 200), '#/mentions', `m:${c.id}`);
  }
  keep('mentioned', toldMentions);
}

export function startReminders() {
  const now = currentUid();
  if (!now || now === uid) return;
  stopReminders();
  uid = now;
  if (isNative()) void requestNativeNotifications().then(schedule).catch(() => {});
  fired = load('fired');
  seenAssigned = toldMentions = null;
  stops = [
    watch('habits', () => schedule()),
    watch<NoteDoc>('notes', (d) => {
      notes = d;
      schedule();
    }),
    watch<Plan>('plans', (d) => {
      plans = d;
      schedule();
      checkAssignments();
    }),
    watch('comments', checkMentions),
  ];
  const hourly = window.setInterval(schedule, 3600_000);
  stops.push(() => clearInterval(hourly));
}

export function stopReminders() {
  clearTimeout(nativeTimer);
  stops.forEach((s) => s());
  stops = [];
  timers.forEach((id) => clearTimeout(id));
  timers = new Map();
  notes = [];
  plans = [];
  uid = null;
}
