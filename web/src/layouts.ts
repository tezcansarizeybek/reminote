// Named arrangements of widgets, kept with the account (collection 'layouts'): what the home screen shows and,
// in the desktop app, where the widgets on the desktop stand. Each device picks the one it wants.

import { desktop, type Arrangement } from './desktop';
import { readLayout, type Known, type Placed } from './home-layout';
import { locale, t } from './i18n';
import { icons } from './icons';
import { currentUid, draft, remove, save, watch, type Doc } from './sync';
import { ask, background, dialog, esc, formDialog, toast, val } from './ui';

type Layout = Doc & { name: string; home: Placed[]; desktop: Arrangement | null };

/** What the home screen lends to the dialog. */
export type HomeScreen = { known: Known[]; now(): Placed[]; show(next: Placed[]): void };

function asLayout(d: Doc, known: Known[]): Layout | null {
  if (typeof d.name !== 'string' || !Array.isArray(d.home)) return null;
  const there = d.desktop as Arrangement | null | undefined;
  return {
    ...d, name: d.name, home: readLayout(JSON.stringify(d.home), known),
    desktop: there && Array.isArray(there.widgets) && Array.isArray(there.screens) ? there : null,
  };
}

/** The one last applied or saved on this device. */
const chosenKey = () => `remi.layout.${currentUid()}`;
const chosen = () => { try { return localStorage.getItem(chosenKey()); } catch { return null; } };
const choose = (id: string) => { try { localStorage.setItem(chosenKey(), id); } catch { /* This visit only. */ } };

export function openLayouts(home: HomeScreen) {
  const widgets = desktop?.widgets;
  let list: Layout[] = [];
  const dlg = dialog(`<div class="layouts"><header><h2>${esc(t('layouts.duzenler'))}</h2><button type="button" class="icon-btn" data-close aria-label="${esc(t('create.kapat'))}">${icons.close}</button></header>
    <div class="layouts-body"><p class="hint">${esc(t('layouts.ipucu'))}</p><ul></ul>
      <form class="w-add"><input name="name" maxlength="60" required autocomplete="off" placeholder="${esc(t('layouts.ad'))}" aria-label="${esc(t('layouts.ad'))}"><button class="btn primary">${esc(t('layouts.kaydet'))}</button></form>
      ${widgets?.grid ? `<label class="layouts-grid" hidden><input type="checkbox" name="grid"><span>${esc(t('layouts.izgara'))}</span></label>` : ''}</div></div>`);
  const ul = dlg.querySelector('ul')!, form = dlg.querySelector('form')!;

  const draw = () => {
    ul.innerHTML = list.map((l) => {
      const button = (act: string, icon: string, label: string) =>
        `<button type="button" class="icon-btn" data-do="${act}" title="${esc(label)}" aria-label="${esc(`${label}: ${l.name}`)}">${icon}</button>`;
      return `<li data-id="${esc(l.id)}"${l.id === chosen() ? ' class="on"' : ''}><div><b>${esc(l.name)}</b>
          <small>${esc(t('layouts.ozet', { p0: l.home.length, p1: l.desktop?.widgets.length ?? 0 }))}${l.id === chosen() ? ` · ${esc(t('layouts.bu_cihazda'))}` : ''}</small></div>
        <button type="button" class="btn" data-do="apply">${esc(t('layouts.uygula'))}</button>
        <span>${button('update', icons.save, t('layouts.guncelle'))}${button('rename', icons.edit, t('folders.yeniden_adlandir'))}${button('delete', icons.trash, t('home.kaldir'))}</span></li>`;
    }).join('');
  };
  const stop = watch<Doc>('layouts', (docs) => {
    list = docs.map((d) => asLayout(d, home.known)).filter((l): l is Layout => !!l).sort((a, b) => a.name.localeCompare(b.name, locale()));
    draw();
  });
  dlg.addEventListener('close', stop);

  const current = async () => ({ home: home.now(), desktop: (await widgets?.arrangement?.()) ?? null });

  async function apply(l: Layout) {
    // One saved in a browser says nothing about the desktop: that stays as it is.
    if (l.desktop && widgets?.arrange) {
      const known = l.desktop.widgets.filter((w) => home.known.some((k) => k.id === w.id));
      if (known.length) await widgets.arrange({ ...l.desktop, widgets: known });
    }
    home.show(l.home);
    choose(l.id);
    draw();
    toast(t('layouts.uygulandi', { p0: l.name }));
  }
  async function update(l: Layout) {
    const now = await current();
    await save('layouts', { ...l, home: now.home, desktop: now.desktop ?? l.desktop });
    choose(l.id);
    draw();
  }

  dlg.addEventListener('click', async (e) => {
    const button = (e.target as Element).closest<HTMLElement>('button');
    if (button?.dataset.close !== undefined) return dlg.close();
    const l = list.find((x) => x.id === button?.closest<HTMLElement>('li')?.dataset.id);
    if (!l) return;
    const what = button!.dataset.do;
    if (what === 'apply') background(apply(l), t('layouts.uygulanamadi'));
    else if (what === 'update') {
      if (await ask(t('layouts.guncelle_soru', { p0: l.name }))) background(update(l));
    } else if (what === 'delete') {
      if (await ask(t('layouts.sil_soru', { p0: l.name }), { danger: true })) background(remove('layouts', l.id, l), t('expenses.silinemedi'));
    } else if (what === 'rename') {
      formDialog({
        title: t('folders.yeniden_adlandir'),
        body: `<input name="name" maxlength="60" required value="${esc(l.name)}" aria-label="${esc(t('layouts.ad'))}">`,
        onSubmit: (f) => {
          const name = val(f, 'name');
          if (!name) return false;
          if (name !== l.name) background(save('layouts', { ...l, name }));
        },
      });
    }
  });
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const name = val(form, 'name');
    if (!name) return;
    background(current().then(async (now) => {
      const made = draft<Layout>('layouts', { name, ...now });
      choose(made.id);
      await save('layouts', made);
      form.reset();
    }));
  });

  const grid = dlg.querySelector<HTMLInputElement>('[name=grid]');
  if (grid) {
    void widgets!.grid!().then((on) => { grid.checked = on; grid.closest('label')!.hidden = false; });
    grid.addEventListener('change', () => background(widgets!.grid!(grid.checked)));
  }
}
