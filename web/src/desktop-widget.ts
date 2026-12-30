// One widget in a window of its own on the computer's desktop. Anything that needs room opens in the main window.

import './home.css';
import { desktop } from './desktop';
import { widgets } from './home-widgets';
import { t } from './i18n';
import { icons } from './icons';
import { esc, toast } from './ui';
import type { WidgetContext } from './widget';

export function mountDesktopWidget(app: HTMLElement): () => void {
  const w = widgets().find((x) => x.id === desktop!.widget);
  const context: WidgetContext = { alone: true, go: (hash) => void desktop!.show(hash) };
  app.innerHTML = `<section class="widget alone${w?.bare ? ' bare' : ''}" data-id="${esc(w?.id ?? '')}"><header class="widget-head">
      <h2>${w ? `${w.icon}<span>${esc(w.label())}</span>` : ''}</h2><span class="widget-tools">
      ${w?.add ? `<button type="button" class="icon-btn" data-do="add" aria-label="${esc(t('admin.ekle'))}">${icons.plus}</button>` : ''}
      <button type="button" class="icon-btn" data-do="open" title="${esc(t('palette.reminoteu_ac'))}" aria-label="${esc(t('palette.reminoteu_ac'))}">${icons.external}</button>
      <button type="button" class="icon-btn" data-do="pin"></button>
      <button type="button" class="icon-btn" data-do="close" title="${esc(t('home.masaustunden_kaldir'))}" aria-label="${esc(t('home.masaustunden_kaldir'))}">${icons.close}</button></span></header>
    <div class="widget-body"></div></section>`;
  const card = app.querySelector<HTMLElement>('.widget')!, pin = app.querySelector<HTMLElement>('[data-do="pin"]')!;
  // Pinned: it can be neither moved, resized nor closed until it is let go.
  const showPin = (on: boolean) => {
    card.classList.toggle('fixed', on);
    pin.innerHTML = on ? icons.pinOff : icons.pin;
    pin.title = on ? t('notes.sabitlemeyi_kaldir') : t('notes.sabitle');
    pin.setAttribute('aria-label', pin.title);
  };
  showPin(false);
  void desktop!.pinned().then(showPin);
  const click = (e: Event) => {
    const target = e.target as Element, act = target.closest<HTMLElement>('[data-do]')?.dataset.do;
    if (act === 'add') w?.add?.(context);
    else if (act === 'open') context.go(w?.href ?? '#/');
    else if (act === 'pin') {
      const on = !card.classList.contains('fixed');
      void desktop!.pin(on).then(() => showPin(on));
    } else if (act === 'close') {
      const widgets = desktop!.widgets!;
      // New shells close by the window's own label (works for pinned and legacy ids); older ones use the id.
      const done = widgets.close
        ? widgets.close()
        : widgets.set(desktop!.widget!, false, [0, 0]);
      void Promise.resolve(done).catch(() => toast(t('expenses.silinemedi')));
    }
    const link = target.closest<HTMLAnchorElement>('a[href^="#/"]');
    if (!link) return;
    e.preventDefault();
    context.go(link.getAttribute('href')!);
  };
  app.addEventListener('click', click);
  const stop = w?.mount(app.querySelector<HTMLElement>('.widget-body')!, context);
  return () => {
    stop?.();
    app.removeEventListener('click', click);
  };
}
