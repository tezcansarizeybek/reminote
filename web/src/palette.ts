// Command palette (Ctrl+Shift+P / F1) and the list picker it shares with quick open (Ctrl+P).
import { t } from './i18n';
import { dialog, esc } from './ui';

export type PickItem = { id: string; label: string; detail?: string; icon?: string; hint?: string; group?: string; /** The place in a text that was found, on a line of its own. */ excerpt?: string; run?: () => void };

const fold = (s: string) => s.toLocaleLowerCase('tr').normalize('NFD').replace(/\p{Diacritic}/gu, '').replace(/ı/g, 'i');

/** Letters in order, words starting with the query first. */
export function fuzzy(text: string, query: string): number {
  const a = fold(text);
  const q = fold(query.trim());
  if (!q) return 1;
  if (a.startsWith(q)) return 1000 - a.length;
  const word = a.indexOf(` ${q}`);
  if (word >= 0) return 800 - word;
  const at = a.indexOf(q);
  if (at >= 0) return 600 - at;
  let i = 0; let s = 0; let last = -2;
  for (const ch of q) {
    if (ch === ' ') continue;
    const j = a.indexOf(ch, i);
    if (j < 0) return 0;
    s += j === last + 1 ? 4 : j === 0 || a[j - 1] === ' ' ? 3 : 1;
    last = j;
    i = j + 1;
  }
  return s;
}

/** A searchable list in a dialog; resolves with the chosen item, or null. */
export function pick(items: PickItem[], opts: { placeholder: string; score?: (item: PickItem, q: string) => number; limit?: number; /** More to show for what is typed, after the list's own matches. */ more?: (q: string) => PickItem[] }): Promise<PickItem | null> {
  return new Promise((resolve) => {
    document.querySelector<HTMLDialogElement>('dialog.palette[open]')?.close();
    const dlg = dialog(`<div class="palette-box">
      <input type="search" class="palette-input" placeholder="${esc(opts.placeholder)}" aria-label="${esc(opts.placeholder)}" autocomplete="off" spellcheck="false">
      <ul class="palette-list" role="listbox"></ul></div>`, 'palette');
    const input = dlg.querySelector<HTMLInputElement>('input')!;
    const list = dlg.querySelector<HTMLElement>('ul')!;
    let shown: PickItem[] = [];
    let at = 0;
    let done = false;
    const finish = (item: PickItem | null) => {
      if (done) return;
      done = true;
      dlg.close();
      resolve(item);
    };
    const draw = () => {
      const q = input.value;
      const score = opts.score ?? ((item: PickItem, query: string) => Math.max(fuzzy(item.label, query), fuzzy(`${item.group ?? ''} ${item.label} ${item.detail ?? ''}`, query) * 0.6));
      shown = items.map((item) => ({ item, s: score(item, q) })).filter((x) => x.s > 0)
        .sort((x, y) => (q ? y.s - x.s : 0)).slice(0, opts.limit ?? 60).map((x) => x.item);
      if (opts.more && q.trim()) shown = shown.slice(0, 12).concat(opts.more(q));
      at = Math.min(at, Math.max(0, shown.length - 1));
      list.innerHTML = shown.length ? shown.map((item, i) => `<li role="option" class="${i === at ? 'on' : ''}" aria-selected="${i === at}" data-i="${i}">
        ${item.icon ?? ''}<span class="label">${item.group ? `<span class="group">${esc(item.group)}:</span> ` : ''}${esc(item.label)}${item.excerpt ? `<small>${esc(item.excerpt)}</small>` : ''}</span>
        ${item.detail ? `<span class="detail">${esc(item.detail)}</span>` : ''}${item.hint ? `<kbd>${esc(item.hint)}</kbd>` : ''}</li>`).join('')
        : `<li class="none">${esc(t('palette.sonuc_yok'))}</li>`;
      list.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
    };
    input.addEventListener('input', () => { at = 0; draw(); });
    input.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowDown') { e.preventDefault(); at = Math.min(at + 1, shown.length - 1); draw(); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); at = Math.max(at - 1, 0); draw(); }
      else if (e.key === 'PageDown') { e.preventDefault(); at = Math.min(at + 10, shown.length - 1); draw(); }
      else if (e.key === 'PageUp') { e.preventDefault(); at = Math.max(at - 10, 0); draw(); }
      else if (e.key === 'Enter') { e.preventDefault(); finish(shown[at] ?? null); }
    });
    list.addEventListener('mousemove', (e) => {
      const li = (e.target as HTMLElement).closest<HTMLElement>('[data-i]');
      if (li && Number(li.dataset.i) !== at) { at = Number(li.dataset.i); list.querySelectorAll('li').forEach((el, i) => el.classList.toggle('on', i === at)); }
    });
    list.addEventListener('click', (e) => {
      const li = (e.target as HTMLElement).closest<HTMLElement>('[data-i]');
      if (li) finish(shown[Number(li.dataset.i)] ?? null);
    });
    dlg.addEventListener('close', () => { if (!done) { done = true; resolve(null); } });
    draw();
    input.focus();
  });
}

let source: (() => PickItem[]) | null = null;

/** Main shell tells the palette what it can do. */
export function setCommands(fn: () => PickItem[]) {
  source = fn;
}

export async function openPalette() {
  if (!source) return;
  const { recordSearch } = await import('./search');
  const chosen = await pick(source(), { placeholder: t('palette.komut_ya_da_kayit_ara'), limit: 80, more: recordSearch() });
  chosen?.run?.();
}
