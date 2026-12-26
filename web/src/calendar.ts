// Calendar: the agenda's dated items on a month or week grid. A day opens a panel with its
// items; on a desktop a task or card can be dragged to another day.

import './calendar.css';
import { agendaItems, openAgendaItem, type AgendaItem } from './agenda';
import { addDays, dayKey, firstDayOfWeek, fromKey, monthGrid, moveToDay, occurrences, weekDays, type Repeat } from './calendar-grid';
import { locale, t } from './i18n';
import { icons } from './icons';
import { completeTodo, openNoteEditor } from './notes';
import { withDone, type Plan } from './planning';
import { routes } from './routes';
import { save, watch, type NoteDoc } from './sync';
import { background, esc, toast } from './ui';

type View = 'month' | 'week';
type Entry = { item: AgendaItem; key: string; /** Another day of a repeating item, not its own due date. */ repeated: boolean };

const VIEW_KEY = 'remi.calendar.view';
const PER_CELL = 3;
const REPEATS = new Set<Repeat>(['none', 'daily', 'weekdays', 'weekly', 'monthly', 'yearly']);
const wide = () => matchMedia('(min-width: 761px)').matches;
const canDrag = () => matchMedia('(pointer: fine)').matches;

const LEGEND: [string, () => string][] = [
  ['todos', () => t('notes.gorevler')],
  ['plans', () => t('planning.panolar')],
  ['milestone', () => t('planning.kilometre_tasi')],
  ['occasions', () => t('folders.ozel_gunler')],
  ['calendar', () => t('folders.takvim')],
];
const colorOf = (i: AgendaItem) => (i.kind === 'milestone' ? 'milestone' : i.sort);
/** Occasions follow their stored day and month, so only tasks, cards and milestones move. */
const movable = (e: Entry) => !e.repeated && e.item.sort !== 'occasions';

function timeLabel(i: AgendaItem) {
  if (!i.due || i.sort === 'occasions') return '';
  const d = new Date(i.due);
  // Cards and milestones without a time are stored at noon.
  if (i.kind !== 'todo' && d.getHours() === 12 && d.getMinutes() === 0) return '';
  return d.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
}

/** For sorting: minutes into the day, before all of them without a time. */
function minuteOf(i: AgendaItem) {
  if (!timeLabel(i)) return -1;
  const d = new Date(i.due!);
  return d.getHours() * 60 + d.getMinutes();
}

