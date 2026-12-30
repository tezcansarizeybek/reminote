import './templates.css';
import { locale, t } from './i18n';
import { icons } from './icons';
// Note templates: a few built-in ones in the user's language plus the user's own (collection 'templates').
// Content is the note editor's Markdown; {{tarih}}, {{saat}}, {{gun}}, {{hafta}} are filled when a note is made.

import { folderName } from './folders';
import { openNoteEditor } from './notes';
import { markdownHtml } from './preview';
import { draft, remove, save, watch, type Doc, type NoteDoc } from './sync';
import { fillPlaceholders } from './template-fill';
import { ask, background, dialog, esc, formDialog, toast, val } from './ui';

export type Template = Doc & { name: string; title: string; content: string; kind: 'note' | 'todo'; tags: string[]; folder: string };

type Shape = Pick<Template, 'name' | 'title' | 'content' | 'kind' | 'tags' | 'folder'>;

const BUILT_IN: { id: string; icon: string; read: () => Shape }[] = [
  { id: 'meeting', icon: '👥', read: () => built(t('templates.toplanti_adi'), t('templates.toplanti_baslik'), t('templates.toplanti_icerik')) },
  { id: 'journal', icon: '📔', read: () => built(t('templates.gunluk_adi'), t('templates.gunluk_baslik'), t('templates.gunluk_icerik')) },
  { id: 'trip', icon: '🧳', read: () => built(t('templates.gezi_adi'), t('templates.gezi_baslik'), t('templates.gezi_icerik')) },
  { id: 'weekly', icon: '🗓️', read: () => built(t('templates.haftalik_adi'), t('templates.haftalik_baslik'), t('templates.haftalik_icerik')) },
  { id: 'project', icon: '🎯', read: () => built(t('templates.proje_adi'), t('templates.proje_baslik'), t('templates.proje_icerik')) },
  { id: 'reading', icon: '📚', read: () => built(t('templates.okuma_adi'), t('templates.okuma_baslik'), t('templates.okuma_icerik')) },
];

function built(name: string, title: string, content: string): Shape {
  return { name, title, content, kind: 'note', tags: [], folder: '' };
}

const asTemplate = (d: Doc): Template | null =>
  typeof d.name === 'string' && typeof d.content === 'string'
    ? {
        ...d,
        name: d.name,
        title: typeof d.title === 'string' ? d.title : '',
        content: d.content,
        kind: d.kind === 'todo' ? 'todo' : 'note',
        tags: Array.isArray(d.tags) ? d.tags.filter((x): x is string => typeof x === 'string') : [],
        folder: typeof d.folder === 'string' ? d.folder : '',
      }
    : null;

/** The note a template makes right now, placeholders filled. */
const filled = (shape: Shape, now = new Date()): Partial<NoteDoc> => ({
  title: fillPlaceholders(shape.title, now, locale()),
  content: fillPlaceholders(shape.content, now, locale()),
  kind: shape.kind,
  tags: [...shape.tags],
  folder: shape.folder,
});

