// Agenda: everything with a time on it, in one list by day — to-dos, my planning
// cards (and those on my private boards) and milestones — so the day can be
// planned in one place.

import { isAllDay, isNoon } from './due';
import { icons } from './icons';
import { completeTodo, openNoteEditor } from './notes';
import { editCard, withDone, type Plan } from './planning';
import { enableNotifications, notificationsAsk } from './reminders';
import { routes } from './routes';
import { currentUid as myUid, save, watch, type NoteDoc } from './sync';
import { assigneesOf, avatars, duration, isAssigned, priorityChip, priorityRank, repeatChip, timeChip } from './tasks';
import { locale, t } from './i18n';
import { background, emptyState, esc } from './ui';
import { desktop } from './desktop';
import { folderName, folderOf, isSpecial } from './folders';

export type AgendaItem = {
  id: string;
  /** Which filter chip shows it. */
  sort: 'todos' | 'occasions' | 'plans';
  /** A birthday or the like: it follows its stored day and month, so it cannot be moved. */
  fixed: boolean;
  kind: 'todo' | 'card' | 'milestone';
  title: string;
  due: string | null;
  /** Due on the day, not at a time of it. */
  wholeDay: boolean;
  done: boolean;
  where: string;
  extra: string;
  rank: number;
  estimate: number;
  /** A to-do's repeat ('none' for cards and milestones). */
  repeat: string;
};
type Item = AgendaItem;

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate());

function group({ due, done, wholeDay }: Item, now: Date) {
  if (done) return 'done';
  if (!due) return 'undated';
  const d = new Date(due);
  const today = startOfDay(now).getTime();
  const day = startOfDay(d).getTime();
  if (d < now && day < today) return 'late';
  if (day === today) return d < now && !wholeDay ? 'late' : 'today';
  if (day === today + 86400000) return 'tomorrow';
  if (day < today + 7 * 86400000) return 'week';
  return 'later';
}

type Show = 'all' | Item['sort'];
const SHOWS: [Show, () => string][] = [
  ['all', () => t('fridge.tumu')],
  ['todos', () => t('notes.gorevler')],
  ['occasions', () => t('folders.ozel_gunler')],
  ['plans', () => t('planning.panolar')],
];
/** Groups longer than this show their first rows and a button for the rest. */
const FOLD = 8;

const GROUPS: [string, () => string][] = [
  ['late', () => t('tasks.geciken')],
  ['today', () => t('tasks.bugun')],
  ['tomorrow', () => t('tasks.yarin')],
  ['week', () => t('tasks.bu_hafta')],
  ['later', () => t('tasks.daha_sonra')],
  ['undated', () => t('tasks.tarihsiz')],
  ['done', () => t('notes.tamamlanan')],
];

const timeOf = (iso: string, kind: string, dayOnly = false) => {
  const d = new Date(iso);
  const sameDay = startOfDay(d).getTime() === startOfDay(new Date()).getTime();
  if (dayOnly && sameDay) return t('tasks.bugun');
  const noon = dayOnly || kind !== 'todo' && d.getHours() === 12 && d.getMinutes() === 0;
  return d.toLocaleString(locale(), {
    ...(sameDay ? {} : { weekday: 'short', day: 'numeric', month: 'short' }),
    ...(noon ? {} : { hour: '2-digit', minute: '2-digit' }),
  });
};

/** Everything the agenda lists (the calendar shows the dated ones), unsorted. */
export function agendaItems(notes: NoteDoc[], plans: Plan[], showDone: boolean): Item[] {
  const me = myUid();
  const boards = new Map(plans.filter((p) => p.type === 'board').map((b) => [b.id, b]));
  const out: Item[] = [];
  for (const n of notes) {
    if (n.kind !== 'todo' || (n.is_done && !showDone)) continue;
    const f = folderOf(n);
    out.push({
      id: n.id, kind: 'todo', sort: isSpecial(n) ? 'occasions' : 'todos', fixed: !!n.occasion,
      title: n.title || t('notes.gorev'), due: n.due_at, wholeDay: isAllDay(n), done: n.is_done,
      where: f ? folderName(f) : t('notes.gorev'), extra: repeatChip(n.repeat), rank: 2, estimate: 0, repeat: String(n.repeat ?? 'none'),
    });
  }
  for (const p of plans) {
    if (p.type === 'board' || (p.done && !showDone)) continue;
    const board = boards.get(p.board_id ?? '');
    if (!board) continue;
    if (p.type === 'milestone') {
      if (!p.due_at) continue;
      out.push({ id: p.id, kind: 'milestone', sort: 'plans', fixed: false, title: p.title, due: p.due_at, wholeDay: isNoon(p.due_at), done: !!p.done, where: board.title, extra: `<span class="pill">${icons.flag}${esc(t('planning.kilometre_tasi'))}</span>`, rank: 1, estimate: 0, repeat: 'none' });
      continue;
    }
    const mine = assigneesOf(p).length ? isAssigned(p, me) : !board._space;
    if (!mine) continue;
    out.push({
      id: p.id, kind: 'card', sort: 'plans', fixed: false, title: p.title, due: p.due_at ?? null, wholeDay: !!p.due_at && isNoon(p.due_at), done: !!p.done, where: board.title,
      extra: `${priorityChip(p.priority)}${timeChip(p.estimate_min, p.spent_min, p.timer_started)}${avatars(assigneesOf(p))}`,
      rank: priorityRank(p.priority), estimate: p.done ? 0 : p.estimate_min ?? 0, repeat: 'none',
    });
  }
  return out;
}

