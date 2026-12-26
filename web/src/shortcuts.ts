// Single-key shortcuts for the signed-in shell. They stay out of the way while
// typing (inputs, the rich editor) and while a dialog or menu is open.
import { capture, openManual } from './create';
import { t } from './i18n';
import { openNoteEditor } from './notes';
import { dialog, esc } from './ui';

type Shortcut = { keys: string[]; label: () => string };

const sections: () => [string, Shortcut[]][] = () => [
  [t('shortcuts.gezinme'), [
    { keys: ['1'], label: () => t('home.ana_sayfa') },
    { keys: ['2'], label: () => t('ai.buzdolabi') },
    { keys: ['3'], label: () => t('food.alisveris') },
    { keys: ['4'], label: () => t('home.tarifler') },
    { keys: ['5'], label: () => t('home.harcamalar') },
    { keys: ['6'], label: () => t('planning.panolar') },
    { keys: ['7'], label: () => t('tasks.ajanda') },
    { keys: ['8'], label: () => t('recipes.notlar') },
    { keys: ['9'], label: () => t('notes.gorevler') },
    { keys: ['/', 'Ctrl K'], label: () => t('main.ara') },
  ]],
  [t('shortcuts.ekleme'), [
    { keys: ['N'], label: () => t('shortcuts.yeni_not') },
    { keys: ['T'], label: () => t('shortcuts.yeni_gorev') },
    { keys: ['Y'], label: () => t('create.yapay_zekayla_ekle') },
    { keys: ['E'], label: () => t('shortcuts.bu_sayfaya_ekle') },
  ]],
  [t('shortcuts.secili_kart'), [
    { keys: ['Enter'], label: () => t('expense-import.duzenle') },
    { keys: ['P'], label: () => t('notes.sabitle') },
    { keys: ['X'], label: () => t('notes.tamamlandi_olarak_isaretle') },
    { keys: ['D'], label: () => t('notes.cogalt') },
    { keys: ['Alt ↑', 'Alt ↓'], label: () => t('shortcuts.tasi') },
    { keys: ['Del'], label: () => t('notes.sil') },
    { keys: ['Shift F10'], label: () => t('recordMenu.actions') },
  ]],
  [t('shortcuts.genel'), [
    { keys: ['?'], label: () => t('shortcuts.kisayollar') },
    { keys: ['Esc'], label: () => t('create.kapat') },
  ]],
];

export const PAGES = ['', 'fridge', 'shopping', 'recipes', 'expenses', 'planning', 'agenda', 'notes', 'tasks'];

export function showShortcuts() {
  if (document.querySelector('dialog.shortcuts-dialog[open]')) return;
  const dlg = dialog(`<div class="shortcuts">
    <header><h2>${t('shortcuts.kisayollar')}</h2><button class="icon-btn" type="button" data-close aria-label="${esc(t('create.kapat'))}">✕</button></header>
    <div class="shortcut-grid">${sections().map(([title, rows]) => `<section><h3>${esc(title)}</h3><dl>${rows
      .map((r) => `<div><dt>${r.keys.map((k) => `<kbd>${esc(k)}</kbd>`).join(' ')}</dt><dd>${esc(r.label())}</dd></div>`)
      .join('')}</dl></section>`).join('')}</div>
  </div>`, 'shortcuts-dialog');
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
}

const typing = (target: EventTarget | null) =>
  target instanceof HTMLElement && !!target.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]');

let installed = false;

/** Installs the global key handler once; `search` opens search for the current screen. */
export function installShortcuts(search: () => void) {
  if (installed) return;
  installed = true;
  document.addEventListener('keydown', (event) => {
    if (event.defaultPrevented || event.isComposing) return;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      if (!document.querySelector('dialog[open]')) {
        event.preventDefault();
        search();
      }
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (typing(event.target) || document.querySelector('dialog[open], .record-menu')) return;
    const path = location.hash.replace(/^#\/?/, '').split('/')[0];
    const key = event.key;
    let handled = true;
    if (/^[1-9]$/.test(key)) location.hash = `#/${PAGES[Number(key) - 1]}`;
    else if (key === '/') search();
    else if (key === '?') showShortcuts();
    else if (key === 'n' || key === 'N') void openNoteEditor(null, 'note');
    else if (key === 't' || key === 'T') void openNoteEditor(null, 'todo');
    else if (key === 'y' || key === 'Y') capture();
    else if (key === 'e' || key === 'E') openManual(path);
    else handled = false;
    if (handled) event.preventDefault();
  });
}
