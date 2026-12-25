// Task details shared by planning cards, to-dos and the agenda: priority,
// difficulty, time estimates with a running timer, reminders and repeats.

import { t } from './i18n';
import { icons } from './icons';
import { spaces } from './spaces';
import { auth, currentUid as myUid } from './sync';
import { esc } from './ui';

export type Priority = 'low' | 'normal' | 'high' | 'urgent';
export type Difficulty = 1 | 2 | 3;
import type { Repeat } from './recurrence';
export { nextOccurrence, repeatDay, type Repeat } from './recurrence';
/** Minutes before the due time to remind; null means no reminder. */
export type Remind = number | null;

export const PRIORITIES: Priority[] = ['low', 'normal', 'high', 'urgent'];
export const REPEATS: Repeat[] = ['none', 'daily', 'weekdays', 'weekly', 'monthly', 'yearly'];
export const REMINDS: Remind[] = [null, 0, 10, 30, 60, 180, 1440, 2880, 10080];

const PRIORITY_COLOR: Record<Priority, string> = { low: '#64748b', normal: '#2563eb', high: '#ea580c', urgent: '#dc2626' };
export const priorityRank = (p: unknown) => ({ urgent: 0, high: 1, normal: 2, low: 3 })[String(p) as Priority] ?? 2;

export const priorityLabel = (p: Priority) =>
  ({ low: t('tasks.dusuk'), normal: t('tasks.normal'), high: t('tasks.yuksek'), urgent: t('tasks.acil') })[p];
export const difficultyLabel = (d: Difficulty) => ({ 1: t('tasks.kolay'), 2: t('tasks.orta'), 3: t('tasks.zor') })[d];
export const repeatLabel = (r: Repeat) =>
  ({
    none: t('tasks.tekrarlanmaz'),
    daily: t('tasks.her_gun'),
    weekdays: t('tasks.hafta_ici_her_gun'),
    weekly: t('tasks.her_hafta'),
    monthly: t('tasks.her_ay'),
    yearly: t('tasks.her_yil'),
  })[r];

export function remindLabel(m: Remind) {
  if (m === null) return t('tasks.hatirlatma_yok');
  if (m === 0) return t('tasks.zamaninda');
  if (m < 60) return t('tasks.dakika_once', { p0: m });
  if (m < 1440) return t('tasks.saat_once', { p0: m / 60 });
  return t('tasks.gun_once', { p0: m / 1440 });
}

export const asPriority = (v: unknown): Priority => (PRIORITIES.includes(v as Priority) ? (v as Priority) : 'normal');
export const asDifficulty = (v: unknown): Difficulty | null => ([1, 2, 3].includes(Number(v)) ? (Number(v) as Difficulty) : null);
export const asRepeat = (v: unknown): Repeat => (REPEATS.includes(v as Repeat) ? (v as Repeat) : 'none');
export const asRemind = (v: unknown, fallback: Remind = 0): Remind =>
  v === null ? null : typeof v === 'number' && Number.isFinite(v) && v >= 0 ? v : fallback;

/** "1 sa 30 dk" style duration. */
export function duration(minutes: number) {
  const m = Math.max(0, Math.round(minutes));
  const h = Math.floor(m / 60);
  const rest = m % 60;
  if (!h) return t('tasks.dk', { p0: rest });
  return rest ? t('tasks.sa_dk', { p0: h, p1: rest }) : t('tasks.sa', { p0: h });
}

/** Minutes spent so far, counting a running timer. */
export const spentMinutes = (spent: unknown, started: unknown, now = Date.now()) =>
  (Number(spent) || 0) + (typeof started === 'string' ? Math.max(0, (now - Date.parse(started)) / 60000) : 0);

export type Member = { uid: string; email: string };

