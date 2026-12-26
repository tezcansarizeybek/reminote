// Automatic reminders while Reminote is open: to-dos at their reminder time,
// planning cards (mine, or on my private boards) before their due time, and a
// note when someone gives me a card. Shown as system notifications when
// allowed, and as a card in the corner that stays until it is answered or put off.

import { myMentions, writerName } from './comments';
import { counterReminders } from './counters';
import { habitReminders } from './habits';
import { icons } from './icons';
import { isNative, onNativeSnooze, requestNativeNotifications, syncNativeReminders } from './native';
import { t } from './i18n';
import type { Plan } from './planning';
import { paymentReminders } from './recurring';
import './reminder-card.css';
import { isStale, rootKey, snoozeId, SNOOZES, snoozeUntil, withSnoozed, type Snooze, type Snoozed } from './snooze';
import { currentUid, currentUid as myUid, draft, removeForever, save, snapshot, watch, type Doc, type NoteDoc } from './sync';
import { asRemind, assigneesOf, isAssigned } from './tasks';
import { background, esc, fmtDate, toast } from './ui';

type Due = { key: string; at: number; title: string; body: string; href: string };

/** Reminders missed while the app was closed still show if they are this recent. */
const CATCH_UP_MS = 12 * 3600_000;
/** Timers are set only this far ahead; the hourly pass sets the rest. */
const HORIZON_MS = 24 * 3600_000;

let notes: NoteDoc[] = [];
let plans: Plan[] = [];
let expenses: Doc[] = [];
let snoozed: Snoozed = {};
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

function show(title: string, body: string, href: string, tag: string, asCard = false) {
  if (asCard) addCard(title, body, href, rootKey(tag));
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
      if (!asCard && document.visibilityState === 'visible') toast(`${title} · ${body}`);
      return;
    } catch {
      // Some mobile browsers only notify through a service worker: fall back to a toast.
    }
  }
  if (!asCard) toast(`🔔 ${title}${body ? ` · ${body}` : ''}`);
}

const snoozeLabel = (s: Snooze) => (s === 'tomorrow' ? t('tasks.yarin') : s === '1h' ? t('tasks.sa', { p0: 1 }) : t('tasks.dk', { p0: 10 }));
/** A habit, or a counter that rings daily, asks again tomorrow by itself. */
const choicesFor = (root: string) => SNOOZES.filter((s) => s !== 'tomorrow' || !/^habit:|^counter:.*:daily:/.test(root));

function snooze(root: string, choice: Snooze) {
  const until = snoozeUntil(choice);
  snoozed = { ...snoozed, [root]: until };
  const id = snoozeId(root);
  background(save('snoozes', { ...(snapshot('snoozes').find((s) => s.id === id) ?? draft('snoozes', { id })), key: root, until }));
  // On the phone it may have rung with the app closed.
  fired.add(root);
  keep('fired', fired);
  dropCard(root);
  schedule();
  toast(t('reminders.ertelendi', { p0: fmtDate(new Date(until).toISOString()) }));
}

/** Put off here or on another device: it is quiet everywhere until then. */
function takeSnoozes(docs: Doc[]) {
  snoozed = {};
  for (const d of docs) {
    const key = String(d.key ?? ''), until = Number(d.until);
    if (!key || !Number.isFinite(until)) continue;
    if (isStale(until)) {
      background(removeForever('snoozes', d.id, d));
      continue;
    }
    snoozed[key] = until;
    fired.add(key);
    if (until > Date.now()) dropCard(key);
  }
  keep('fired', fired);
  schedule();
}

const cardFor = (root: string) => [...document.querySelectorAll<HTMLElement>('.reminder-card')].find((c) => c.dataset.key === root);
function dropCard(root: string) {
  cardFor(root)?.remove();
  const box = document.getElementById('reminders');
  if (box && !box.childElementCount) box.remove();
}
function addCard(title: string, body: string, href: string, root: string) {
  dropCard(root);
  let box = document.getElementById('reminders');
  if (!box) {
    box = document.createElement('div');
    box.id = 'reminders';
    box.setAttribute('role', 'region');
    box.setAttribute('aria-label', t('tasks.hatirlatici'));
    box.popover = 'manual';
    document.body.append(box);
  }
  const card = document.createElement('section');
  card.className = 'reminder-card';
  card.dataset.key = root;
  card.setAttribute('role', 'alert');
  card.innerHTML = `<a href="${esc(href)}"><b>${esc(title)}</b><small>${esc(body)}</small></a>
    <button type="button" class="icon-btn" data-close aria-label="${esc(t('create.kapat'))}">${icons.close}</button>
    <footer>${esc(t('reminders.ertele'))} ${choicesFor(root).map((s) => `<button type="button" class="btn small" data-snooze="${s}">${esc(snoozeLabel(s))}</button>`).join('')}</footer>`;
  card.addEventListener('click', (e) => {
    const target = e.target as Element, choice = target.closest<HTMLElement>('[data-snooze]')?.dataset.snooze;
    if (choice) snooze(root, choice as Snooze);
    else if (target.closest('[data-close], a')) dropCard(root);
  });
  box.append(card);
  // In the top layer, and again after a dialog opened: over what is on screen.
  if (box.matches(':popover-open')) box.hidePopover();
  box.showPopover();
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
  for (const h of habitReminders()) out.push({ key: h.id, at: h.at.getTime(), title: h.title, body: h.body, href: '#/habits' });
  out.push(...counterReminders());
  out.push(...paymentReminders(expenses));
  return withSnoozed(out, snoozed);
}

let nativeTimer = 0;

function schedule() {
  if (!uid) return;
  // On the phone the system keeps the alarms, so they ring with the app closed.
  if (isNative()) {
    clearTimeout(nativeTimer);
    nativeTimer = window.setTimeout(() => void syncNativeReminders(dueItems().filter((d) => !fired.has(d.key)).map((d) => ({ ...d, snooze: choicesFor(rootKey(d.key)).map((id) => ({ id, title: snoozeLabel(id) })) }))).catch((e) => console.warn('Reminders', e)), 800);
  }
  const now = Date.now();
  const wanted = new Set<string>();
  const items = dueItems();
  // Done, deleted or moved meanwhile: its card goes too.
  const alive = new Set(items.map((d) => d.key));
  document.querySelectorAll<HTMLElement>('.reminder-card').forEach((c) => alive.has(c.dataset.key!) || dropCard(c.dataset.key!));
  for (const d of items) {
    if (fired.has(d.key) || d.at < now - CATCH_UP_MS || d.at > now + HORIZON_MS) continue;
    wanted.add(d.key);
    if (timers.has(d.key)) continue;
    timers.set(d.key, window.setTimeout(() => {
      timers.delete(d.key);
      fired.add(d.key);
      keep('fired', fired);
      show(d.title, d.body, d.href, d.key, true);
      // One of several a day replaces the card of the one before.
      if (d.key.startsWith('habit:')) schedule();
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
  onNativeSnooze((key, choice) => {
    if (uid && (SNOOZES as readonly string[]).includes(choice)) snooze(rootKey(key), choice as Snooze);
  });
  seenAssigned = toldMentions = null;
  stops = [
    watch('habits', () => schedule()),
    watch('counters', () => schedule()),
    watch('expenses', (d) => {
      expenses = d;
      schedule();
    }),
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
    watch('snoozes', takeSnoozes),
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
  expenses = [];
  snoozed = {};
  document.getElementById('reminders')?.remove();
  uid = null;
}
