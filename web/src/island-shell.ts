// The window every File Island tool opens in: the file on the left, its settings on the right.
import { locale } from './i18n';
import { icons } from './icons';

export type Result = { name: string; blob: Blob; from: number };
export type Ask = {
  host: HTMLElement; title: string; signal: AbortSignal;
  open(): Promise<void>; copy(text: string): Promise<void>; note(text: string): Promise<boolean>; progress(text: string): void;
};
export const L = (tr: string, en: string) => (locale() === 'tr' ? tr : en);
export const esc = (s: unknown) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
export const stem = (name: string) => name.replace(/\.[^.]+$/, '') || name;
export const clock = (s: number) => `${Math.floor(s / 60)}:${(Math.floor(s * 10) / 10 % 60).toFixed(1).padStart(4, '0')}`;
export const choices = (name: string, list: [string, string][], on: string) =>
  `<div class="island-choices" data-choice="${name}">${list.map(([v, text]) => `<button type="button" class="btn ${v === on ? 'on' : ''}" aria-pressed="${v === on}" data-value="${esc(v)}">${esc(text)}</button>`).join('')}</div>`;

export function toolWindow<T>(a: Ask, about: string, saveLabel = L('Kaydet', 'Save')) {
  a.host.innerHTML = `<section class="island-tools"><header><div><strong>${esc(a.title)}</strong><small>${esc(about)}</small></div>
      <button class="icon-btn" data-close aria-label="${L('Kapat', 'Close')}">${icons.close}</button></header>
    <div class="island-body"><div class="island-stage"></div><form class="island-side"><div class="island-settings"></div>
      <p role="alert"></p><button class="btn primary">${esc(saveLabel)}</button></form></div></section>`;
  const root = a.host.firstElementChild as HTMLElement, side = root.querySelector('form')!, settings = side.querySelector<HTMLElement>('.island-settings')!;
  const alert = side.querySelector<HTMLElement>('[role=alert]')!, save = side.querySelector<HTMLButtonElement>('button.primary')!;
  let end!: (r: T | null) => void;
  const closed = new Promise<T | null>((resolve) => { end = resolve; });
  const chosen = new Map<string, string>();
  const say = (text: string) => { alert.textContent = text; };
  root.querySelector<HTMLElement>('[data-close]')!.onclick = () => end(null);
  a.signal.addEventListener('abort', () => end(null), { once: true });
  const keys = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && !e.defaultPrevented) end(null);
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) side.requestSubmit();
  };
  document.addEventListener('keydown', keys);
  return {
    root, settings, side, stage: root.querySelector<HTMLElement>('.island-stage')!, say,
    /** Buttons made with `choices`: `change` is told the new value. */
    onChoice(change: (name: string, value: string) => void) {
      settings.addEventListener('click', (e) => {
        const b = (e.target as Element).closest<HTMLElement>('[data-choice] [data-value]');
        if (!b) return;
        const group = b.closest<HTMLElement>('[data-choice]')!;
        group.querySelectorAll('[data-value]').forEach((o) => { o.classList.toggle('on', o === b); o.setAttribute('aria-pressed', String(o === b)); });
        chosen.set(group.dataset.choice!, b.dataset.value!);
        change(group.dataset.choice!, b.dataset.value!);
      });
    },
    value: (name: string) => chosen.get(name) ?? settings.querySelector<HTMLElement>(`[data-choice="${name}"] .on`)?.dataset.value ?? '',
    /** Runs the save once at a time; a failure leaves the tool open, and null means something is missing. */
    onSave(make: () => Promise<T | null> | T | null) {
      side.onsubmit = async (e) => {
        e.preventDefault();
        if (save.disabled) return;
        save.disabled = true;
        say('');
        try { const r = await make(); if (r) end(r); } catch (error) { if (!a.signal.aborted) say((error as Error).message); }
        save.disabled = false;
      };
    },
    end,
    /** Opens the window and waits; whatever happened, `clean` runs. */
    async wait(clean: () => void = () => {}) {
      try { await a.open(); return await closed; } finally { document.removeEventListener('keydown', keys); clean(); }
    },
  };
}