/** What stands before an item: a box to tick, or for a special day, which nobody finishes, its sign. */
export const itemBox = (i: Item, attributes = 'data-done') => i.sort === 'occasions'
  ? `<span class="day-sign" aria-hidden="true">${i.fixed ? icons.gift : icons.calendar}</span>`
  : `<input type="checkbox" ${attributes} ${i.done ? 'checked' : ''} aria-label="${esc(`${t('planning.tamamlandi')} · ${i.title}`)}">`;

/** The calendar's three looks: this list, a month and a week. */
export const viewSwitch = (now: 'list' | 'month' | 'week') => `<div class="seg" role="group" aria-label="${esc(t('calendar.gorunum'))}">${(
  [['list', t('calendar.liste')], ['month', t('calendar.ay')], ['week', t('calendar.hafta')]] as const)
  .map(([v, label]) => `<button type="button" data-view="${v}" class="${v === now ? 'on' : ''}" aria-pressed="${v === now}">${esc(label)}</button>`).join('')}</div>`;
/** Beside another screen and in the small Today window there is no going from one to the other. */
export const canSwitch = (host: HTMLElement) => !host.closest('.split-side') && desktop?.kind !== 'today';
export const VIEW_KEY = 'remi.calendar.view';

/** Opens an item the way the agenda does: a to-do in the editor, a card in its form, a milestone on its board. */
export function openAgendaItem(i: Pick<Item, 'id' | 'kind'>, notes: NoteDoc[], plans: Plan[]) {
  if (i.kind === 'todo') {
    const n = notes.find((x) => x.id === i.id);
    if (n) void openNoteEditor(n);
    return;
  }
  const p = plans.find((x) => x.id === i.id);
  if (!p) return;
  if (p.type === 'card') void editCard(p);
  else location.hash = `#/planning/${p.board_id}`;
}

