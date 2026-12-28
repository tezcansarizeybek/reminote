// The widgets that show records: notes, tasks, the agenda, shopping, meals, the fridge, special days and a month.

import { agendaItems, openAgendaItem, type AgendaItem } from './agenda';
import { addDays, dayKey, firstDayOfWeek, monthGrid, occurrences, type Repeat } from './calendar-grid';
import { colorClass } from './colors';
import { mountPinnedCounters, openCounterEditor } from './counters';
import { overdue } from './due';
import { daysLeft } from './food';
import type { FridgeItem } from './fridge';
import { mountHabitStrip, openHabitEditor } from './habits';
import { locale, t } from './i18n';
import { icons } from './icons';
import { slotLabel, SLOTS, type Meal } from './meals';
import { completeTodo, noteTitle, openNoteEditor } from './notes';
import { withDone, type Plan } from './planning';
import { plainText } from './preview';
import { addToShopping, type ShoppingItem } from './shopping';
import { currentUid, draft, loadPreview, save, watch, type NoteDoc } from './sync';
import { background, esc, fmtDate, qty, toast } from './ui';
import { empty, every, once, type Widget, type WidgetContext } from './widget';

const ROWS = 6;

/** Opens a note where there is room for the editor. */
const openNote = (n: NoteDoc, ctx: WidgetContext) =>
  ctx.alone ? ctx.go(`#/${n.kind === 'todo' ? 'tasks' : 'notes'}/${n.id}`) : void openNoteEditor(n);
const newNote = (kind: 'note' | 'todo') => (ctx: WidgetContext) =>
  ctx.alone ? ctx.go(`#/${kind === 'todo' ? 'tasks' : 'notes'}/new`) : void openNoteEditor(null, kind);

const relativeDay = (days: number) => new Intl.RelativeTimeFormat(locale(), { numeric: 'auto' }).format(days, 'day');
const daysUntil = (iso: string) => {
  const a = new Date(), b = new Date(iso);
  return Math.round((Date.UTC(b.getFullYear(), b.getMonth(), b.getDate()) - Date.UTC(a.getFullYear(), a.getMonth(), a.getDate())) / 86_400_000);
};

function on<K extends keyof HTMLElementEventMap>(host: HTMLElement, type: K, run: (e: HTMLElementEventMap[K]) => void) {
  host.addEventListener(type, run);
  return () => host.removeEventListener(type, run);
}

export const habits: Widget = {
  id: 'habits', icon: icons.habit, label: () => t('nav.aliskanliklar'), size: 2, start: true, window: [380, 210], href: '#/habits',
  add: (ctx) => (ctx.alone ? ctx.go('#/habits') : openHabitEditor()),
  mount: (host) => mountHabitStrip(host),
};

export const counters: Widget = {
  id: 'counters', icon: icons.hourglass, label: () => t('nav.gun_sayaclari'), size: 2, start: true, window: [380, 230], href: '#/counters',
  add: (ctx) => (ctx.alone ? ctx.go('#/counters') : openCounterEditor()),
  mount: (host) => mountPinnedCounters(host),
};