routes.calendar = (host, ctx) => {
  let notes: NoteDoc[] = [];
  let plans: Plan[] = [];
  let view: View = localStorage.getItem(VIEW_KEY) === 'week' ? 'week' : 'month';
  const firstDay = firstDayOfWeek(locale());
  let cursor = new Date();
  let focusKey = dayKey(cursor);
  let openKey: string | null = null;
  let today = dayKey(new Date());
  let dragging: Entry | null = null;
  let byDay = new Map<string, Entry[]>();

  const days = () => (view === 'month' ? monthGrid(cursor.getFullYear(), cursor.getMonth(), firstDay) : weekDays(cursor, firstDay));
  const inView = (key: string) => days().some((d) => dayKey(d) === key);

  const collect = (from: Date, to: Date) => {
    const q = ctx.query().trim().toLocaleLowerCase();
    const map = new Map<string, Entry[]>();
    for (const item of agendaItems(notes, plans, true)) {
      if (!item.due || (q && !`${item.title} ${item.where}`.toLocaleLowerCase().includes(q))) continue;
      const own = dayKey(new Date(item.due));
      const repeat = REPEATS.has(item.repeat as Repeat) ? (item.repeat as Repeat) : 'none';
      for (const key of occurrences(item.due, repeat, from, to)) {
        map.set(key, [...(map.get(key) ?? []), { item, key, repeated: key !== own }]);
      }
    }
    for (const list of map.values()) {
      list.sort((a, b) => +a.item.done - +b.item.done
        || minuteOf(a.item) - minuteOf(b.item) || a.item.rank - b.item.rank);
    }
    return map;
  };

  const title = () => {
    if (view === 'month') return new Intl.DateTimeFormat(locale(), { month: 'long', year: 'numeric' }).format(cursor);
    const [a, , , , , , b] = weekDays(cursor, firstDay);
    return new Intl.DateTimeFormat(locale(), { day: 'numeric', month: 'short', year: 'numeric' }).formatRange(a, b);
  };

  const chip = (e: Entry, withTime: boolean) => {
    const time = withTime ? timeLabel(e.item) : '';
    const drag = canDrag() && movable(e);
    return `<li class="cal-chip k-${colorOf(e.item)} ${e.item.done ? 'done' : ''}" data-id="${e.item.id}" data-kind="${e.item.kind}" data-day="${e.key}"
      ${drag ? 'draggable="true"' : ''} title="${esc(e.item.title)}"><span class="cal-dot" aria-hidden="true"></span>${time ? `<span class="cal-time">${esc(time)}</span>` : ''}<span class="cal-t">${esc(e.item.title)}</span></li>`;
  };

  const cell = (d: Date) => {
    const key = dayKey(d);
    const list = byDay.get(key) ?? [];
    const weekend = d.getDay() === 0 || d.getDay() === 6;
    const out = view === 'month' && d.getMonth() !== cursor.getMonth();
    const shown = view === 'month' ? list.slice(0, list.length > PER_CELL + 1 ? PER_CELL : PER_CELL + 1) : list;
    const label = `${d.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long' })}, ${t('calendar.kayit_sayisi', { p0: list.length })}`;
    return `<div class="cal-day ${weekend ? 'weekend' : ''} ${out ? 'out' : ''} ${key === today ? 'today' : ''} ${key === openKey ? 'open' : ''}"
        role="gridcell" data-day="${key}" tabindex="${key === focusKey ? 0 : -1}" aria-label="${esc(label)}" ${key === today ? 'aria-current="date"' : ''}>
      <span class="cal-num">${view === 'week' ? `<small>${esc(d.toLocaleDateString(locale(), { weekday: 'short' }))}</small> ` : ''}${d.getDate()}</span>
      ${shown.length ? `<ul class="cal-items">${shown.map((e) => chip(e, view === 'week')).join('')}</ul>` : ''}
      ${list.length > shown.length ? `<span class="cal-more">${esc(t('calendar.daha_fazla', { p0: list.length - shown.length }))}</span>` : ''}
    </div>`;
  };

  const panel = () => {
    if (!openKey) return '';
    const d = fromKey(openKey);
    const list = byDay.get(openKey) ?? [];
    return `<div class="cal-backdrop" data-close></div>
    <aside class="cal-panel" aria-labelledby="cal-panel-title">
      <header><h3 id="cal-panel-title" tabindex="-1">${esc(d.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }))}</h3>
        <button type="button" class="icon-btn" data-add title="${esc(t('calendar.bu_gune_gorev_ekle'))}" aria-label="${esc(t('calendar.bu_gune_gorev_ekle'))}">${icons.plus}</button>
        <button type="button" class="icon-btn" data-close aria-label="${esc(t('create.kapat'))}">${icons.close}</button></header>
      ${list.length ? `<ul class="cal-list">${list.map((e) => `<li class="k-${colorOf(e.item)} ${e.item.done ? 'done' : ''}" data-id="${e.item.id}" data-kind="${e.item.kind}">
          ${e.repeated ? `<span class="cal-dot" aria-hidden="true"></span>` : `<input type="checkbox" data-done ${e.item.done ? 'checked' : ''} aria-label="${esc(t('planning.tamamlandi'))}">`}
          <span class="cal-time">${esc(timeLabel(e.item))}</span>
          <button type="button" class="link title">${esc(e.item.title)}</button>
          <span class="muted where">${esc(e.item.where)}</span></li>`).join('')}</ul>`
        : `<p class="empty">${esc(t('calendar.gun_bos'))}</p>`}
    </aside>`;
  };

  const render = () => {
    const focused = !!document.activeElement?.closest('.cal-day') && host.contains(document.activeElement);
    const list = days();
    byDay = collect(list[0], addDays(list[list.length - 1], 1));
    host.innerHTML = `<section class="view calendar cal-${view} ${openKey ? 'has-panel' : ''}">
      <div class="page-head">
        <h2 class="module-heading">${icons.calendarDays} <span aria-live="polite">${esc(title())}</span></h2>
        <div class="cal-nav">
          <button type="button" class="icon-btn" data-move="-1" aria-label="${esc(t('calendar.onceki'))}">‹</button>
          <button type="button" class="btn small" data-today>${esc(t('tasks.bugun'))}</button>
          <button type="button" class="icon-btn" data-move="1" aria-label="${esc(t('calendar.sonraki'))}">›</button>
          <span class="cal-range" aria-hidden="true">${esc(title())}</span>
        </div>
        <div class="seg" role="group" aria-label="${esc(t('calendar.gorunum'))}">
          <button type="button" data-view="month" class="${view === 'month' ? 'on' : ''}" aria-pressed="${view === 'month'}">${esc(t('calendar.ay'))}</button>
          <button type="button" data-view="week" class="${view === 'week' ? 'on' : ''}" aria-pressed="${view === 'week'}">${esc(t('calendar.hafta'))}</button>
        </div>
      </div>
      <div class="cal-legend">${LEGEND.map(([k, l]) => `<span class="k-${k}"><span class="cal-dot"></span>${esc(l())}</span>`).join('')}</div>
      <div class="cal-body">
        <div class="cal-grid" role="grid" aria-label="${esc(title())}">
          <div class="cal-head" role="row">${list.slice(0, 7).map((d) => `<span role="columnheader">
            <span class="long">${esc(d.toLocaleDateString(locale(), { weekday: 'short' }))}</span><span class="short" aria-hidden="true">${esc(d.toLocaleDateString(locale(), { weekday: 'narrow' }))}</span></span>`).join('')}</div>
          <div class="cal-cells">${Array.from({ length: list.length / 7 }, (_, w) =>
            `<div class="cal-row" role="row">${list.slice(w * 7, w * 7 + 7).map(cell).join('')}</div>`).join('')}</div>
        </div>
        ${panel()}
      </div>
      <p class="hint cal-keys">${esc(t('calendar.klavye_ipucu'))}</p>
    </section>`;
    if (focused) host.querySelector<HTMLElement>(`.cal-day[data-day="${focusKey}"]`)?.focus();
  };

  const go = (date: Date) => {
    cursor = date;
    focusKey = dayKey(date);
    render();
  };
  const step = (dir: number) => {
    const d = view === 'month' ? new Date(cursor.getFullYear(), cursor.getMonth() + dir, 1) : addDays(cursor, 7 * dir);
    cursor = d;
    if (!inView(focusKey)) focusKey = dayKey(view === 'month' ? d : weekDays(d, firstDay)[0]);
    render();
  };
  const openDay = (key: string) => {
    openKey = key;
    focusKey = key;
    render();
    host.querySelector<HTMLElement>('#cal-panel-title')?.focus();
  };
  const closeDay = () => {
    const key = openKey;
    openKey = null;
    render();
    host.querySelector<HTMLElement>(`.cal-day[data-day="${key}"]`)?.focus();
  };

  async function addOn(key: string) {
    await openNoteEditor(null, 'todo', { due_at: new Date(`${key}T09:00`).toISOString() });
  }

  host.addEventListener('click', (e) => {
    const target = e.target as HTMLElement;
    const move = target.closest<HTMLElement>('[data-move]');
    if (move) return step(Number(move.dataset.move));
    if (target.closest('[data-today]')) return go(new Date());
    const v = target.closest<HTMLElement>('[data-view]');
    if (v) {
      view = v.dataset.view as View;
      localStorage.setItem(VIEW_KEY, view);
      cursor = fromKey(focusKey);
      return render();
    }
    if (target.closest('[data-close]')) return closeDay();
    if (target.closest('[data-add]') && openKey) return void addOn(openKey);
    const row = target.closest<HTMLElement>('.cal-list li[data-id]');
    if (row) {
      const ref = { id: row.dataset.id!, kind: row.dataset.kind as AgendaItem['kind'] };
      if (target.matches('[data-done]')) {
        const checked = (target as HTMLInputElement).checked;
        if (ref.kind === 'todo') {
          const n = notes.find((x) => x.id === ref.id);
          if (n) completeTodo(n, checked);
        } else {
          const p = plans.find((x) => x.id === ref.id);
          if (p) background(save('plans', withDone(p, checked)));
        }
        return;
      }
      if (!target.closest('input')) openAgendaItem(ref, notes, plans);
      return;
    }
    const chipEl = target.closest<HTMLElement>('.cal-chip');
    if (chipEl && wide()) return openAgendaItem({ id: chipEl.dataset.id!, kind: chipEl.dataset.kind as AgendaItem['kind'] }, notes, plans);
    const day = target.closest<HTMLElement>('.cal-day');
    if (day) openDay(day.dataset.day!);
  });

  host.addEventListener('keydown', (e) => {
    const day = (e.target as HTMLElement).closest<HTMLElement>('.cal-day');
    if (e.key === 'Escape' && openKey) {
      e.preventDefault();
      return closeDay();
    }
    if (!day || e.target !== day || e.ctrlKey || e.metaKey || e.altKey) return;
    const rtl = document.documentElement.dir === 'rtl';
    const delta = { ArrowLeft: rtl ? 1 : -1, ArrowRight: rtl ? -1 : 1, ArrowUp: -7, ArrowDown: 7 }[e.key];
    if (delta) {
      e.preventDefault();
      const next = addDays(fromKey(day.dataset.day!), delta);
      focusKey = dayKey(next);
      if (!inView(focusKey) || (view === 'month' && next.getMonth() !== cursor.getMonth())) cursor = next;
      render();
      host.querySelector<HTMLElement>(`.cal-day[data-day="${focusKey}"]`)?.focus();
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      openDay(day.dataset.day!);
    }
  });

  // T goes to today here instead of the global "new task"; runs before the shell's shortcuts.
  const onKey = (e: KeyboardEvent) => {
    if ((e.key !== 't' && e.key !== 'T') || e.ctrlKey || e.metaKey || e.altKey || e.isComposing) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest?.('input, textarea, select, [contenteditable]') || document.querySelector('dialog[open], .record-menu')) return;
    e.preventDefault();
    go(new Date());
    host.querySelector<HTMLElement>(`.cal-day[data-day="${focusKey}"]`)?.focus();
  };
  document.addEventListener('keydown', onKey, true);

  host.addEventListener('dragstart', (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>('.cal-chip[draggable]');
    if (!el || !e.dataTransfer) return;
    dragging = (byDay.get(el.dataset.day!) ?? []).find((x) => x.item.id === el.dataset.id) ?? null;
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', el.dataset.id!);
    el.classList.add('dragging');
  });
  host.addEventListener('dragend', () => {
    dragging = null;
    host.querySelectorAll('.dragging, .drop').forEach((x) => x.classList.remove('dragging', 'drop'));
    if (stale) {
      stale = false;
      render();
    }
  });
  host.addEventListener('dragover', (e) => {
    const day = (e.target as HTMLElement).closest<HTMLElement>('.cal-day');
    if (!dragging || !day) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    host.querySelectorAll('.drop').forEach((x) => x !== day && x.classList.remove('drop'));
    day.classList.add('drop');
  });
  host.addEventListener('drop', (e) => {
    const day = (e.target as HTMLElement).closest<HTMLElement>('.cal-day');
    const entry = dragging;
    dragging = null;
    if (!day || !entry?.item.due) return;
    e.preventDefault();
    const key = day.dataset.day!;
    if (key === entry.key) return render();
    const due_at = moveToDay(entry.item.due, key);
    if (entry.item.kind === 'todo') {
      const n = notes.find((x) => x.id === entry.item.id);
      if (n) background(save('notes', { ...n, due_at }));
    } else {
      const p = plans.find((x) => x.id === entry.item.id);
      if (p) background(save('plans', { ...p, due_at }));
    }
    toast(t('calendar.tasindi', { p0: fromKey(key).toLocaleDateString(locale(), { day: 'numeric', month: 'long' }) }));
  });

  // Redrawing mid-drag would take the dragged chip away; wait for the drop instead.
  let stale = false;
  const update = () => {
    if (dragging) stale = true;
    else {
      stale = false;
      render();
    }
  };
  const stops = [
    watch<NoteDoc>('notes', (d) => {
      notes = d;
      update();
    }),
    watch<Plan>('plans', (d) => {
      plans = d;
      update();
    }),
  ];
  // Moves the "today" mark over at midnight.
  const tick = window.setInterval(() => {
    const now = dayKey(new Date());
    if (now === today) return;
    today = now;
    update();
  }, 60_000);
  render();
  return {
    stop: () => {
      stops.forEach((s) => s());
      clearInterval(tick);
      document.removeEventListener('keydown', onKey, true);
    },
    refresh: render,
    searchPlaceholder: t('tasks.ajandada_ara'),
  };
};