routes.agenda = (host, ctx) => {
  let notes: NoteDoc[] = [];
  let plans: Plan[] = [];
  let showDone = false;
  let show = (localStorage.getItem('remi.agenda.show') as Show | null) ?? 'all';
  const unfolded = new Set<string>();

  const items = (): Item[] => {
    const out = agendaItems(notes, plans, showDone);
    const q = ctx.query().trim().toLocaleLowerCase();
    return out
      .filter((i) => !q || `${i.title} ${i.where}`.toLocaleLowerCase().includes(q))
      .sort((a, b) => (a.due ?? '9999').localeCompare(b.due ?? '9999') || a.rank - b.rank);
  };

  const render = () => {
    const now = new Date();
    const every = items();
    const counts = new Map<Show, number>([['all', every.length]]);
    every.forEach((i) => counts.set(i.sort, (counts.get(i.sort) ?? 0) + 1));
    if (show !== 'all' && !counts.get(show)) show = 'all';
    const all = show === 'all' ? every : every.filter((i) => i.sort === show);
    const byGroup = new Map<string, Item[]>();
    for (const i of all) {
      const g = group(i, now);
      byGroup.set(g, [...(byGroup.get(g) ?? []), i]);
    }
    const todayLoad = [...(byGroup.get('today') ?? []), ...(byGroup.get('late') ?? [])].reduce((s, i) => s + i.estimate, 0);
    host.innerHTML = `
      <div class="page-head"><h2 class="module-heading">${icons.calendar} ${t('tasks.ajanda')}</h2>
        ${canSwitch(host) ? viewSwitch('list') : ''}<span class="spacer"></span>
        <button type="button" class="btn small" id="addOccasion">${icons.gift} ${t('occasions.ozel_gun_ekle')}</button>
        <button type="button" class="btn small" id="googleImport" aria-label="${esc(t('occasions.googledan_aktar'))}" title="${esc(t('occasions.googledan_aktar'))}">${icons.upload}<span class="hide-narrow">${t('occasions.googledan_aktar')}</span></button>
        <button type="button" class="btn small" data-export aria-label="${esc(t('agenda.takvime_aktar'))}" title="${esc(t('agenda.takvime_aktar_aciklama'))}">${icons.download}<span class="hide-narrow">${esc(t('agenda.takvime_aktar'))}</span></button>
        <label class="check-row"><input type="checkbox" id="showDone" ${showDone ? 'checked' : ''}> ${t('tasks.tamamlananlari_goster')}</label></div>
      ${notificationsAsk() ? `<div class="banner">${icons.bell}<span>${t('tasks.bildirim_aciklama')}</span><button class="btn primary" id="allow">${t('tasks.bildirimleri_ac')}</button></div>` : ''}
      ${counts.size > 2 ? `<div class="chips agenda-shows" role="tablist">${SHOWS.filter(([k]) => counts.get(k))
        .map(([k, l]) => `<button type="button" role="tab" class="chip ${show === k ? 'on' : ''}" aria-selected="${show === k}" data-show="${k}">${esc(l())} <span class="count">${counts.get(k)}</span></button>`).join('')}</div>` : ''}
      ${todayLoad ? `<p class="hint">${t('tasks.bugunku_is_yuku', { p0: duration(todayLoad) })}</p>` : ''}
      ${all.length ? GROUPS.filter(([g]) => byGroup.has(g)).map(([g, label]) => `
        <section class="agenda-group ${g}"><h3>${esc(label())} <span class="count">${byGroup.get(g)!.length}</span></h3>
          <ul>${(unfolded.has(g) || byGroup.get(g)!.length <= FOLD + 2 ? byGroup.get(g)! : byGroup.get(g)!.slice(0, FOLD)).map((i) => `<li data-id="${i.id}" data-kind="${i.kind}" tabindex="0" class="${i.sort === 'occasions' ? 'special' : i.done ? 'done' : ''}">
            ${itemBox(i)}
            <span class="when">${i.due ? esc(timeOf(i.due, i.kind, i.sort === 'occasions' && i.wholeDay)) : ''}</span>
            <button type="button" class="link title">${esc(i.title)}</button>
            <span class="muted where">${esc(i.where)}</span>${i.extra}
          </li>`).join('')}</ul>${!unfolded.has(g) && byGroup.get(g)!.length > FOLD + 2
            ? `<button type="button" class="link more-rows" data-unfold="${g}">${esc(t('folders.daha_fazla_goster', { p0: byGroup.get(g)!.length - FOLD }))}</button>` : ''}</section>`).join('')
        : emptyState(icons.calendar, t('tasks.ajanda_bos'))}`;
  };

  host.addEventListener('click', (e) => {
    if ((e.target as Element).closest('[data-export]')) return void import('./agenda-export').then((m) => m.exportAgenda());
    const target = e.target as HTMLElement;
    if (target.id === 'allow') return void enableNotifications().then(render);
    const view = target.closest<HTMLElement>('[data-view]')?.dataset.view;
    if (view) {
      if (view === 'list') return;
      localStorage.setItem(VIEW_KEY, view);
      location.hash = '#/calendar';
      return;
    }
    const chip = target.closest<HTMLElement>('[data-show]');
    if (chip) {
      show = chip.dataset.show as Show;
      localStorage.setItem('remi.agenda.show', show);
      return render();
    }
    const unfold = target.closest<HTMLElement>('[data-unfold]');
    if (unfold) {
      unfolded.add(unfold.dataset.unfold!);
      return render();
    }
    if (target.closest('#addOccasion')) return void import('./occasions').then((m) => m.openOccasionEditor());
    if (target.closest('#googleImport')) return void import('./occasions').then((m) => m.openGoogleImport());
    if (target.id === 'showDone') {
      showDone = (target as HTMLInputElement).checked;
      return render();
    }
    const row = target.closest<HTMLElement>('li[data-id]');
    if (!row) return;
    const id = row.dataset.id!;
    if (row.dataset.kind === 'todo') {
      const n = notes.find((x) => x.id === id);
      if (!n) return;
      if (target.matches('[data-done]')) return completeTodo(n, (target as HTMLInputElement).checked);
      if (!target.closest('input')) openAgendaItem({ id, kind: 'todo' }, notes, plans);
      return;
    }
    const p = plans.find((x) => x.id === id);
    if (!p) return;
    if (target.matches('[data-done]')) return void background(save('plans', withDone(p, (target as HTMLInputElement).checked)));
    if (!target.closest('input')) openAgendaItem({ id, kind: p.type === 'card' ? 'card' : 'milestone' }, notes, plans);
  });
  host.addEventListener('keydown', (e) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>('li[data-id]');
    if (e.key === 'Enter' && row && e.target === row) row.querySelector<HTMLElement>('.title')?.click();
  });

  const stops = [
    watch<NoteDoc>('notes', (d) => {
      notes = d;
      render();
    }),
    watch<Plan>('plans', (d) => {
      plans = d;
      render();
    }),
  ];
  const tick = window.setInterval(() => {
    if (!host.contains(document.activeElement)) render();
  }, 60_000);
  render();
  return {
    stop: () => {
      stops.forEach((s) => s());
      clearInterval(tick);
    },
    refresh: render,
    searchPlaceholder: t('tasks.ajandada_ara'),
  };
};