/** People a record in this space can be given to; just me when it is private. */
export function membersOf(spaceId: unknown): Member[] {
  const me = myUid();
  const myEmail = auth.currentUser?.email ?? '';
  const space = typeof spaceId === 'string' ? spaces().find((s) => s.id === spaceId) : undefined;
  if (!space) return me ? [{ uid: me, email: myEmail }] : [];
  return space.members.map((uid, i) => ({ uid, email: space.member_emails[i] ?? '' }));
}

/** Who a card is given to: `assignees`, or the single `assignee` older cards carry. */
export function assigneesOf(c: { assignees?: unknown; assignee?: unknown; assignee_email?: unknown }): Member[] {
  if (Array.isArray(c.assignees)) {
    return c.assignees
      .filter((m): m is Member => !!m && typeof m === 'object' && typeof (m as Member).uid === 'string')
      .map((m) => ({ uid: m.uid, email: typeof m.email === 'string' ? m.email : '' }));
  }
  return typeof c.assignee === 'string' && c.assignee
    ? [{ uid: c.assignee, email: typeof c.assignee_email === 'string' ? c.assignee_email : '' }]
    : [];
}

export const isAssigned = (c: Parameters<typeof assigneesOf>[0], uid: string | null) => !!uid && assigneesOf(c).some((m) => m.uid === uid);

/** The fields to save for a new list of assignees (older single-assignee fields are cleared). */
export const withAssignees = (list: Member[]) => ({ assignees: list, assignee: null, assignee_email: null });

const initials = (email: string) => (email.split('@')[0].match(/[a-zA-Z0-9ğüşöçıİĞÜŞÖÇ]+/g) ?? ['?'])
  .slice(0, 2).map((w) => w[0]!.toLocaleUpperCase()).join('');

/** A round avatar with the assignee's initials. */
export function avatar(email: string | null | undefined, mine = false) {
  if (!email) return '';
  return `<span class="avatar ${mine ? 'me' : ''}" title="${esc(t('tasks.atanan', { p0: email }))}">${esc(initials(email))}</span>`;
}

/** Overlapping avatars for everyone on a card: three at most, then "+n". */
export function avatars(list: Member[]) {
  if (!list.length) return '';
  const me = myUid();
  const shown = list.slice(0, 3).map((m) => avatar(m.email || '?', m.uid === me)).join('');
  const more = list.length > 3 ? `<span class="avatar more" title="${esc(list.slice(3).map((m) => m.email).join(', '))}">+${list.length - 3}</span>` : '';
  return `<span class="avatars">${shown}${more}</span>`;
}

export function priorityChip(p: unknown) {
  const v = asPriority(p);
  if (v === 'normal') return '';
  return `<span class="pill prio" style="--c:${PRIORITY_COLOR[v]}">${icons.flag}${esc(priorityLabel(v))}</span>`;
}

export function difficultyChip(d: unknown) {
  const v = asDifficulty(d);
  if (!v) return '';
  return `<span class="pill diff" title="${esc(t('tasks.zorluk'))}: ${esc(difficultyLabel(v))}">${'●'.repeat(v)}${'○'.repeat(3 - v)}</span>`;
}

export function timeChip(estimate: unknown, spent: unknown, started: unknown) {
  const est = Number(estimate) || 0;
  const used = spentMinutes(spent, started);
  if (!est && !used && !started) return '';
  const over = est > 0 && used > est;
  const text = est ? `${duration(used)} / ${duration(est)}` : duration(used);
  return `<span class="pill time ${started ? 'running' : ''} ${over ? 'over' : ''}">${icons.timer}${esc(text)}</span>`;
}

export const repeatChip = (r: unknown) => (asRepeat(r) === 'none' ? '' : `<span class="pill">${icons.repeat}${esc(repeatLabel(asRepeat(r)))}</span>`);

export const selectOptions = <T>(values: T[], current: T, label: (v: T) => string, key = (v: T) => String(v)) =>
  values.map((v) => `<option value="${esc(key(v))}" ${v === current ? 'selected' : ''}>${esc(label(v))}</option>`).join('');
