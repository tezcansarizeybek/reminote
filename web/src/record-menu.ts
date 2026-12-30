import { t } from './i18n';
import { icons } from './icons';
import { remove, type Collection, type Doc } from './sync';
import { ask, background, esc } from './ui';
import { spaceActions } from './sharing';

export const recordMenuButton = (floating = false) =>
  `<button type="button" class="record-menu-button${floating ? ' floating' : ''}" data-record-menu
    aria-haspopup="menu" aria-expanded="false" aria-label="${esc(t('recordMenu.actions'))}" title="${esc(t('recordMenu.actions'))}">${icons.more}</button>`;

/** One row of a record's context menu. `hint` is the keyboard shortcut shown beside it. */
export type MenuAction = { label: string; icon: string; run: () => void; danger?: boolean; hint?: string };

let closeMenu: (() => void) | undefined;

/** Edit and delete, the actions every record has. */
export function basicActions<T extends Doc>(collection: Collection, record: T, edit: (record: T) => void): MenuAction[] {
  return [
    { label: t('expense-import.duzenle'), icon: icons.edit, run: () => edit(record), hint: 'Enter' },
    deleteAction(collection, record),
  ];
}

export const deleteAction = (collection: Collection, record: Doc): MenuAction => ({
  label: t('notes.sil'),
  icon: icons.trash,
  danger: true,
  hint: 'Del',
  run: () => {
    void ask(t('ui.silinsin_mi'), { danger: true }).then((ok) => {
      if (ok) void background(remove(collection, record.id, record), t('expenses.silinemedi'));
    });
  },
});

/** Adds "make private" / "move to a space" before the delete entry (plans move with their board instead). */
function withSpaces(collection: Collection, record: Doc, actions: MenuAction[]) {
  if (collection === 'plans') return actions;
  const moves = spaceActions(collection, record);
  if (!moves.length) return actions;
  const last = actions.at(-1);
  return last?.danger ? [...actions.slice(0, -1), ...moves, last] : [...actions, ...moves];
}

/** Opens a menu of `actions` at a point or under `anchor`. */
export function openMenu(actions: MenuAction[], anchor: HTMLElement | null, point?: { x: number; y: number }) {
  closeMenu?.();
  const menu = document.createElement('div');
  menu.className = 'record-menu';
  menu.setAttribute('role', 'menu');
  menu.setAttribute('aria-label', t('recordMenu.actions'));
  menu.innerHTML = actions
    .map((a) => `<button type="button" role="menuitem"${a.danger ? ' class="danger"' : ''}>${a.icon}<span>${esc(a.label)}</span>${a.hint ? `<kbd>${esc(a.hint)}</kbd>` : ''}</button>`)
    .join('');
  document.body.append(menu);
  anchor?.setAttribute('aria-expanded', 'true');

  const rect = anchor?.getBoundingClientRect() ?? new DOMRect(innerWidth / 2, innerHeight / 2, 0, 0);
  const x = point?.x ?? (document.dir === 'rtl' ? rect.left : rect.right - menu.offsetWidth);
  const y = point?.y ?? rect.bottom + 4;
  menu.style.left = `${Math.max(8, Math.min(x, window.innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(y, window.innerHeight - menu.offsetHeight - 8))}px`;

  const controls = [...menu.querySelectorAll<HTMLButtonElement>('button')];
  const listeners = new AbortController();
  const { signal } = listeners;
  const close = (restore = false) => {
    listeners.abort();
    menu.remove();
    anchor?.setAttribute('aria-expanded', 'false');
    closeMenu = undefined;
    if (restore && anchor?.isConnected) anchor.focus({ preventScroll: true });
  };
  closeMenu = close;
  document.addEventListener('pointerdown', (e) => {
    if (!menu.contains(e.target as Node)) close();
  }, { signal });
  document.addEventListener('focusin', (e) => {
    if (!menu.contains(e.target as Node)) close();
  }, { signal });
  window.addEventListener('hashchange', () => close(), { signal });
  window.addEventListener('resize', () => close(), { signal });
  window.addEventListener('scroll', () => close(), { signal, capture: true, passive: true });
  menu.addEventListener('keydown', (e) => {
    const index = controls.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close(true);
    } else if (e.key === 'Tab') {
      close(true);
    } else if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) {
      e.preventDefault();
      const next = e.key === 'Home' ? 0 : e.key === 'End' ? controls.length - 1
        : (index + (e.key === 'ArrowDown' ? 1 : -1) + controls.length) % controls.length;
      controls[next].focus();
    }
  });
  controls.forEach((button, i) =>
    button.addEventListener('click', () => {
      close(true);
      actions[i].run();
    }),
  );
  controls[0]?.focus({ preventScroll: true });
}

/**
 * Right click, the ⋯ button, the context-menu key and Shift+F10 on a `[data-id]` row inside `root`
 * open the row's menu. `actions` builds it from the latest copy of the record.
 */
export function bindRecordMenu<T extends Doc>(
  root: HTMLElement,
  collection: Collection,
  find: (id: string) => T | undefined,
  edit: (record: T) => void,
  actions: (record: T) => MenuAction[] = (record) => basicActions(collection, record, edit),
) {
  function open(event: Event, point?: { x: number; y: number }) {
    const row = (event.target as Element).closest<HTMLElement>('[data-id]');
    const record = row?.dataset.id && find(row.dataset.id);
    if (!row || !record) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    openMenu(withSpaces(collection, record, actions(record)), row.querySelector<HTMLButtonElement>('[data-record-menu]') ?? row, point);
  }

  root.addEventListener('contextmenu', (event) => {
    if ((event.target as Element).closest('input, select, textarea, audio, video, [contenteditable]')) return;
    const point = event.clientX || event.clientY ? { x: event.clientX, y: event.clientY } : undefined;
    open(event, point);
  });
  root.addEventListener('click', (event) => {
    if ((event.target as Element).closest('[data-record-menu]')) open(event);
  }, { capture: true });
  root.addEventListener('keydown', (event) => {
    if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
      open(event);
      return;
    }
    // Shortcuts on a focused row: Enter opens it, Delete removes it, other letters come from its menu.
    const row = event.target instanceof HTMLElement && event.target.matches('[data-id]') ? event.target : null;
    const record = row && find(row.dataset.id!);
    if (!record || event.ctrlKey || event.metaKey || event.altKey) return;
    const key = event.key === 'Delete' || event.key === 'Backspace' ? 'Del' : event.key === 'Enter' ? 'Enter' : event.key.toLowerCase();
    const match = actions(record).find((a) => a.hint?.toLowerCase() === key.toLowerCase());
    if (match) {
      event.preventDefault();
      match.run();
    }
  });
}