/** My own notes; those of shared spaces are on the notes screen. */
export const notes: Widget = {
  id: 'notes', icon: icons.note, label: () => t('widgets.kisisel_notlar'), size: 2, start: true, window: [380, 480], href: '#/notes',
  add: newNote('note'),
  mount(host, ctx) {
    let list: NoteDoc[] = [];
    const observer = new IntersectionObserver((entries) => {
      for (const { target, isIntersecting } of entries) {
        if (!isIntersecting) continue;
        observer.unobserve(target);
        const n = list.find((item) => item.id === target.getAttribute('data-note'));
        if (!n?._lazy || !n._hasBody) continue;
        void loadPreview(n).then((content) => {
          if (!target.isConnected) return;
          const text = plainText(content.slice(0, 1024)).replace(/\s+/g, ' ').trim().slice(0, 220);
          if (!text || text === noteTitle(n)) return;
          const preview = document.createElement('span');
          preview.className = 'w-note-text';
          preview.textContent = text;
          target.querySelector('small')?.before(preview);
        }).catch(() => {});
      }
    });
    const stops = [
      () => observer.disconnect(),
      watch<NoteDoc>('notes', (docs) => {
        observer.disconnect();
        list = docs.filter((n) => n.kind === 'note' && !n._space)
          .sort((a, b) => Number(b.is_pinned) - Number(a.is_pinned) || b.updated_at.localeCompare(a.updated_at) || a.id.localeCompare(b.id)).slice(0, ROWS);
        host.innerHTML = list.length ? `<div class="w-notes">${list.map((n) => {
          const title = noteTitle(n), text = plainText(n.content).replace(/\s+/g, ' ').trim();
          return `<button type="button" class="w-note note ${colorClass(n.color)}" data-note="${esc(n.id)}"><b>${n.is_pinned ? icons.pin : ''}<span>${esc(title)}</span></b>
            ${text && text !== title ? `<span class="w-note-text">${esc(text.slice(0, 220))}</span>` : ''}<small>${esc(fmtDate(n.updated_at, false))}</small></button>`;
        }).join('')}</div>` : empty(t('notes.henuz_not_yok_ekle_ile_ekleyin'));
        host.querySelectorAll('[data-note]').forEach((el) => observer.observe(el));
      }),
      on(host, 'click', (e) => {
        const id = (e.target as Element).closest<HTMLElement>('[data-note]')?.dataset.note;
        const n = list.find((x) => x.id === id);
        if (n) openNote(n, ctx);
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};

export const todo: Widget = {
  id: 'todo', icon: icons.todo, label: () => t('notes.gorevler'), size: 1, start: true, window: [320, 340], href: '#/tasks',
  add: newNote('todo'),
  mount(host, ctx) {
    let list: NoteDoc[] = [];
    const stops = [
      watch<NoteDoc>('notes', (docs) => {
        const open = docs.filter((n) => n.kind === 'todo' && !n.is_done);
        list = open.sort((a, b) => Number(b.is_pinned) - Number(a.is_pinned) || (a.due_at || 'z').localeCompare(b.due_at || 'z') || b.updated_at.localeCompare(a.updated_at)).slice(0, ROWS);
        host.innerHTML = list.length ? `<ul class="w-list">${list.map((n) => `<li data-row="${esc(n.id)}"><input type="checkbox" aria-label="${esc(`${t('notes.tamamlandi')} · ${noteTitle(n)}`)}">
          <button type="button">${n.is_pinned ? icons.pin : ''}<span>${esc(noteTitle(n))}</span></button>${n.due_at ? `<small>${esc(fmtDate(n.due_at, false))}</small>` : ''}</li>`).join('')}</ul>
          ${open.length > list.length ? `<a class="w-more" href="#/tasks">${esc(t('tasks.openCount', { p0: open.length }))}</a>` : ''}` : empty(t('home.liste_bos'));
      }),
      on(host, 'click', (e) => {
        const target = e.target as Element;
        const n = list.find((x) => x.id === target.closest<HTMLElement>('[data-row]')?.dataset.row);
        if (n && target.closest('input')) completeTodo(n, true);
        else if (n && target.closest('button')) openNote(n, ctx);
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};

export const agenda: Widget = {
  id: 'agenda', icon: icons.calendar, label: () => t('tasks.ajanda'), size: 1, start: true, window: [320, 340], href: '#/agenda',
  mount(host, ctx) {
    let notes: NoteDoc[] = [], plans: Plan[] = [], items: AgendaItem[] = [];
    const draw = once(() => {
      const until = addDays(new Date(), 14).getTime();
      items = agendaItems(notes, plans, false).filter((i) => i.due && Date.parse(i.due) < until)
        .sort((a, b) => a.due!.localeCompare(b.due!) || a.rank - b.rank).slice(0, ROWS + 1);
      let group = '';
      host.innerHTML = items.length ? `<ul class="w-list">${items.map((i) => {
        const days = daysUntil(i.due!), late = overdue(i.due!, i.wholeDay);
        const name = late && days < 0 ? t('tasks.geciken') : relativeDay(days);
        const head = name === group ? '' : `<li class="w-group${late ? ' late' : ''}">${esc(name)}</li>`;
        group = name;
        return `${head}<li data-row="${esc(i.id)}">${i.kind === 'milestone' ? icons.flag : `<input type="checkbox" aria-label="${esc(`${t('notes.tamamlandi')} · ${i.title}`)}">`}
          <button type="button"><span>${esc(i.title)}</span></button>
          <small>${days < 0 ? esc(fmtDate(i.due!, false)) : i.wholeDay ? '' : esc(new Date(i.due!).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' }))}</small></li>`;
      }).join('')}</ul>` : empty(t('widgets.yaklasan_bir_sey_yok'));
    });
    const stops = [
      watch<NoteDoc>('notes', (d) => { notes = d; draw(); }),
      watch<Plan>('plans', (d) => { plans = d; draw(); }),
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
  },
};

export const shopping: Widget = {
  id: 'shopping', icon: icons.cart, label: () => t('food.alisveris'), size: 1, start: true, window: [300, 340], href: '#/shopping',
  mount(host) {
    let list: ShoppingItem[] = [];
    host.innerHTML = `<div data-list></div><form class="w-add"><input name="item" maxlength="120" autocomplete="off" placeholder="${esc(t('create.alisverise_urun_ekle'))}" aria-label="${esc(t('create.alisverise_urun_ekle'))}"><button class="icon-btn" aria-label="${esc(t('admin.ekle'))}">${icons.plus}</button></form>`;
    const box = host.querySelector<HTMLElement>('[data-list]')!;
    const stops = [
      watch<ShoppingItem>('shopping', (docs) => {
        const open = docs.filter((i) => !i.checked).sort((a, b) => b.created_at.localeCompare(a.created_at));
        list = open.slice(0, ROWS);
        box.innerHTML = list.length ? `<ul class="w-list">${list.map((i) => `<li data-row="${esc(i.id)}"><label><input type="checkbox"><span>${esc(i.name)}</span></label><small>${esc(qty(i.quantity, i.unit))}</small></li>`).join('')}</ul>
          ${open.length > list.length ? `<a class="w-more" href="#/shopping">${esc(t('home.shoppingCount', { p0: open.length }))}</a>` : ''}` : empty(t('widgets.liste_bos'));
      }),
      on(host, 'change', (e) => {
        const i = list.find((x) => x.id === (e.target as Element).closest<HTMLElement>('[data-row]')?.dataset.row);
        if (i) background(save('shopping', { ...i, checked: true }));
      }),
      on(host, 'submit', (e) => {
        e.preventDefault();
        const input = (e.target as HTMLFormElement).elements.namedItem('item') as HTMLInputElement;
        const name = input.value.trim();
        input.value = '';
        if (name) background(addToShopping({ name, quantity: null, unit: null }));
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};

/** What is typed stays here until it is saved, also when the user looks at another screen meanwhile. */
let jotted = { uid: null as string | null, text: '' };

export const jot: Widget = {
  id: 'jot', icon: icons.edit, label: () => t('widgets.hizli_not'), size: 1, window: [300, 230],
  mount(host) {
    if (jotted.uid !== currentUid()) jotted = { uid: currentUid(), text: '' };
    host.innerHTML = `<form class="w-jot"><textarea name="text" rows="4" placeholder="${esc(t('widgets.aklindakini_yaz'))}" aria-label="${esc(t('widgets.hizli_not'))}">${esc(jotted.text)}</textarea>
      <button class="btn primary small">${icons.plus}${esc(t('ai.kaydet'))}</button></form>`;
    const area = host.querySelector('textarea')!;
    const keep = () => {
      const content = area.value.trim();
      if (!content) return;
      area.value = jotted.text = '';
      background(save('notes', draft<NoteDoc>('notes', { kind: 'note', content })).then(() => toast(t('widgets.not_kaydedildi'))));
    };
    const stops = [
      on(host, 'input', () => { jotted.text = area.value; }),
      on(host, 'submit', (e) => { e.preventDefault(); keep(); }),
      on(host, 'keydown', (e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); keep(); } }),
    ];
    return () => stops.forEach((s) => s());
  },
};

export const month: Widget = {
  id: 'month', icon: icons.calendarDays, label: () => t('nav.takvim'), size: 1, window: [310, 375], href: '#/calendar',
  mount(host) {
    let notes: NoteDoc[] = [], plans: Plan[] = [], shift = 0;
    const draw = once(() => {
      const now = new Date(), first = new Date(now.getFullYear(), now.getMonth() + shift, 1);
      const start = firstDayOfWeek(locale()), cells = monthGrid(first.getFullYear(), first.getMonth(), start);
      const end = addDays(cells[41], 1), busy = new Map<string, number>();
      for (const i of agendaItems(notes, plans, false)) {
        if (i.due) for (const key of occurrences(i.due, i.repeat as Repeat, cells[0], end)) busy.set(key, (busy.get(key) ?? 0) + 1);
      }
      const today = dayKey(now), short = new Intl.DateTimeFormat(locale(), { weekday: 'narrow' });
      host.innerHTML = `<div class="w-month-head"><button type="button" class="icon-btn" data-step="-1" aria-label="${esc(t('calendar.onceki'))}">${icons.back}</button>
          <b>${esc(first.toLocaleDateString(locale(), { month: 'long', year: 'numeric' }))}</b>
          <button type="button" class="icon-btn flip" data-step="1" aria-label="${esc(t('calendar.sonraki'))}">${icons.back}</button></div>
        <div class="w-month">${cells.slice(0, 7).map((d) => `<small>${esc(short.format(d))}</small>`).join('')}${cells.map((d) => {
          const key = dayKey(d), n = busy.get(key) ?? 0;
          return `<a href="#/calendar" class="${d.getMonth() === first.getMonth() ? '' : 'out '}${key === today ? 'today' : ''}" aria-label="${esc(`${d.toLocaleDateString(locale(), { day: 'numeric', month: 'long' })}${n ? ` · ${t('calendar.kayit_sayisi', { p0: n })}` : ''}`)}">${d.getDate().toLocaleString(locale())}${n ? `<i>${'<i></i>'.repeat(Math.min(3, n))}</i>` : ''}</a>`;
        }).join('')}</div>`;
    });
    const stops = [
      watch<NoteDoc>('notes', (d) => { notes = d; draw(); }),
      watch<Plan>('plans', (d) => { plans = d; draw(); }),
      every(10 * 60_000, draw),
      on(host, 'click', (e) => {
        const step = (e.target as Element).closest<HTMLElement>('[data-step]')?.dataset.step;
        if (step) { shift += Number(step); draw(); }
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};

export const meals: Widget = {
  id: 'meals', icon: icons.utensils, label: () => t('widgets.bugunun_ogunleri'), size: 1, window: [300, 230], href: '#/meals',
  mount(host) {
    let list: Meal[] = [];
    const draw = () => {
      const today = list.filter((m) => m.date === dayKey(new Date())).sort((a, b) => SLOTS.indexOf(a.slot) - SLOTS.indexOf(b.slot));
      host.innerHTML = today.length ? `<ul class="w-list">${today.map((m) => `<li><small class="w-tag">${esc(slotLabel(m.slot))}</small><a href="${m.recipe_id ? `#/recipes/${esc(m.recipe_id)}` : '#/meals'}">${esc(m.title)}</a></li>`).join('')}</ul>`
        : empty(t('widgets.ogun_yok'), `<a class="btn small" href="#/meals">${icons.plus}${esc(t('meals.ogun_ekle'))}</a>`);
    };
    const stops = [watch<Meal>('meals', (d) => { list = d; draw(); }), every(10 * 60_000, draw)];
    return () => stops.forEach((s) => s());
  },
};

export const expiring: Widget = {
  id: 'expiring', icon: icons.refrigerator, label: () => t('fridge.tarihi_yakin'), size: 1, window: [300, 270], href: '#/fridge',
  mount(host) {
    let list: FridgeItem[] = [];
    const draw = () => {
      const soon = list.map((i) => ({ i, left: daysLeft(i.expires_at) })).filter((x) => x.left <= 7).sort((a, b) => a.left - b.left).slice(0, ROWS);
      host.innerHTML = soon.length ? `<ul class="w-list">${soon.map(({ i, left }) => `<li><a href="#/fridge">${esc(i.name)}</a><small class="${left <= 1 ? 'warn' : ''}">${esc(left < 0 ? t('fridge.tarihi_gecti') : left === 0 ? t('fridge.bugun_son') : t('fridge.gun_kaldi', { p0: left }))}</small></li>`).join('')}</ul>` : empty(t('widgets.tarihi_yakin_yok'));
    };
    const stops = [watch<FridgeItem>('fridge', (d) => { list = d; draw(); }), every(10 * 60_000, draw)];
    return () => stops.forEach((s) => s());
  },
};

export const occasions: Widget = {
  id: 'occasions', icon: icons.gift, label: () => t('folders.ozel_gunler'), size: 1, window: [300, 270], href: '#/agenda',
  add: (ctx) => (ctx.alone ? ctx.go('#/agenda') : void import('./occasions').then((m) => m.openOccasionEditor())),
  mount(host, ctx) {
    let list: NoteDoc[] = [];
    const draw = () => {
      host.innerHTML = list.length ? `<ul class="w-list">${list.map((n) => `<li data-row="${esc(n.id)}"><button type="button"><span>${esc(n.title)}</span></button><small>${esc(relativeDay(daysUntil(n.due_at!)))}</small></li>`).join('')}</ul>` : empty(t('widgets.ozel_gun_yok'));
    };
    const stops = [
      watch<NoteDoc>('notes', (docs) => {
        list = docs.filter((n) => n.occasion && n.due_at && !n.is_done).sort((a, b) => a.due_at!.localeCompare(b.due_at!)).slice(0, ROWS);
        draw();
      }),
      every(10 * 60_000, draw),
      on(host, 'click', (e) => {
        const n = list.find((x) => x.id === (e.target as Element).closest<HTMLElement>('[data-row]')?.dataset.row);
        if (n) openNote(n, ctx);
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};
