// The earlier versions of a note: who wrote them and when, what they said, and a way back to one.

import { sameNote } from './note-merge';
import { t } from './i18n';
import { icons } from './icons';
import { hydrate, markdownHtml } from './preview';
import { myUid, spaces } from './spaces';
import { noteVersions, type NoteDoc, type NoteVersion } from './sync';
import { dialog, esc, fmtDate } from './ui';

const text = (n: NoteDoc) => ({ title: n.title, content: n.content });

/** Shows the versions of note `id`; `restore` gets the one picked. */
export function openNoteHistory(id: string, space: string | null, restore: (version: NoteDoc) => void) {
  const dlg = dialog(`<div class="note-history">
      <div class="dlg-body">
        <h2>${icons.history} ${esc(t('notes.duzenleme_gecmisi'))}</h2>
        <div class="versions"><div class="version-list"><p class="hint" role="status">${esc(t('admin.yukleniyor'))}</p></div>
          <div class="version-view" tabindex="0" aria-live="polite"></div></div>
      </div>
      <div class="dlg-foot"><span class="spacer"></span>
        <button type="button" class="btn" data-close>${esc(t('create.kapat'))}</button>
        <button type="button" class="btn primary" data-restore disabled>${esc(t('notes.bu_surume_don'))}</button></div>
    </div>`, 'wide');
  const list = dlg.querySelector<HTMLElement>('.version-list')!;
  const view = dlg.querySelector<HTMLElement>('.version-view')!;
  const restoreButton = dlg.querySelector<HTMLButtonElement>('[data-restore]')!;
  // A note shared later has its first versions in this account's own records.
  const places: { space: string | null; before?: number; more: boolean }[] =
    (space ? [space, null] : [null]).map((place) => ({ space: place, more: true }));
  let found: NoteVersion[] = [];
  let shown: NoteVersion[] = [];
  let picked = 0;

  const writer = (v: NoteVersion) => {
    if (!v.space || !v.by) return '';
    if (v.by === myUid()) return t('sharing.sen');
    const s = spaces().find((one) => one.id === v.space);
    return s?.member_emails[s.members.indexOf(v.by)] ?? '';
  };
  const show = (index: number) => {
    picked = index;
    const v = shown[index];
    list.querySelectorAll<HTMLElement>('[data-version]').forEach((b, i) => {
      b.classList.toggle('on', i === index);
      b.setAttribute('aria-pressed', String(i === index));
    });
    view.innerHTML = v ? `${v.note.title ? `<h3>${esc(v.note.title)}</h3>` : ''}<div class="md">${markdownHtml(v.note.content)}</div>` : '';
    view.querySelectorAll<HTMLInputElement>('input[data-task]').forEach((box) => (box.disabled = true));
    hydrate(view);
    // The first one is what the note says now.
    restoreButton.disabled = !v || index === 0;
  };
  const draw = () => {
    found.sort((a, b) => b.at.localeCompare(a.at));
    // Saves that changed neither title nor text (a pin, a colour, a move) are not versions of their own.
    shown = found.filter((v, i) => !found[i + 1] || !sameNote(text(v.note), text(found[i + 1].note)));
    const more = places.some((p) => p.more);
    list.innerHTML = shown.map((v, i) => `<button type="button" class="version" data-version="${i}">
        <b>${esc(fmtDate(v.at))}</b><small>${esc([i === 0 ? t('notes.simdiki_surum') : '', writer(v)].filter(Boolean).join(' · '))}</small></button>`).join('')
      + (more ? `<button type="button" class="btn small" data-more>${esc(t('notes.daha_eski_surumler'))}</button>` : '')
      + (!more && !shown.length ? `<p class="hint">${esc(t('notes.kayitli_surum_yok'))}</p>` : '');
    show(Math.min(picked, Math.max(0, shown.length - 1)));
  };
  const load = async () => {
    try {
      await Promise.all(places.filter((p) => p.more).map(async (p) => {
        const page = await noteVersions(id, p.space, p.before);
        found = found.concat(page.versions);
        p.before = page.last;
        p.more = page.more;
      }));
      if (dlg.open) draw();
    } catch (e) {
      console.warn('Versions unavailable', e);
      if (dlg.open) list.innerHTML = `<p class="hint" role="status">${esc(t('notes.gecmis_acilamadi'))}</p>
        <button type="button" class="btn small" data-more>${esc(t('notes.yeniden_dene'))}</button>`;
    }
  };
  list.addEventListener('click', (e) => {
    const target = e.target as HTMLElement;
    const version = target.closest<HTMLElement>('[data-version]');
    if (version) show(Number(version.dataset.version));
    else if (target.closest('[data-more]')) {
      (target.closest('[data-more]') as HTMLButtonElement).disabled = true;
      void load();
    }
  });
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  restoreButton.addEventListener('click', () => {
    const v = shown[picked];
    dlg.close();
    if (v) restore(v.note);
  });
  void load();
}
