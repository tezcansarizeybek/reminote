import { locale, t } from './i18n';
export const esc = (s: unknown) =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);

export const fmtDate = (iso: string, withTime = true) =>
  new Date(iso).toLocaleString(locale(), {
    day: 'numeric',
    month: 'short',
    ...(withTime ? { hour: '2-digit', minute: '2-digit' } : {}),
  });

export const fmtDay = (iso: string) =>
  new Date(iso).toLocaleDateString(locale(), { day: 'numeric', month: 'long', year: 'numeric' });

export const money = (amount: number, currency = 'TRY') =>
  new Intl.NumberFormat(locale(), { style: 'currency', currency, maximumFractionDigits: 2 }).format(amount);

export const qty = (q: unknown, unit: unknown) => {
  if (q == null || q === '') return unit ? String(unit) : '';
  const n = Number(q);
  const text = Number.isFinite(n) ? n.toLocaleString(locale(), { maximumFractionDigits: 2 }) : String(q);
  return unit ? `${text} ${unit}` : text;
};

/** Local datetime-local / date input value for an ISO string. */
export const toLocalInput = (iso: string | null | undefined, dateOnly = false) => {
  if (!iso) return '';
  const d = new Date(iso);
  if (!Number.isFinite(d.getTime())) return '';
  const local = new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString();
  return dateOnly ? local.slice(0, 10) : local.slice(0, 16);
};

let toastTimer = 0;
export function toast(text: string, action?: { label: string; run: () => void }) {
  let el = document.getElementById('toast');
  if (!el) {
    el = document.createElement('div');
    el.id = 'toast';
    el.setAttribute('role', 'status');
    document.body.append(el);
  }
  el.textContent = text;
  el.classList.toggle('has-action', !!action);
  if (action) {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = action.label;
    b.addEventListener('click', () => {
      el!.classList.remove('show');
      action.run();
    }, { once: true });
    el.append(b);
  }
  el.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => el!.classList.remove('show'), action ? 7000 : 3500);
}

/** Runs a background save and reports a failure, without blocking the UI. */
export const background = (p: Promise<unknown>, failure = t("ui.kaydedilemedi_baglantinizi_kontrol_edin")) =>
  p.catch((e) => {
    console.error(e);
    toast(failure);
  });

/** Closes a dialog the way Escape does, so one with unsaved text can ask first. */
export function requestClose(dlg: HTMLDialogElement) {
  if (dlg.dispatchEvent(new Event('cancel', { cancelable: true }))) dlg.close();
}

