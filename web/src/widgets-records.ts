// More widgets that show records: tomorrow, what is late, pinned notes, one whole note, boards, spending, a recipe.

import { agendaItems, openAgendaItem, type AgendaItem } from './agenda';
import { addDays, dayKey, occurrences, type Repeat } from './calendar-grid';
import { overdue } from './due';
import { editExpense, type Expense } from './expenses';
import { EXPENSE, isIncome } from './food';
import { locale, t } from './i18n';
import { icons } from './icons';
import { completeTodo, noteTitle } from './notes';
import { withDone, type Plan } from './planning';
import { hydrate, markdownHtml } from './preview';
import type { Recipe } from './recipes';
import { loadNote, save, watch, type NoteDoc } from './sync';
import { background, esc, fmtDate, money } from './ui';
import { degrees, lastWeather, onWeather, skyIcon, skyLabel } from './weather';
import { empty, every, kept, on, once, type Widget, type WidgetContext } from './widget';
import { openNote } from './widgets-lists';

const ROWS = 6;

/** Tasks and cards that `pick` keeps, with a box to tick each off. */
function tasks(host: HTMLElement, ctx: WidgetContext, pick: (all: AgendaItem[]) => AgendaItem[], small: (i: AgendaItem) => string, none: string, before = () => '') {
  let notes: NoteDoc[] = [], plans: Plan[] = [], items: AgendaItem[] = [];
  const draw = once(() => {
    const all = pick(agendaItems(notes, plans, false));
    items = all.slice(0, ROWS);
    host.innerHTML = `${before()}${items.length ? `<ul class="w-list">${items.map((i) => `<li data-row="${esc(i.id)}">${i.kind === 'milestone' ? icons.flag : `<input type="checkbox" aria-label="${esc(`${t('notes.tamamlandi')} · ${i.title}`)}">`}
      <button type="button"><span>${esc(i.title)}</span></button><small>${esc(small(i))}</small></li>`).join('')}</ul>${all.length > ROWS ? `<a class="w-more" href="#/agenda">+${all.length - ROWS}</a>` : ''}` : empty(none)}`;
  });
  const stops = [
    watch<NoteDoc>('notes', (d) => { notes = d; draw(); }),
    watch<Plan>('plans', (d) => { plans = d; draw(); }),
    onWeather(draw),
    every(60_000, () => { if (!host.contains(document.activeElement)) draw(); }),
    on(host, 'click', (e) => {
      const target = e.target as Element;
      const i = items.find((x) => x.id === target.closest<HTMLElement>('[data-row]')?.dataset.row);
      if (!i) return;
      if (target.closest('input')) {
        const n = notes.find((x) => x.id === i.id), p = plans.find((x) => x.id === i.id);
        if (i.kind === 'todo' && n) completeTodo(n, true);
        else if (p) background(save('plans', withDone(p, true)));
      } else if (target.closest('button')) {
        if (ctx.alone) ctx.go('#/agenda');
        else openAgendaItem(i, notes, plans);
      }
    }),
  ];
  return () => stops.forEach((s) => s());
}

export const tomorrow: Widget = {
  id: 'tomorrow', icon: icons.tomorrow, label: () => t('tasks.yarin'), size: 1, window: [310, 320], href: '#/agenda',
  mount(host, ctx) {
    const day = () => addDays(new Date(), 1);
    return tasks(host, ctx, (all) => {
      const from = day(), to = addDays(from, 1);
      return all.filter((i) => i.due && occurrences(i.due, i.repeat as Repeat, from, to).length).sort((a, b) => Number(b.wholeDay) - Number(a.wholeDay) || timeOf(a).localeCompare(timeOf(b)));
    }, (i) => (i.wholeDay ? '' : timeOf(i)), t('widgets.yarin_bos'), () => {
      const w = lastWeather()?.days.find((d) => d.date === dayKey(day()));
      return `<p class="w-tomorrow"><b>${esc(day().toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long' }))}</b>${w ? `<span title="${esc(skyLabel(w.code))}">${skyIcon(w.code)}${degrees(w.high)} / ${degrees(w.low)}</span>` : ''}</p>`;
    });
  },
};
const timeOf = (i: AgendaItem) => new Date(i.due!).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });

export const late: Widget = {
  id: 'late', icon: icons.lateClock, label: () => t('tasks.geciken'), size: 1, window: [310, 300], href: '#/agenda',
  mount: (host, ctx) => tasks(host, ctx, (all) => all.filter((i) => i.due && overdue(i.due, i.wholeDay)).sort((a, b) => a.due!.localeCompare(b.due!)),
    (i) => fmtDate(i.due!, false), t('widgets.geciken_yok')),
};

export const pinned: Widget = {
  id: 'pinned', icon: icons.pin, label: () => t('notes.sabitlenenler'), size: 1, window: [300, 280], href: '#/notes',
  mount(host, ctx) {
    let list: NoteDoc[] = [];
    const stops = [
      watch<NoteDoc>('notes', (docs) => {
        list = docs.filter((n) => n.is_pinned && !n.is_done).sort((a, b) => b.updated_at.localeCompare(a.updated_at)).slice(0, 12);
        host.innerHTML = list.length ? `<ul class="w-list">${list.map((n) => `<li data-row="${esc(n.id)}"><button type="button">${n.kind === 'todo' ? icons.todo : icons.note}<span>${esc(noteTitle(n))}</span></button></li>`).join('')}</ul>` : empty(t('widgets.sabitlenmis_not_yok'));
      }),
      on(host, 'click', (e) => {
        const n = list.find((x) => x.id === (e.target as Element).closest<HTMLElement>('[data-row]')?.dataset.row);
        if (n) openNote(n, ctx);
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};

const chosenNote = kept('onenote', (v) => (typeof v === 'string' ? v : ''));

export const onenote: Widget = {
  id: 'onenote', icon: icons.sticky, label: () => t('widgets.secili_not'), size: 1, window: [320, 360],
  mount(host, ctx) {
    let notes: NoteDoc[] = [], shown = '';
    host.innerHTML = `<select aria-label="${esc(t('widgets.not_sec'))}"></select><div class="md w-page" tabindex="0"></div><div class="w-none"></div>`;
    const select = host.querySelector('select')!, page = host.querySelector<HTMLElement>('.w-page')!, none = host.querySelector<HTMLElement>('.w-none')!;
    const draw = () => {
      const id = chosenNote.get(), n = notes.find((x) => x.id === id);
      select.replaceChildren(new Option(t('widgets.not_sec'), ''), ...notes.map((x) => new Option(noteTitle(x).slice(0, 80), x.id)));
      select.value = n?.id ?? '';
      page.hidden = !n;
      none.innerHTML = n ? '' : empty(t('widgets.not_sec_ipucu'));
      const version = n ? `${n.id} ${n.updated_at}` : '';
      if (version === shown) return;
      shown = version;
      if (!n) return void page.replaceChildren();
      void loadNote(n).then((full) => {
        // Another one may have been chosen, or it was saved again, meanwhile.
        if (shown !== version || !page.isConnected) return;
        page.innerHTML = markdownHtml(full.content);
        page.querySelectorAll('input').forEach((box) => { box.disabled = true; });
        hydrate(page);
      }).catch(() => { if (shown === version) shown = ''; });
    };
    const stops = [
      watch<NoteDoc>('notes', (docs) => {
        notes = docs.filter((n) => n.kind === 'note').sort((a, b) => Number(b.is_pinned) - Number(a.is_pinned) || b.updated_at.localeCompare(a.updated_at));
        draw();
      }),
      chosenNote.watch(draw),
      on(select, 'change', () => { chosenNote.set(select.value); }),
      on(page, 'dblclick', () => {
        const n = notes.find((x) => x.id === chosenNote.get());
        if (n) openNote(n, ctx);
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};

export const boards: Widget = {
  id: 'boards', icon: icons.columnsBoard, label: () => t('widgets.pano_ilerlemesi'), size: 1, window: [300, 280], href: '#/planning',
  mount(host) {
    return watch<Plan>('plans', (plans) => {
      const rows = plans.filter((p) => p.type === 'board').map((b) => {
        const cards = plans.filter((c) => c.type === 'card' && c.board_id === b.id);
        return { b, all: cards.length, done: cards.filter((c) => c.done).length };
        // Those with work left come first.
      }).sort((x, y) => Number(y.done < y.all) - Number(x.done < x.all) || y.b.updated_at.localeCompare(x.b.updated_at)).slice(0, ROWS);
      host.innerHTML = rows.length ? `<ul class="w-system w-boards">${rows.map(({ b, all, done }) => `<li><a href="#/planning/${esc(b.id)}">${esc(b.title)}</a><b>${done} / ${all}</b><div class="bar"><span style="width:${all ? ((done / all) * 100).toFixed(0) : 0}%"></span></div></li>`).join('')}</ul>`
        : empty(t('planning.henuz_pano_yok_kisa'));
    });
  },
};

export const spent: Widget = {
  id: 'spent', icon: icons.receipt, label: () => t('widgets.son_harcamalar'), size: 1, window: [310, 320], href: '#/expenses',
  add: (ctx) => (ctx.alone ? ctx.go('#/expenses') : editExpense(null)),
  mount(host, ctx) {
    let list: Expense[] = [];
    const stops = [
      watch<Expense>('expenses', (docs) => {
        list = docs.filter((x) => !isIncome(x.category) && x.spent_at).sort((a, b) => b.spent_at.localeCompare(a.spent_at)).slice(0, ROWS);
        host.innerHTML = list.length ? `<ul class="w-list w-spent">${list.map((x) => `<li data-row="${esc(x.id)}"><button type="button"><span>${esc(x.note || EXPENSE[x.category] || x.category)}</span></button><small>${esc(fmtDate(x.spent_at, false))}</small><b>${esc(money(Number(x.amount), x.currency))}</b></li>`).join('')}</ul>` : empty(t('home.liste_bos'));
      }),
      on(host, 'click', (e) => {
        const x = list.find((y) => y.id === (e.target as Element).closest<HTMLElement>('[data-row]')?.dataset.row);
        if (x) ctx.alone ? ctx.go('#/expenses') : editExpense(x);
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};

export const recipe: Widget = {
  id: 'recipe', icon: icons.chef, label: () => t('widgets.ne_pissin'), size: 1, window: [300, 280], href: '#/recipes',
  mount(host) {
    let list: Recipe[] = [], step = 0;
    const draw = () => {
      if (!list.length) return void (host.innerHTML = empty(t('widgets.tarif_yok'), `<a class="btn small" href="#/recipes">${icons.book}${esc(t('home.tarifler'))}</a>`));
      // The same one all day, until another is asked for.
      const now = new Date(), day = Math.floor(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / 86_400_000);
      const r = list[(day * 7919 + step) % list.length], image = /^https:\/\//.test(r.image_url ?? '') ? r.image_url! : '';
      host.innerHTML = `<div class="w-recipe"><a href="#/recipes/${esc(r.id)}">${image ? `<img src="${esc(image)}" alt="" loading="lazy" referrerpolicy="no-referrer">` : `<i>${icons.chef}</i>`}<b>${esc(r.title)}</b></a>
        <p class="w-source"><span>${r.total_time_minutes ? esc(t('tasks.dk', { p0: r.total_time_minutes })) : ''}</span>${list.length > 1 ? `<button type="button" class="btn small" data-next>${icons.refresh}${esc(t('widgets.baska'))}</button>` : ''}</p></div>`;
      host.querySelector('img')?.addEventListener('error', (e) => (e.target as Element).remove());
    };
    const stops = [
      watch<Recipe>('recipes', (docs) => { list = docs.filter((r) => r.title).sort((a, b) => a.id.localeCompare(b.id)); draw(); }),
      every(10 * 60_000, draw),
      on(host, 'click', (e) => {
        if (!(e.target as Element).closest('[data-next]')) return;
        step++;
        draw();
        host.querySelector<HTMLElement>('[data-next]')?.focus();
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};