/** Lets the user pick a template (built-in or their own) and opens a new note made from it. */
export function openTemplatePicker(): Promise<void> {
  let mine: Template[] = [];
  let selected = `b:${BUILT_IN[0].id}`;
  const dlg = dialog(`<div class="tpl-picker">
    <header><h2 id="tpl-title">${esc(t('templates.sablondan_not'))}</h2>
      <button type="button" class="icon-btn" data-close aria-label="${esc(t('create.kapat'))}">${icons.close}</button></header>
    <div class="tpl-body">
      <div class="tpl-list" role="listbox" aria-labelledby="tpl-title"></div>
      <div class="tpl-preview" aria-live="polite"></div>
    </div>
    <footer>
      <p class="hint">${esc(t('templates.yer_tutucu_aciklama'))}</p>
      <span class="spacer"></span>
      <button type="button" class="btn" data-close>${esc(t('ai.vazgec'))}</button>
      <button type="button" class="btn primary" data-use>${esc(t('templates.kullan'))}</button>
    </footer>
  </div>`, 'wide tpl-dialog');
  dlg.setAttribute('aria-labelledby', 'tpl-title');
  const list = dlg.querySelector<HTMLElement>('.tpl-list')!;
  const preview = dlg.querySelector<HTMLElement>('.tpl-preview')!;

  const shapeOf = (key: string): Shape | null => {
    if (key.startsWith('b:')) return BUILT_IN.find((b) => `b:${b.id}` === key)?.read() ?? null;
    return mine.find((m) => `u:${m.id}` === key) ?? null;
  };
  const option = (key: string, icon: string, name: string, extra = '') =>
    `<div class="tpl-row${key === selected ? ' on' : ''}">
      <button type="button" role="option" class="tpl-option" data-key="${esc(key)}" aria-selected="${key === selected}">
        <span class="tpl-icon">${icon}</span><span class="grow">${esc(name)}</span></button>${extra}</div>`;

  const drawPreview = () => {
    const shape = shapeOf(selected);
    if (!shape) {
      preview.innerHTML = '';
      return;
    }
    const note = filled(shape);
    preview.innerHTML = `<h3>${esc(note.title || shape.name)}</h3>
      <div class="tpl-meta">${shape.kind === 'todo' ? `<span class="pill">${esc(t('notes.gorev'))}</span>` : ''}
        ${shape.folder ? `<span class="folder-chip">${icons.folder}${esc(folderName(shape.folder))}</span>` : ''}
        ${shape.tags.map((x) => `<span class="tag">#${esc(x)}</span>`).join('')}</div>
      <div class="md">${markdownHtml(note.content ?? '')}</div>`;
    preview.querySelectorAll<HTMLInputElement>('input[type=checkbox]').forEach((c) => (c.disabled = true));
  };
  const draw = () => {
    if (!shapeOf(selected)) selected = `b:${BUILT_IN[0].id}`;
    list.innerHTML = `<div class="tpl-group">${esc(t('templates.hazir_sablonlar'))}</div>
      ${BUILT_IN.map((b) => option(`b:${b.id}`, b.icon, b.read().name)).join('')}
      <div class="tpl-group">${esc(t('templates.sablonlarim'))}</div>
      ${mine.length
        ? mine.map((m) => option(`u:${m.id}`, icons.layout, m.name,
            `<button type="button" class="icon-btn" data-rename="${esc(m.id)}" title="${esc(t('folders.yeniden_adlandir'))}" aria-label="${esc(`${t('folders.yeniden_adlandir')}: ${m.name}`)}">${icons.edit}</button>
             <button type="button" class="icon-btn danger" data-delete="${esc(m.id)}" title="${esc(t('notes.sil'))}" aria-label="${esc(`${t('notes.sil')}: ${m.name}`)}">${icons.trash}</button>`)).join('')
        : `<p class="hint tpl-empty">${esc(t('templates.henuz_sablon_yok'))}</p>`}`;
    drawPreview();
  };

  return new Promise<void>((resolve) => {
    const stop = watch<Doc>('templates', (docs) => {
      mine = docs.map(asTemplate).filter((x): x is Template => !!x).sort((a, b) => a.name.localeCompare(b.name, locale()));
      draw();
    });
    let chosen: Shape | null = null;
    dlg.addEventListener('close', () => {
      stop();
      if (chosen) void openNoteEditor(null, chosen.kind, filled(chosen)).then(resolve, () => resolve());
      else resolve();
    });
    const use = () => {
      chosen = shapeOf(selected);
      if (chosen) dlg.close();
    };
    dlg.querySelectorAll('[data-close]').forEach((b) => b.addEventListener('click', () => dlg.close()));
    dlg.querySelector('[data-use]')!.addEventListener('click', use);
    list.addEventListener('click', (e) => {
      const target = e.target as HTMLElement;
      const renameId = target.closest<HTMLElement>('[data-rename]')?.dataset.rename;
      const deleteId = target.closest<HTMLElement>('[data-delete]')?.dataset.delete;
      const record = mine.find((m) => m.id === (renameId ?? deleteId));
      if (record && renameId) {
        formDialog({
          title: t('folders.yeniden_adlandir'),
          body: `<label class="field">${t('templates.sablon_adi')} <input name="name" required maxlength="80" value="${esc(record.name)}"></label>`,
          onSubmit: (form) => {
            const name = val(form, 'name');
            if (!name) return false;
            if (name !== record.name) background(save('templates', { ...record, name }));
          },
        });
        return;
      }
      if (record && deleteId) {
        void ask(t('templates.sablon_silinsin_mi', { p0: record.name }), { danger: true }).then((ok) => {
          if (ok) background(remove('templates', record.id, record), t('expenses.silinemedi'));
        });
        return;
      }
      const key = target.closest<HTMLElement>('[data-key]')?.dataset.key;
      if (!key) return;
      selected = key;
      draw();
      list.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]`)?.focus();
    });
    list.addEventListener('dblclick', (e) => {
      if ((e.target as HTMLElement).closest('[data-key]')) use();
    });
    list.addEventListener('keydown', (e) => {
      const options = [...list.querySelectorAll<HTMLElement>('[data-key]')];
      const index = options.findIndex((o) => o.dataset.key === selected);
      if (e.key === 'Enter' && (e.target as HTMLElement).matches('[data-key]')) {
        e.preventDefault();
        use();
      } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        const next = options[(index + (e.key === 'ArrowDown' ? 1 : -1) + options.length) % options.length];
        if (!next) return;
        selected = next.dataset.key!;
        draw();
        list.querySelector<HTMLElement>(`[data-key="${CSS.escape(selected)}"]`)?.focus();
      }
    });
    draw();
    list.querySelector<HTMLElement>('[data-key]')?.focus();
  });
}

/** Keeps a note's title, text, kind, tags and folder as a template of the user's own. */
export function saveAsTemplate(note: NoteDoc) {
  formDialog({
    title: t('templates.sablon_olarak_kaydet'),
    submitLabel: t('ai.kaydet'),
    body: `<label class="field">${t('templates.sablon_adi')} <input name="name" required maxlength="80" value="${esc(note.title.trim())}"></label>
      <p class="hint">${esc(t('templates.yer_tutucu_aciklama'))}</p>`,
    onSubmit: (form) => {
      const name = val(form, 'name');
      if (!name) return false;
      background(save('templates', draft<Template>('templates', {
        name,
        title: note.title,
        content: note.content,
        kind: note.kind === 'todo' ? 'todo' : 'note',
        tags: [...(note.tags ?? [])],
        folder: typeof note.folder === 'string' ? note.folder : '',
      })).then(() => toast(t('templates.sablon_kaydedildi'))));
    },
  });
}