/** A modal dialog with the given inner HTML; returns it opened. Closing removes it. */
export function dialog(html: string, className = ''): HTMLDialogElement {
  const dlg = document.createElement('dialog');
  dlg.className = className;
  dlg.innerHTML = html;
  const heading = dlg.querySelector('h2');
  if (heading?.textContent) dlg.setAttribute('aria-label', heading.textContent);
  document.body.append(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  // Only a press that starts outside closes it, not a text selection that ends there.
  let outside = false;
  dlg.addEventListener('pointerdown', (e) => { outside = e.target === dlg; });
  dlg.addEventListener('click', (e) => {
    if (e.target === dlg && outside) requestClose(dlg);
  });
  dlg.showModal();
  return dlg;
}

/** An in-app replacement for `confirm()` (which desktop webviews may not show). Escape or Cancel gives false. */
export function ask(message: string, opts: { ok?: string; cancel?: string; danger?: boolean } = {}): Promise<boolean> {
  return new Promise((resolve) => {
    const dlg = dialog(`<form method="dialog">
      <div class="dlg-body"><p style="margin:0;white-space:pre-line">${esc(message)}</p></div>
      <div class="dlg-foot">
        <span class="spacer"></span>
        <button type="button" class="btn" data-act="cancel">${esc(opts.cancel ?? t("ai.vazgec"))}</button>
        <button type="submit" class="btn ${opts.danger ? 'danger' : 'primary'}">${esc(opts.ok ?? t("ui.tamam"))}</button>
      </div>
    </form>`, 'ask-dialog');
    let result = false;
    dlg.addEventListener('close', () => resolve(result));
    dlg.querySelector('[data-act=cancel]')!.addEventListener('click', () => dlg.close());
    dlg.querySelector('form')!.addEventListener('submit', (e) => {
      e.preventDefault();
      result = true;
      dlg.close();
    });
    dlg.querySelector<HTMLButtonElement>('button[type=submit]')!.focus();
  });
}

/** An in-app replacement for `prompt()`. Escape or Cancel gives null; `readonly` just shows copyable text. */
export function askText(message: string, value = '', opts: { readonly?: boolean } = {}): Promise<string | null> {
  return new Promise((resolve) => {
    const dlg = dialog(`<form method="dialog">
      <div class="dlg-body">
        <label style="white-space:pre-line">${esc(message)}<input name="value" value="${esc(value)}"${opts.readonly ? ' readonly' : ''}></label>
      </div>
      <div class="dlg-foot">
        <span class="spacer"></span>
        ${opts.readonly ? '' : `<button type="button" class="btn" data-act="cancel">${t("ai.vazgec")}</button>`}
        <button type="submit" class="btn primary">${t("ui.tamam")}</button>
      </div>
    </form>`, 'ask-dialog');
    const input = dlg.querySelector<HTMLInputElement>('input')!;
    let result: string | null = null;
    dlg.addEventListener('close', () => resolve(result));
    dlg.querySelector('[data-act=cancel]')?.addEventListener('click', () => dlg.close());
    dlg.querySelector('form')!.addEventListener('submit', (e) => {
      e.preventDefault();
      result = input.value;
      dlg.close();
    });
    input.focus();
    input.select();
  });
}

export const field = <T extends HTMLElement = HTMLInputElement>(root: ParentNode, selector: string) =>
  root.querySelector<T>(selector)!;

/** What a screen says when it has nothing to list; `text` is HTML. */
export const emptyState = (icon: string, text: string) => `<div class="empty"><span class="empty-icon">${icon}</span><p>${text}</p></div>`;

/** A titled form dialog. `submit` gets the form and returns false to keep it open. */
export function formDialog(opts: {
  title: string;
  body: string;
  submitLabel?: string;
  onSubmit: (form: HTMLFormElement) => boolean | void;
  onDelete?: () => void;
  extraButtons?: string;
}): HTMLDialogElement {
  const dlg = dialog(`<form method="dialog">
    <div class="dlg-body"><h2>${esc(opts.title)}</h2>${opts.body}</div>
    <div class="dlg-foot">
      ${opts.onDelete ? `<button type="button" class="btn danger" data-act="delete">${t("notes.sil")}</button>` : ''}
      ${opts.extraButtons ?? ''}
      <span class="spacer"></span>
      <button type="button" class="btn" data-act="cancel">${t("ai.vazgec")}</button>
      <button type="submit" class="btn primary">${esc(opts.submitLabel ?? t("ai.kaydet"))}</button>
    </div>
  </form>`);
  const form = dlg.querySelector('form')!;
  dlg.querySelector('[data-act=cancel]')!.addEventListener('click', () => dlg.close());
  dlg.querySelector('[data-act=delete]')?.addEventListener('click', () => {
    void ask(t("ui.silinsin_mi"), { danger: true }).then((ok) => {
      if (!ok) return;
      opts.onDelete!();
      dlg.close();
    });
  });
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    if (opts.onSubmit(form) !== false) dlg.close();
  });
  (form.querySelector('input, textarea, select') as HTMLElement | null)?.focus();
  return dlg;
}

/** The trimmed value of a named form control. */
export const val = (form: HTMLFormElement, name: string) =>
  ((form.elements.namedItem(name) as HTMLInputElement | null)?.value ?? '').trim();
/** A number from a form control, or null when empty or invalid. */
export const num = (form: HTMLFormElement, name: string) => {
  const v = val(form, name).replace(',', '.');
  const n = v === '' ? NaN : Number(v);
  return Number.isFinite(n) ? n : null;
};
