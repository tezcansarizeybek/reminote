// Home-screen widgets on the phone (android/.../widget). The app writes a small summary
// of what it already shows (agenda, shopping list, pinned notes) into its own private
// storage; the widgets read it from there. Nothing leaves the phone.

import { registerPlugin } from '@capacitor/core';
import { asColor } from './colors';
import { t } from './i18n';
import { isNative } from './native';
import type { Plan } from './planning';
import { autoTitle } from './notes';
import type { ShoppingItem } from './shopping';
import { currentUid, watch, type NoteDoc } from './sync';
import { assigneesOf, isAssigned } from './tasks';

type Bridge = {
  update(options: { data: string }): Promise<void>;
  clear(): Promise<void>;
};
const WidgetBridge = registerPlugin<Bridge>('WidgetBridge');

const COLORS: Record<string, string> = {
  red: '#E5484D', orange: '#F76B15', yellow: '#E2B203', green: '#30A46C', teal: '#12A594',
  blue: '#3E63DD', purple: '#8E4EC6', pink: '#D6409F', brown: '#A18072', gray: '#8B8D98',
};

let notes: NoteDoc[] = [];
let plans: Plan[] = [];
let shopping: ShoppingItem[] = [];
let stops: (() => void)[] = [];
let timer = 0;
let last = '';

function summary() {
  const me = currentUid();
  const boards = new Map(plans.filter((p) => p.type === 'board').map((b) => [b.id, b]));
  const horizon = Date.now() + 14 * 86_400_000;
  const agenda: { title: string; due: string; where: string; href: string }[] = [];
  for (const n of notes) {
    if (n.kind !== 'todo' || n.is_done || !n.due_at || Date.parse(n.due_at) > horizon) continue;
    agenda.push({ title: n.title || autoTitle(n.content || String(n._firstLine ?? '')) || t('notes.gorev'), due: n.due_at, where: t('notes.gorev'), href: '#/agenda' });
  }
  for (const c of plans) {
    if (c.type !== 'card' || c.done || !c.due_at || Date.parse(c.due_at) > horizon) continue;
    const board = boards.get(c.board_id ?? '');
    if (!board) continue;
    const mine = assigneesOf(c).length ? isAssigned(c, me) : !board._space;
    if (mine) agenda.push({ title: c.title, due: c.due_at, where: board.title, href: `#/planning/${board.id}` });
  }
  agenda.sort((a, b) => a.due.localeCompare(b.due));
  return {
    v: 1,
    labels: {
      today: t('tasks.bugun'), tomorrow: t('tasks.yarin'), late: t('tasks.geciken'),
      agenda: t('tasks.ajanda'), shopping: t('food.alisveris'), pinned: t('notes.sabitlenenler'),
      emptyAgenda: t('widgets.yaklasan_bir_sey_yok'), emptyShopping: t('widgets.liste_bos'), emptyPinned: t('widgets.sabitlenmis_not_yok'),
      note: t('notes.not'), todo: t('notes.gorev'), item: t('widgets.urun'), ai: t('widgets.yapay_zeka'),
    },
    agenda: agenda.slice(0, 40),
    shopping: shopping
      .filter((s) => !s.checked)
      .sort((a, b) => (a.category ?? '').localeCompare(b.category ?? '') || a.name.localeCompare(b.name))
      .slice(0, 60)
      .map((s) => ({ name: s.name, qty: [s.quantity ?? '', s.unit ?? ''].join(' ').trim() })),
    pinned: notes
      .filter((n) => n.is_pinned && !n.is_done)
      .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
      .slice(0, 20)
      .map((n) => ({
        title: n.title || autoTitle(n.content || String(n._firstLine ?? '')) || t('notes.basliksiz'),
        color: COLORS[asColor(n.color)] ?? '',
        href: n.kind === 'todo' ? '#/tasks' : '#/notes',
      })),
  };
}

function push() {
  clearTimeout(timer);
  timer = window.setTimeout(() => {
    const data = JSON.stringify(summary());
    if (data === last) return;
    last = data;
    void WidgetBridge.update({ data }).catch((e) => console.warn('Widgets', e));
  }, 1000);
}

export function startWidgets() {
  if (!isNative() || stops.length) return;
  stops = [
    watch<NoteDoc>('notes', (d) => ((notes = d), push())),
    watch<Plan>('plans', (d) => ((plans = d), push())),
    watch<ShoppingItem>('shopping', (d) => ((shopping = d), push())),
  ];
}

/** Stops listening (the account is switching); the widgets keep showing the last summary. */
export function stopWidgets() {
  stops.forEach((s) => s());
  stops = [];
}

/** At sign-out the widgets forget everything. */
export async function clearWidgets() {
  stops.forEach((s) => s());
  stops = [];
  notes = plans = shopping = [] as never[];
  last = '';
  clearTimeout(timer);
  if (isNative()) await WidgetBridge.clear().catch(() => {});
}
