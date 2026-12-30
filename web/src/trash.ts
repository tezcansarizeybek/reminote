// The trash: deleted records wait here for TRASH_DAYS days, grouped by module, and can be put
// back (into their shared space when this account still has it) or deleted for good.

import { daysLeft, isExpired, TRASH_DAYS } from './backup-logic';
import { moduleLabel, openBackup } from './backup';
import { t } from './i18n';
import { icons } from './icons';
import { haptic } from './native';
import { routes } from './routes';
import { collections, loaded, removeForever, save, spaceName, spacesFor, watch, type Doc, type TrashDoc } from './sync';
import { ask, background, emptyState, esc, fmtDate, toast } from './ui';
import './trash.css';

const purgeExpired = (entries: TrashDoc[]) => {
  const old = entries.filter((e) => isExpired(e.deleted_at));
  old.forEach((e) => background(removeForever('trash', e.id, e)));
  return old.length ? entries.filter((e) => !old.includes(e)) : entries;
};

/** Deletes entries past their time; called once after sign-in. */
export function purgeOldTrash() {
  void loaded<TrashDoc>('trash').then(purgeExpired);
}

/** Puts a record back; resolves false when its space is gone and it came back private. */
async function restore(entry: TrashDoc): Promise<boolean> {
  const space = entry.space && spacesFor(entry.coll).some((s) => s.id === entry.space) ? entry.space : null;
  if (entry.coll === 'docs' && entry.document.attachment) {
    if (space !== entry.space) throw new Error('Missing attachment scope');
    const { fileBlob } = await import('./attachments');
    await fileBlob(String(entry.document.attachment), space);
  }
  // save() also drops the trash copy, without trashing anything.
  await save(entry.coll, { ...(entry.document as Doc), id: entry.record_id, _space: space });
  return space === entry.space;
}

const leftText = (entry: TrashDoc) => {
  const days = daysLeft(entry.deleted_at);
  return days > 0 ? t('trash.gun_sonra_silinecek', { p0: days }) : t('trash.bugun_silinecek');
};

