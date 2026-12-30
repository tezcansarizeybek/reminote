// Word, PowerPoint and Excel files, opened and changed on this device: in the full editor (office-frame.ts), or
// in the simple one, which is light, works offline and suits a phone. There text is edited where it stands on
// the page; what the page cannot show (text boxes, say) is still in the list of texts.
import { t } from './i18n';
import { ask, dialog, esc } from './ui';
import { MARK, officeModel } from './file-office-model';
import './file-office.css';

type Editor = { exportBlob(): Blob | Promise<Blob> };
type Options = { save?: (file: Blob) => Promise<void>; onFile(name: string, file: Blob): void };

const CHOICE = 'reminote.office';
/** The full editor needs room and a connection. Whoever picks one keeps it. */
const wantsFull = () => navigator.onLine && (localStorage.getItem(CHOICE) ?? (innerWidth >= 900 ? 'full' : 'simple')) === 'full';

const BULLETS: Record<string, string> = { '\uf0a7': '▪', '\uf0a8': '◻', '\uf0d8': '➢', '\uf0e0': '→', '\uf0fc': '✓', '\uf076': '❖', '\uf02d': '–' };

export async function editOffice(name: string, blob: Blob, format: string, { save, onFile }: Options): Promise<HTMLDialogElement> {
  const dlg = dialog(`<div class="pdf-shell">
    <div class="pdf-tools"><h2>${esc(name)}</h2><span role="status"></span>
      <button class="btn" data-view hidden></button>
      <button class="btn" data-kind disabled></button>
      <button class="btn primary" data-save disabled>${esc(t('ai.kaydet'))}</button>
      <button class="btn" data-close>${esc(t('create.kapat'))}</button>
    </div><div class="office-body"></div></div>`, 'file-pdf');
  const status = dlg.querySelector<HTMLElement>('[role=status]')!;
  const button = dlg.querySelector<HTMLButtonElement>('[data-save]')!;
  const close = dlg.querySelector<HTMLButtonElement>('[data-close]')!;
  const body = dlg.querySelector<HTMLElement>('.office-body')!;
  const kind = dlg.querySelector<HTMLButtonElement>('[data-kind]')!;
  const view = dlg.querySelector<HTMLButtonElement>('[data-view]')!;
  let dirty = false;
  let full = wantsFull();
  let saving = false;
  let leave = new AbortController();
  const onChange = (now: boolean) => { dirty = now; button.disabled = !dirty || saving; };
  dlg.addEventListener('close', () => leave.abort(), { once: true });
  // False while a save runs; otherwise asks before discarding unsaved edits.
  const confirmDiscard = async () => {
    if (close.disabled) return false;
    return !dirty || ask(t('files.kaydedilmemis_degisiklikler_kaybolsun_mu', { p0: name }), { danger: true });
  };
  let closing = false;
  const tryClose = async () => {
    if (closing || !(await confirmDiscard())) return;
    closing = true;
    dlg.close();
  };
  close.onclick = () => void tryClose();
  dlg.oncancel = (event) => {
    if (closing) return;
    event.preventDefault();
    void tryClose();
  };
  let editor: Editor | undefined;
  async function mount() {
    leave.abort();
    leave = new AbortController();
    const { signal } = leave;
    editor = undefined;
    onChange(false);
    kind.disabled = true;
    view.hidden = true;
    kind.textContent = full ? t('files.basit_duzenleyici') : t('files.tam_duzenleyici');
    body.replaceChildren();
    if (full) {
      const before = status.textContent;
      status.textContent = t('files.duzenleyici_aciliyor');
      try {
        const { mountOfficeFrame } = await import('./office-frame');
        editor = await mountOfficeFrame(body, blob, {
          name, format, readOnly: !save, closed: signal,
          onChange: () => { if (save) onChange(true); },
          onSave: () => void store(),
          onFile: (file, extension) => onFile(`${name.replace(/\.[^.]+$/, '')}.${extension}`, file),
          onNotice: (message) => { status.textContent = message; },
        });
        status.textContent = before;
      } catch (e) {
        if (!dlg.open) return;
        console.warn('Full editor unavailable', e);
        status.textContent = t('files.tam_duzenleyici_acilamadi');
        full = false;
        kind.textContent = t('files.tam_duzenleyici');
      }
    }
    if (!full) {
      if (format === 'xlsx') {
        const { mountSheet } = await import('./file-sheet');
        editor = await mountSheet(body, blob, !save, onChange);
      } else editor = await mountText(dlg, view, body, blob, format, !save, onChange, signal);
    }
    kind.disabled = false;
  }

  async function store() {
    if (!save || !editor || saving || !dirty) return;
    const staying = full;
    saving = true;
    button.disabled = close.disabled = kind.disabled = true;
    if (!staying) body.inert = true;
    status.textContent = t('files.kaydediliyor');
    // What is typed from here on is not in this copy.
    dirty = false;
    try {
      const file = await editor.exportBlob();
      await save(file);
      blob = file;
      if (!staying) return dlg.close();
      status.textContent = t('files.kaydedildi');
    } catch (e) {
      dirty = true;
      status.textContent = e instanceof Error ? e.message : t('files.kaydedilemedi');
    } finally {
      saving = false;
      body.inert = close.disabled = kind.disabled = false;
      button.disabled = !dirty;
    }
  }

  if (save) button.onclick = () => void store();
  else button.remove();
  kind.onclick = async () => {
    if (!(await confirmDiscard())) return;
    full = !full;
    localStorage.setItem(CHOICE, full ? 'full' : 'simple');
    status.textContent = '';
    void mount().catch((e) => { status.textContent = (e as Error).message; kind.disabled = false; });
  };
  // The dialog is there at once; a large editor fills it when it has arrived.
  const mounted = mount();
  if (full) void mounted.catch((e) => { status.textContent = (e as Error).message; });
  else {
    try { await mounted; } catch (e) { dlg.close(); throw e; }
  }
  return dlg;
}

