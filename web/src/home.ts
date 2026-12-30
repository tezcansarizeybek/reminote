// The home screen: widgets the user orders, widens, adds and takes away. What is shown is kept per device,
// since a phone and a wide screen want different things.

import './home.css';
import { offerLink } from './ads';
import { desktop } from './desktop';
import { nextSize, moved, readLayout, reordered, type Placed } from './home-layout';
import { widgets } from './home-widgets';
import { locale, t } from './i18n';
import { icons } from './icons';
import { openLayouts } from './layouts';
import { enableReorder } from './reorder';
import type { Route } from './routes';
import { currentUid } from './sync';
import { ask, background, dialog, esc } from './ui';
import type { Widget, WidgetContext } from './widget';
import { greeting } from './widgets-sky';

/** The grid's row and the space between widgets, in pixels (home.css has them too). */
const ROW = 4, GAP = 16;
const context: WidgetContext = { alone: false, go: (hash) => { location.hash = hash; } };
const key = () => `remi.home.${currentUid()}`;
const stored = () => {
  try {
    return localStorage.getItem(key());
  } catch {
    return null;
  }
};

export const mountHome: Route = (host) => {
  const known = widgets();
  const byId = new Map(known.map((w) => [w.id, w]));
  let layout: Placed[] = readLayout(stored(), known);
  let editing = false;
  /** Widgets shown on the computer's desktop. */
  let outside: string[] = [];
  const shown = new Map<string, { el: HTMLElement; stop: () => void }>();

  host.innerHTML = `<div class="home-bar"><h1><span data-greeting></span><small data-today></small></h1><div class="home-tools"></div></div>${offerLink()}
    <p class="hint home-hint" hidden>${esc(t('home.duzenleme_ipucu'))}</p><div class="home-grid" data-drop="grid"></div>`;
  const bar = host.querySelector<HTMLElement>('.home-tools')!, hint = host.querySelector<HTMLElement>('.home-hint')!, grid = host.querySelector<HTMLElement>('.home-grid')!;

  // Each widget is as tall as what it holds and the next ones move up beside it, so a short one leaves no hole.
  const fit = (el: HTMLElement) => { el.style.gridRowEnd = `span ${Math.ceil((el.offsetHeight + GAP) / ROW)}`; };
  const sizes = new ResizeObserver((entries) => entries.forEach((e) => fit(e.target as HTMLElement)));

  const greet = () => {
    host.querySelector('[data-greeting]')!.textContent = greeting();
    host.querySelector('[data-today]')!.textContent = new Date().toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long' });
  };

  const keep = (next: Placed[], full = true) => {
    layout = next;
    try {
      localStorage.setItem(key(), JSON.stringify(layout));
    } catch { /* This visit only. */ }
    if (full) draw();
  };

  function make(w: Widget) {
    const el = document.createElement('section');
    el.className = `widget${w.bare ? ' bare' : ''}`;
    el.dataset.id = w.id;
    el.setAttribute('aria-label', w.label());
    el.innerHTML = `<header class="widget-head"></header><div class="widget-body"></div>`;
    sizes.observe(el);
    return { el, stop: w.mount(el.querySelector<HTMLElement>('.widget-body')!, context) };
  }

  function head(w: Widget, at: number) {
    const name = `${w.icon}<span>${esc(w.label())}</span>`;
    if (!editing) return `<h2>${w.href ? `<a href="${w.href}">${name}</a>` : name}</h2>${w.add ? `<button type="button" class="icon-btn" data-do="add" aria-label="${esc(`${t('admin.ekle')}: ${w.label()}`)}">${icons.plus}</button>` : ''}`;
    const button = (act: string, icon: string, label: string, off = false, on = false) =>
      `<button type="button" class="icon-btn${on ? ' on' : ''}" data-do="${act}" title="${esc(label)}" aria-label="${esc(`${label}: ${w.label()}`)}" ${off ? 'disabled' : ''}>${icon}</button>`;
    return `<h2><span class="grip" data-drag-handle>${icons.grip}</span>${name}</h2><span class="widget-tools">
      ${button('back', icons.back, t('home.one_al'), at === 0)}${button('forward', `<span class="flip">${icons.back}</span>`, t('home.arkaya_al'), at === layout.length - 1)}
      ${button('size', icons.widen, t('home.genislik'))}${desktop?.widgets ? button('desktop', icons.monitor, outside.includes(w.id) ? t('home.masaustunden_kaldir') : t('home.masaustunde_goster'), false, outside.includes(w.id)) : ''}
      ${button('remove', icons.close, t('home.kaldir'))}</span>`;
  }

  function draw() {
    for (const [id, s] of shown) {
      if (layout.some((p) => p.id === id)) continue;
      s.stop();
      sizes.unobserve(s.el);
      s.el.remove();
      shown.delete(id);
    }
    layout.forEach((p, i) => {
      const w = byId.get(p.id)!;
      if (!shown.has(p.id)) shown.set(p.id, make(w));
      const { el } = shown.get(p.id)!;
      el.dataset.size = String(p.size);
      el.querySelector('.widget-head')!.innerHTML = head(w, i);
      el.querySelector<HTMLElement>('.widget-body')!.inert = editing;
      if (grid.children[i] !== el) grid.insertBefore(el, grid.children[i] ?? null);
    });
    host.classList.toggle('home-editing', editing);
    hint.hidden = !editing;
    // The clock says the day already.
    host.querySelector<HTMLElement>('[data-today]')!.hidden = layout.some((p) => p.id === 'clock');
    bar.innerHTML = editing
      ? `<button type="button" class="btn" data-home="add">${icons.plus}${esc(t('home.widget_ekle'))}</button><button type="button" class="btn" data-home="reset">${icons.undo}<span class="hide-narrow">${esc(t('home.varsayilana_don'))}</span></button><button type="button" class="btn primary" data-home="done">${icons.check}${esc(t('home.bitti'))}</button>`
      : `<button type="button" class="btn quiet" data-home="layouts" aria-label="${esc(t('layouts.duzenler'))}">${icons.overview}<span class="hide-narrow">${esc(t('layouts.duzenler'))}</span></button><button type="button" class="btn quiet" data-home="edit" aria-label="${esc(t('home.duzenle'))}">${icons.settings}<span class="hide-narrow">${esc(t('home.duzenle'))}</span></button>`;
    if (!layout.length && !editing) bar.querySelector<HTMLElement>('[data-home="edit"]')!.classList.add('primary');
  }

  const showOutside = async (w: Widget, open: boolean) => {
    outside = await desktop!.widgets!.set(w.id, open, w.window);
    draw();
  };

  /** Everything there is, with what is on the home screen and on the desktop ticked. */
  function pick() {
    const dlg = dialog(`<div class="widget-picker"><header><h2>${esc(t('home.widget_ekle'))}</h2><button type="button" class="icon-btn" data-close aria-label="${esc(t('create.kapat'))}">${icons.close}</button></header><div></div></div>`, 'wide');
    const list = dlg.querySelector<HTMLElement>('.widget-picker > div')!;
    const fill = () => {
      list.innerHTML = known.map((w) => {
        const here = layout.some((p) => p.id === w.id), there = outside.includes(w.id);
        return `<div class="widget-choice"><span class="m-icon">${w.icon}</span><b>${esc(w.label())}</b>
          <span><button type="button" class="chip${here ? ' on' : ''}" data-here="${w.id}" aria-pressed="${here}">${here ? icons.check : icons.plus}${esc(t('home.ana_sayfa'))}</button>
          ${desktop?.widgets ? `<button type="button" class="chip${there ? ' on' : ''}" data-there="${w.id}" aria-pressed="${there}">${there ? icons.check : icons.monitor}${esc(t('home.masaustu'))}</button>` : ''}</span></div>`;
      }).join('');
    };
    fill();
    dlg.addEventListener('click', (e) => {
      const target = (e.target as Element).closest<HTMLElement>('button');
      if (!target) return;
      if (target.dataset.close !== undefined) return dlg.close();
      const { here, there } = target.dataset;
      const again = () => {
        fill();
        list.querySelector<HTMLElement>(here ? `[data-here="${here}"]` : `[data-there="${there}"]`)?.focus();
      };
      if (here) {
        const w = byId.get(here)!;
        keep(layout.some((p) => p.id === here) ? layout.filter((p) => p.id !== here) : [...layout, { id: here, size: w.size }]);
        again();
      } else if (there) background(showOutside(byId.get(there)!, !outside.includes(there)).then(again));
    });
  }

  const listeners = new AbortController();
  host.addEventListener('click', (e) => {
    const target = e.target as Element;
    const act = target.closest<HTMLElement>('[data-home]')?.dataset.home;
    if (act === 'add') return pick();
    if (act === 'layouts') return openLayouts({ known, now: () => layout, show: keep });
    if (act === 'reset') {
      void ask(t('home.varsayilana_don_soru'), { danger: true }).then((ok) => {
        if (ok) keep(readLayout(null, known));
      });
      return;
    }
    if (act) {
      editing = act === 'edit';
      draw();
      return bar.querySelector<HTMLElement>('[data-home="done"], [data-home="edit"]')?.focus();
    }
    const button = target.closest<HTMLElement>('.widget-head [data-do]');
    const id = button?.closest<HTMLElement>('[data-id]')?.dataset.id;
    const w = id && byId.get(id);
    if (!w) return;
    const what = button!.dataset.do!;
    if (what === 'add') return w.add!(context);
    if (what === 'desktop') return void background(showOutside(w, !outside.includes(w.id)));
    keep(what === 'remove' ? layout.filter((p) => p.id !== w.id)
      : what === 'size' ? layout.map((p) => (p.id === w.id ? { ...p, size: nextSize(p.size) } : p))
      : moved(layout, w.id, what === 'back' ? -1 : 1));
    // The header is drawn anew: the keyboard stays where it was.
    const again = shown.get(w.id)?.el.querySelector<HTMLButtonElement>(`[data-do="${what}"]`);
    (again?.disabled ? shown.get(w.id)?.el.querySelector<HTMLButtonElement>('[data-do]:not(:disabled)') : again)?.focus();
  }, { signal: listeners.signal });
  enableReorder(host, { enabled: () => editing, handle: '[data-drag-handle]', onDrop: ({ order }) => keep(reordered(layout, order)) });

  // Changed in another window of the app.
  addEventListener('storage', (e) => {
    if (e.key !== key() || editing) return;
    layout = readLayout(stored(), known);
    draw();
  }, { signal: listeners.signal });
  const news = (list: string[]) => { outside = list; if (editing) draw(); };
  void desktop?.widgets?.list().then(news);
  const stopNews = desktop?.widgets?.onChanged(news);

  greet();
  draw();
  const minute = setInterval(greet, 60_000);
  return {
    stop: () => {
      clearInterval(minute);
      listeners.abort();
      stopNews?.();
      sizes.disconnect();
      shown.forEach((s) => s.stop());
      shown.clear();
    },
  };
};