routes['trash'] = (host, ctx) => {
  let entries: TrashDoc[] = [];
  let purged = false;
  const selected = new Set<string>();

  host.innerHTML = `
    <div class="page-head trash-head">
      <h2 class="module-heading">${icons.trash}<span>${esc(t('nav.cop_kutusu'))}</span></h2>
      <button type="button" class="btn" id="trashBackup">${icons.save}<span>${esc(t('trash.yedekleme'))}</span></button>
      <button type="button" class="btn danger" id="trashEmpty">${icons.trash}<span>${esc(t('trash.bosalt'))}</span></button>
    </div>
    <p class="muted trash-hint">${esc(t('trash.aciklama', { p0: TRASH_DAYS }))}</p>
    <div id="trashGroups"></div>`;
  const groups = host.querySelector<HTMLElement>('#trashGroups')!;
  const emptyButton = host.querySelector<HTMLButtonElement>('#trashEmpty')!;

  const bar = document.createElement('div');
  bar.className = 'bulk-bar trash-bulk';
  bar.hidden = true;
  bar.setAttribute('role', 'toolbar');
  bar.setAttribute('aria-label', t('trash.secilenler'));
  bar.innerHTML = `
    <span class="bulk-count" aria-live="polite"></span>
    <button type="button" class="btn small" data-bulk="all">${icons.select}<span>${esc(t('trash.tumunu_sec'))}</span></button>
    <span class="spacer"></span>
    <button type="button" class="btn small" data-bulk="restore">${icons.undo}<span>${esc(t('trash.geri_yukle'))}</span></button>
    <button type="button" class="btn small danger" data-bulk="forever">${icons.trash}<span>${esc(t('trash.kalici_sil'))}</span></button>
    <button type="button" class="icon-btn" data-bulk="exit" aria-label="${esc(t('trash.secimi_kapat'))}" title="${esc(t('trash.secimi_kapat'))}">${icons.close}</button>`;
  document.body.append(bar);

  const shown = () => {
    const q = ctx.query().trim().toLocaleLowerCase();
    return q ? entries.filter((e) => e.title.toLocaleLowerCase().includes(q)) : entries;
  };

  function paintSelection() {
    for (const id of [...selected]) if (!entries.some((e) => e.id === id)) selected.delete(id);
    bar.hidden = selected.size === 0;
    bar.querySelector('.bulk-count')!.textContent = t('trash.secili', { p0: selected.size });
    groups.querySelectorAll<HTMLElement>('.trash-item').forEach((row) => {
      const on = selected.has(row.dataset.id!);
      row.classList.toggle('picked', on);
      row.querySelector<HTMLInputElement>('input[data-pick]')!.checked = on;
    });
  }

  function render() {
    emptyButton.disabled = !entries.length;
    const list = shown();
    if (!list.length) {
      groups.innerHTML = emptyState(entries.length ? icons.search : icons.trash, esc(entries.length ? t('trash.eslesen_yok') : t('trash.bos')));
      paintSelection();
      return;
    }
    const byModule = new Map<string, TrashDoc[]>();
    for (const e of list) {
      const g = byModule.get(e.coll);
      if (g) g.push(e);
      else byModule.set(e.coll, [e]);
    }
    const order = collections.filter((c) => byModule.has(c));
    groups.innerHTML = order.map((coll) => {
      const items = byModule.get(coll)!.sort((a, b) => b.deleted_at.localeCompare(a.deleted_at));
      const { label, icon } = moduleLabel(coll);
      return `<section class="trash-group">
        <h3 class="trash-group-head">${icon}<span>${esc(label)}</span><span class="trash-count">${items.length}</span></h3>
        <ul class="trash-list">${items.map((e) => {
          const from = e.space ? spaceName(e.space) : '';
          return `<li class="trash-item" data-id="${esc(e.id)}">
            <label class="trash-check"><input type="checkbox" data-pick aria-label="${esc(t('trash.sec', { p0: e.title || t('trash.basliksiz') }))}"></label>
            <div class="trash-main">
              <div class="trash-title">${esc(e.title || t('trash.basliksiz'))}</div>
              <div class="trash-meta">
                <span>${esc(t('trash.silinme', { p0: fmtDate(e.deleted_at) }))}</span>
                ${from ? `<span>${icons.users}${esc(from)}</span>` : ''}
                <span class="trash-left">${esc(leftText(e))}</span>
              </div>
            </div>
            <div class="trash-actions">
              <button type="button" class="btn small" data-act="restore" title="${esc(t('trash.geri_yukle'))}">${icons.undo}<span>${esc(t('trash.geri_yukle'))}</span></button>
              <button type="button" class="icon-btn danger" data-act="forever" aria-label="${esc(t('trash.kalici_sil'))}" title="${esc(t('trash.kalici_sil'))}">${icons.trash}</button>
            </div>
          </li>`;
        }).join('')}</ul>
      </section>`;
    }).join('');
    paintSelection();
  }

  const find = (id: string) => entries.find((e) => e.id === id);

  async function restoreMany(list: TrashDoc[]) {
    const results = await Promise.all(list.map((e) => restore(e).then((inPlace) => ({ ok: true, inPlace }), (err) => {
      console.error(err);
      return { ok: false, inPlace: true };
    })));
    const ok = results.filter((r) => r.ok).length;
    const privately = results.filter((r) => r.ok && !r.inPlace).length;
    if (ok < list.length) toast(t('trash.geri_yuklenemedi'));
    else if (privately) toast(t('trash.ozel_olarak_geri_yuklendi', { p0: privately }));
    else toast(list.length === 1 ? t('trash.geri_yuklendi') : t('trash.geri_yuklendi_n', { p0: ok }));
    haptic();
  }

  const deleteForever = (list: TrashDoc[]) => {
    list.forEach((e) => background(removeForever('trash', e.id, e), t('trash.silinemedi')));
    haptic();
  };

  groups.addEventListener('change', (e) => {
    const box = e.target as HTMLInputElement;
    const id = box.closest<HTMLElement>('.trash-item')?.dataset.id;
    if (!box.matches('[data-pick]') || !id) return;
    if (box.checked) selected.add(id);
    else selected.delete(id);
    paintSelection();
  });

  groups.addEventListener('click', (e) => {
    const button = (e.target as Element).closest<HTMLButtonElement>('button[data-act]');
    const entry = button && find(button.closest<HTMLElement>('.trash-item')!.dataset.id!);
    if (!entry) return;
    if (button.dataset.act === 'restore') void restoreMany([entry]);
    else if (button.dataset.act === 'forever') {
      void ask(t('trash.kalici_silinsin_mi'), { danger: true }).then((ok) => { if (ok) deleteForever([entry]); });
    }
  });

  bar.addEventListener('click', async (e) => {
    const act = (e.target as Element).closest<HTMLElement>('[data-bulk]')?.dataset.bulk;
    if (!act) return;
    const picked = entries.filter((x) => selected.has(x.id));
    if (act === 'exit') selected.clear();
    else if (act === 'all') {
      const visibleNow = shown();
      const every = visibleNow.every((x) => selected.has(x.id));
      visibleNow.forEach((x) => (every ? selected.delete(x.id) : selected.add(x.id)));
    } else if (act === 'restore' && picked.length) {
      void restoreMany(picked);
      selected.clear();
    } else if (act === 'forever' && picked.length) {
      if (!(await ask(t('trash.secilenler_kalici_silinsin_mi', { p0: picked.length }), { danger: true }))) return;
      deleteForever(picked);
      selected.clear();
    }
    paintSelection();
  });

  emptyButton.addEventListener('click', async () => {
    if (!entries.length) return;
    if (!(await ask(t('trash.bosaltilsin_mi', { p0: entries.length }), { danger: true }))) return;
    deleteForever(entries);
    selected.clear();
    toast(t('trash.bosaltildi'));
  });

  host.querySelector('#trashBackup')!.addEventListener('click', openBackup);

  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && selected.size && !document.querySelector('dialog[open]')) {
      selected.clear();
      paintSelection();
    }
  };
  document.addEventListener('keydown', onKey);

  const stopWatch = watch<TrashDoc>('trash', (docs) => {
    entries = purged ? docs : purgeExpired(docs);
    purged = true;
    render();
  });
  render();

  return {
    stop: () => {
      stopWatch();
      bar.remove();
      document.removeEventListener('keydown', onKey);
    },
    refresh: render,
    searchPlaceholder: t('trash.copte_ara'),
  };
};
