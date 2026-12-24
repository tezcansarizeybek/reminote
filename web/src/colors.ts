// Note colours: a small fixed palette, tinted from the theme's surface so they read well
// in light and dark mode (style.css, .note-c-*).

import { t } from './i18n';
import { dialog, esc } from './ui';

export const NOTE_COLORS = ['default', 'red', 'orange', 'yellow', 'green', 'teal', 'blue', 'purple', 'pink', 'brown', 'gray'] as const;
export type NoteColor = (typeof NOTE_COLORS)[number];

export const asColor = (v: unknown): NoteColor => (NOTE_COLORS as readonly unknown[]).includes(v) ? (v as NoteColor) : 'default';
export const colorClass = (v: unknown) => (asColor(v) === 'default' ? '' : `note-c-${asColor(v)}`);

export function colorLabel(c: NoteColor): string {
  switch (c) {
    case 'red': return t('colors.kirmizi');
    case 'orange': return t('colors.turuncu');
    case 'yellow': return t('colors.sari');
    case 'green': return t('colors.yesil');
    case 'teal': return t('colors.camgobegi');
    case 'blue': return t('colors.mavi');
    case 'purple': return t('colors.mor');
    case 'pink': return t('colors.pembe');
    case 'brown': return t('colors.kahverengi');
    case 'gray': return t('colors.gri');
    default: return t('colors.varsayilan');
  }
}

/** A row of colour choices (radio buttons, so arrow keys move between them). */
export function swatches(current: unknown, name = 'color'): string {
  const value = asColor(current);
  return `<div class="swatches" role="radiogroup" aria-label="${esc(t('colors.renk'))}">${NOTE_COLORS.map((c) =>
    `<label class="swatch note-c-${c}" title="${esc(colorLabel(c))}"><input type="radio" name="${name}" value="${c}" ${c === value ? 'checked' : ''} aria-label="${esc(colorLabel(c))}"><span></span></label>`).join('')}</div>`;
}

export const readSwatch = (root: ParentNode, name = 'color'): NoteColor =>
  asColor(root.querySelector<HTMLInputElement>(`input[name="${name}"]:checked`)?.value);

/** Asks for a colour; resolves null when closed without choosing. */
export function pickColor(current: unknown): Promise<NoteColor | null> {
  return new Promise((resolve) => {
    let chosen: NoteColor | null = null;
    const dlg = dialog(`<form method="dialog" class="color-picker"><div class="dlg-body"><h2>${esc(t('colors.renk'))}</h2>${swatches(current, 'pick')}</div></form>`, 'small');
    dlg.addEventListener('change', () => {
      chosen = readSwatch(dlg, 'pick');
      dlg.close();
    });
    dlg.addEventListener('close', () => resolve(chosen));
    dlg.querySelector<HTMLInputElement>('input:checked')?.focus();
  });
}