async function mountText(dlg: HTMLDialogElement, toggle: HTMLButtonElement, body: HTMLElement, blob: Blob, format: string, readOnly: boolean, onChange: (dirty: boolean) => void, closed: AbortSignal): Promise<Editor> {
  const model = await officeModel(blob, format);
  const changed = new Set<number>();
  const set = (i: number, value: string) => {
    const field = model.fields[i];
    field.value = value;
    if (value === field.original) changed.delete(i); else changed.add(i);
    onChange(changed.size > 0);
  };
  const urls: string[] = [];
  closed.addEventListener('abort', () => urls.forEach((u) => URL.revokeObjectURL(u)), { once: true });

  async function page() {
    const view = document.createElement('div');
    view.className = `office-page ${format}`;
    view.translate = false;
    body.replaceChildren(view);
    const marked = model.exportBlob(true);
    if (format === 'docx') {
      const { renderAsync } = await import('docx-preview');
      await renderAsync(marked, view, undefined, { className: 'docx', renderAltChunks: false, useBase64URL: true, renderComments: false });
      // Word takes bullets from Symbol and Wingdings, which phones do not have.
      for (const style of view.querySelectorAll('style')) {
        if (/[\uf000-\uf0ff]/.test(style.textContent!)) style.textContent = style.textContent!.replace(/[\uf000-\uf0ff]/g, (c) => BULLETS[c] ?? '•');
      }
    } else {
      const { drawSlides } = await import('./file-slides');
      await drawSlides(view, marked, (url) => urls.push(url));
    }
    view.addEventListener('click', (e) => { if ((e.target as Element).closest('a')) e.preventDefault(); });
    const spans = new Map<number, HTMLElement[]>();
    const walker = document.createTreeWalker(view, NodeFilter.SHOW_TEXT);
    const texts: Text[] = [];
    while (walker.nextNode()) if (walker.currentNode.nodeValue!.includes(MARK[0])) texts.push(walker.currentNode as Text);
    for (const node of texts) {
      const m = new RegExp(`^${MARK[0]}(\\d+)${MARK[1]}([\\s\\S]*)$`).exec(node.nodeValue!);
      if (!m) { node.nodeValue = node.nodeValue!.replace(new RegExp(`${MARK[0]}\\d+${MARK[1]}`, 'g'), ''); continue; }
      const i = Number(m[1]);
      const span = document.createElement('span');
      span.className = 'office-text';
      span.classList.toggle('changed', changed.has(i));
      span.textContent = m[2];
      span.dataset.i = m[1];
      if (!readOnly) { span.contentEditable = 'plaintext-only'; span.spellcheck = false; }
      node.replaceWith(span);
      spans.set(i, [...(spans.get(i) ?? []), span]);
    }
    const own = (e: Event) => { const el = (e.target as HTMLElement).closest<HTMLElement>('.office-text'); return el && { el, i: Number(el.dataset.i) }; };
    // One stretch of text cannot take a new paragraph.
    view.addEventListener('beforeinput', (e) => { if (/^insert(Paragraph|LineBreak)$/.test(e.inputType)) e.preventDefault(); });
    view.addEventListener('input', (e) => {
      const hit = own(e);
      if (!hit) return;
      const value = (hit.el.textContent ?? '').replace(/[\r\n]+/g, ' ').replace(/\u00a0/g, model.fields[hit.i].original.includes('\u00a0') ? '\u00a0' : ' ');
      set(hit.i, value);
      // A page heading is drawn on every page.
      for (const el of spans.get(hit.i)!) { if (el !== hit.el) el.textContent = value; el.classList.toggle('changed', changed.has(hit.i)); }
    });
    // Pages keep their real size; on a phone they shrink, but not until they cannot be read.
    const sheet = view.querySelector<HTMLElement>(format === 'pptx' ? '.slide' : 'section.docx');
    const width = parseFloat(sheet ? getComputedStyle(sheet).width : '') || 816;
    const [least, most] = format === 'pptx' ? [0.3, 1.6] : [0.6, 1];
    const watching = new ResizeObserver(() => view.style.setProperty('--fit', String(Math.min(most, Math.max(least, (body.clientWidth - 24) / width)))));
    watching.observe(body);
    closed.addEventListener('abort', () => watching.disconnect(), { once: true });
    return spans.size > 0 || !model.fields.length;
  }

  function list() {
    const pageSize = 80;
    let start = 0;
    const host = document.createElement('div');
    host.className = 'office-fields';
    host.translate = false;
    const pager = document.createElement('div');
    pager.className = 'pdf-tools';
    pager.innerHTML = `<button class="btn" data-prev>${esc(t('calendar.onceki'))}</button>
      <span aria-live="polite"></span><button class="btn" data-next>${esc(t('calendar.sonraki'))}</button>`;
    body.replaceChildren(host);
    if (model.fields.length > pageSize) body.append(pager);
    const prev = pager.querySelector<HTMLButtonElement>('[data-prev]')!;
    const next = pager.querySelector<HTMLButtonElement>('[data-next]')!;
    function paint() {
      host.replaceChildren();
      host.scrollTop = 0;
      prev.disabled = !start;
      next.disabled = start + pageSize >= model.fields.length;
      pager.querySelector('span')!.textContent = `${start + 1}–${Math.min(start + pageSize, model.fields.length)} / ${model.fields.length}`;
      model.fields.slice(start, start + pageSize).forEach((field, offset) => {
        const i = start + offset;
        const row = document.createElement('label');
        row.classList.toggle('changed', changed.has(i));
        row.textContent = field.label;
        const input = document.createElement('textarea');
        input.rows = Math.min(8, Math.ceil(field.value.length / 75) || 1);
        input.readOnly = readOnly;
        input.spellcheck = false;
        input.autocomplete = 'off';
        input.value = field.value;
        input.oninput = () => { set(i, input.value); row.classList.toggle('changed', changed.has(i)); };
        row.append(input);
        host.append(row);
      });
    }
    prev.onclick = () => { start -= pageSize; paint(); };
    next.onclick = () => { start += pageSize; paint(); };
    paint();
  }

  let onPage = await page().catch((e) => { console.warn('Page view unavailable', e); return false; });
  if (!onPage) list();
  const label = () => { toggle.textContent = onPage ? t('files.metin_listesi') : t('files.belge_gorunumu'); };
  toggle.hidden = false;
  label();
  toggle.onclick = async () => {
    toggle.disabled = true;
    if (onPage) { onPage = false; list(); }
    else { onPage = await page().catch(() => false); if (!onPage) list(); }
    label();
    toggle.disabled = false;
  };
  return { exportBlob: () => model.exportBlob() };
}
