// Folders for notes and to-dos. A note's `folder` is a name the user typed; special days and calendar
// events fall into one built-in folder until they are moved. An empty string means
// "no folder" on purpose (so an imported record can be taken out of its built-in folder).
import { t } from './i18n';
import { icons } from './icons';
import type { NoteDoc } from './sync';
import { dialog, esc } from './ui';

export const SPECIAL = '@birthdays';
/** Calendar events had a built-in folder of their own once; records may still name it. */
const CALENDAR = '@calendar';

/** Special days and calendar events are stored like to-dos, but they are days, not something to do. */
export const isSpecial = (n: Record<string, unknown>) =>
  n.kind === 'todo' && ((!!n.occasion && typeof n.occasion === 'object') || (typeof n.source === 'string' && n.source.startsWith('google:event:')));
/** Something to do: not a note, and not a special day either. */
export const isTask = (n: Record<string, unknown>) => n.kind === 'todo' && !isSpecial(n);

export function folderOf(n: NoteDoc): string | null {
  if (typeof n.folder === 'string') return n.folder.trim() === CALENDAR ? SPECIAL : n.folder.trim() || null;
  return isSpecial(n) ? SPECIAL : null;
}

export const isBuiltIn = (f: string | null) => f === SPECIAL;
export const folderName = (f: string | null) =>
  f === SPECIAL ? t('folders.ozel_gunler') : f ?? t('folders.klasorsuz');
export const folderIcon = (f: string | null) => (f === SPECIAL ? '🎂' : icons.folder);

/** Every folder in use: built-in ones first, then the user's by name. */
export function foldersIn(notes: NoteDoc[]): string[] {
  const set = new Set<string>();
  notes.forEach((n) => {
    const f = folderOf(n);
    if (f) set.add(f);
  });
  const own = [...set].filter((f) => !isBuiltIn(f)).sort((a, b) => a.localeCompare(b));
  return [...(set.has(SPECIAL) ? [SPECIAL] : []), ...own];
}

/** The value to store for a folder picked by the user ('' takes a note out of every folder). */
export const storedFolder = (f: string | null) => f ?? '';

/**
 * Asks which folder to move to: an existing one, none, or a new name. Resolves with the folder
 * (null: no folder), or undefined when cancelled.
 */
export function pickFolder(notes: NoteDoc[], current: string | null = null): Promise<string | null | undefined> {
  const folders = foldersIn(notes);
  return new Promise((resolve) => {
    let answer: string | null | undefined;
    const dlg = dialog(`<form method="dialog" class="folder-pick">
      <div class="dlg-body"><h2>${esc(t('folders.klasore_tasi'))}</h2>
        <div class="folder-choices">
          <button type="button" class="folder-choice ${current === null ? 'on' : ''}" data-f="">${icons.note}<span>${esc(t('folders.klasorsuz'))}</span></button>
          ${folders.map((f) => `<button type="button" class="folder-choice ${current === f ? 'on' : ''}" data-f="${esc(f)}">${folderIcon(f)}<span>${esc(folderName(f))}</span></button>`).join('')}
        </div>
        <label class="field">${esc(t('folders.yeni_klasor'))} <input name="name" maxlength="60" placeholder="${esc(t('folders.ornek_is'))}"></label>
      </div>
      <div class="dlg-foot"><span class="spacer"></span>
        <button type="button" class="btn" data-act="cancel">${esc(t('ai.vazgec'))}</button>
        <button type="submit" class="btn primary">${esc(t('folders.olustur_ve_tasi'))}</button></div></form>`);
    dlg.addEventListener('close', () => resolve(answer));
    dlg.querySelector('[data-act=cancel]')!.addEventListener('click', () => dlg.close());
    dlg.querySelectorAll<HTMLElement>('[data-f]').forEach((b) =>
      b.addEventListener('click', () => {
        answer = b.dataset.f || null;
        dlg.close();
      }),
    );
    dlg.querySelector('form')!.addEventListener('submit', (e) => {
      e.preventDefault();
      const name = (dlg.querySelector<HTMLInputElement>('[name=name]')!.value ?? '').trim();
      if (!name) return;
      answer = name.startsWith('@') ? name.slice(1) : name;
      dlg.close();
    });
  });
}
