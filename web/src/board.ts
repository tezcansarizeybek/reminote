import './board.css';
import { desktop } from './desktop';
import { focusSettings, focusState, phaseLabel, toggleFocus } from './focus';
import { clock, remainingMs } from './focus-timer';
import { locale, t } from './i18n';
import { icons } from './icons';
import { completeTodo, noteTitle, openNoteEditor } from './notes';
import { routes } from './routes';
import { currentUid, watch, type NoteDoc } from './sync';
import { esc, fmtDate } from './ui';

routes.board = (host, { query }) => {
  const widgets = {
    todo: [icons.todo, t('notes.gorevler')],
    focus: [icons.timer, t('nav.odak')],
    note: [icons.note, t('recipes.notlar')],
    links: [icons.grid, t('home.kisayollar')],
  };
  type Key = keyof typeof widgets;
  const key = 'remi.board.' + currentUid();
  let order = Object.keys(widgets) as Key[];
  try {
    const saved = JSON.parse(localStorage.getItem(key) || '[]');
    if (Array.isArray(saved) && saved.length === order.length && order.every(k => saved.includes(k))) order = saved;
  } catch { /* Use defaults if local storage is unavailable. */ }
  let docs: NoteDoc[] = [];
  let editing = false;
  const links = [
    ['agenda', icons.calendar, t('tasks.ajanda')], ['planning', icons.kanban, t('planning.panolar')],
    ['files', icons.folder, t('nav.dosyalar')], ['summary', icons.chart, t('nav.ozet')],
    ['meals', icons.utensils, t('nav.yemek_plani')], ['recipes', icons.book, t('home.tarifler')],
  ];
  host.innerHTML = `<div class="desk">
    <div class="desk-banner"><div><strong></strong><div></div></div>
      <button class="btn small" data-arrange></button></div>
    <div class="desk-grid"></div></div>`;
  const get = (selector: string) => host.querySelector<HTMLElement>(selector)!;
  const time = new Intl.DateTimeFormat(locale(), { hour: '2-digit', minute: '2-digit' });
  const date = new Intl.DateTimeFormat(locale(), { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
  function tick() {
    const now = new Date();
    get('.desk-banner strong').textContent = time.format(now);
    get('.desk-banner strong + div').textContent = date.format(now);
    const state = focusState();
    get('.desk-time').textContent = clock(remainingMs(state, focusSettings(), now.getTime()));
    get('[data-phase]').textContent = phaseLabel(state.phase);
    get('[data-toggle]').textContent = t(state.status === 'running' ? 'focus.pause' : state.status === 'paused' ? 'focus.resume' : 'focus.start');
  }
  function lists() {
    const term = query().trim().toLocaleLowerCase(locale());
    for (const kind of ['note', 'todo'] as const) {
      const rows = docs.filter(n => n.kind === kind && !n.is_done &&
        (!term || (n.title + ' ' + n.content).toLocaleLowerCase(locale()).includes(term)));
      rows.sort((a,b) => Number(b.is_pinned) - Number(a.is_pinned) ||
        (kind === 'todo' ? (a.due_at || 'z').localeCompare(b.due_at || 'z') : 0) ||
        b.updated_at.localeCompare(a.updated_at));
      get('[data-list=' + kind + ']').innerHTML = rows.slice(0, 5).map(n =>
        `<div class="desk-row">
          ${kind === 'todo' ? `<input type="checkbox" data-done="${esc(n.id)}" aria-label="${esc(t('notes.tamamlandi') + ' · ' + noteTitle(n))}">` : ''}
          <button data-open="${esc(n.id)}">${n.is_pinned ? icons.pin : ''}${esc(noteTitle(n))}</button>
          ${n.due_at ? `<small>${esc(fmtDate(n.due_at, false))}</small>` : ''}
        </div>`).join('') || `<p class="hint">${esc(t('home.liste_bos'))}</p>`;
    }
  }
  function draw() {
    get('[data-arrange]').innerHTML = editing ? icons.check + esc(t('ai.kaydet')) : icons.settings + esc(t('planning.panoyu_duzenle'));
    get('.desk-grid').innerHTML = order.map((k,i) => {
      const [icon,label] = widgets[k];
      const content = k === 'focus' ? `<a href="#/focus"><span data-phase></span><strong class="desk-time"></strong></a>
          <button class="btn primary" data-toggle></button>`
        : k === 'links' ? `<div class="desk-actions">${desktop?.kind === 'main' ? `<a href="#/tools/convert">${icons.image} ${esc(t('files.convert'))}</a>` : ''}<a href="#/tools">${icons.grid}${esc(t('nav.tools'))}</a>
          ${links.map(([p,s,l]) => `<a href="#/${p}">${s}${esc(l)}</a>`).join('')}</div>`
        : `<div data-list="${k}"></div><button class="btn small" data-add="${k}">${icons.plus}${esc(t(k === 'note' ? 'shortcuts.yeni_not' : 'shortcuts.yeni_gorev'))}</button>`;
      return `<section class="desk-${k}" data-index="${i}" draggable="${editing}"><h2>${icon}${esc(label)}
        ${editing ? `<span><button class="icon-btn" data-move="${i}" data-step="-1" aria-label="${esc(t('calendar.onceki'))}" ${i ? '' : 'disabled'}>${icons.back}</button>
        <button class="icon-btn" data-move="${i}" data-step="1" aria-label="${esc(t('calendar.sonraki'))}" ${i === order.length-1 ? 'disabled' : ''}>${icons.chevron}</button></span>` : ''}</h2>${content}</section>`;
    }).join('');
    lists();
    tick();
  }
  let dragging: HTMLElement | null = null;
  const card = (event: DragEvent) => (event.target as Element).closest<HTMLElement>('section[data-index]');
  host.addEventListener('dragstart', e => {
    if (!editing || !e.dataTransfer) return;
    dragging = card(e);
    if (dragging) {
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('text/plain', dragging.dataset.index!);
    }
  });
  host.addEventListener('dragover', e => {
    if (dragging && card(e)) e.preventDefault();
  });
  host.addEventListener('dragend', () => { dragging = null; });
  host.addEventListener('drop', e => {
    const target = card(e);
    if (!dragging || !target) return;
    e.preventDefault();
    const [item] = order.splice(Number(dragging.dataset.index), 1);
    order.splice(Number(target.dataset.index), 0, item);
    dragging = null;
    draw();
  });
  host.addEventListener('click', e => {
    const button = (e.target as Element).closest('button,input');
    if (!(button instanceof HTMLElement)) return;
    const d = button.dataset;
    if (d.arrange !== undefined) {
      editing = !editing;
      if (!editing) {
        try { localStorage.setItem(key, JSON.stringify(order)); } catch { /* Session only. */ }
      }
      draw();
    } else if (d.move !== undefined) {
      const i = Number(d.move), j = i + Number(d.step);
      [order[i], order[j]] = [order[j], order[i]];
      draw();
    } else if (d.toggle !== undefined) { toggleFocus(); tick(); }
    else if (d.add) void openNoteEditor(null, d.add === 'note' ? 'note' : 'todo');
    else {
      const n = docs.find(n => n.id === (d.done || d.open));
      if (n && d.done) completeTodo(n, true);
      else if (n) void openNoteEditor(n);
    }
  });
  draw();
  const stop = watch<NoteDoc>('notes', rows => { docs = rows; lists(); });
  const timer = setInterval(tick, 1000);
  return { refresh: lists, stop() { stop(); clearInterval(timer); } };
};
