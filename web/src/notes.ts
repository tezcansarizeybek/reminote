import { bindRecordMenu, deleteAction, recordMenuButton, type MenuAction } from './record-menu';
import { focusAction } from './focus';
import { locale, t } from './i18n';
import { asRemind, asRepeat, nextOccurrence, REMINDS, remindLabel, repeatChip, REPEATS, repeatLabel, selectOptions } from './tasks';
import { wireDictation } from './dictation';
import { haptic } from './native';
import { asColor, colorClass, pickColor, readSwatch, swatches } from './colors';
import { icons } from './icons';
import { attachmentIds } from './attachments';
import { byPosition, enableReorder, positionsFor } from './reorder';
import { hydrate, markdownHtml, plainText, toggleTask } from './preview';
import { currentUid, draft, openSpaces, remove, save, setViewingSpace, snapshot, spaceName, spacesFor, watch, type NoteDoc } from './sync';
import { onSpaces } from './spaces';
import { folderIcon, folderName, folderOf, foldersIn, isBuiltIn, pickFolder, storedFolder } from './folders';
import { readSpaceField, spaceBadge, spaceField } from './sharing';
import { background, dialog, esc, field, fmtDate, formDialog, toast, toLocalInput, val } from './ui';

// Only the primary list supplies defaults for the shell's create button.
let activeFolder: { kind: NoteDoc['kind']; name: string } | null = null;

/** Moves notes to a folder the user picks. */
export async function moveToFolder(list: NoteDoc[]) {
  if (!list.length) return false;
  const here = list.length === 1 ? folderOf(list[0]) : null;
  const to = await pickFolder(snapshot<NoteDoc>('notes'), here);
  if (to === undefined) return false;
  list.forEach((n) => folderOf(n) !== to && background(save('notes', { ...n, folder: storedFolder(to) })));
  toast(t('folders.tasindi', { p0: list.length, p1: folderName(to) }));
  return true;
}

export const autoTitle = (text: string) => {
  const line = plainText(text)
    .split('\n')
    .map((l) => l.trim())
    .find(Boolean);
  if (!line) return '';
  const words = line.split(/\s+/);
  const t = words.slice(0, 6).join(' ').slice(0, 60).replace(/[\s.,;:!?…-]+$/, '');
  return t.charAt(0).toLocaleUpperCase('tr') + t.slice(1) + (words.length > 6 ? '…' : '');
};

export const noteTitle = (n: NoteDoc) => n.title.trim() || autoTitle(n.content) || t("notes.basliksiz");

export function noteCard(n: NoteDoc): string {
  const late = n.kind === 'todo' && !n.is_done && n.due_at && new Date(n.due_at) < new Date();
  return `<article class="card note ${n.is_done ? 'done' : ''} ${n.is_pinned ? 'pinned' : ''} ${colorClass(n.color)}" data-id="${n.id}" tabindex="0"
      aria-label="${esc(noteTitle(n))}">
    <h3>${n.kind === 'todo' ? `<input type="checkbox" class="todo-box" data-done ${n.is_done ? 'checked' : ''} title="${esc(t("notes.tamamlandi"))}">` : ''}
      <span class="title">${esc(noteTitle(n))}</span>
      <button type="button" class="pin-toggle" data-pin aria-pressed="${n.is_pinned}"
        title="${esc(n.is_pinned ? t("notes.sabitlemeyi_kaldir") : t("notes.sabitle"))}" aria-label="${esc(n.is_pinned ? t("notes.sabitlemeyi_kaldir") : t("notes.sabitle"))}">${icons.pin}</button>
      ${recordMenuButton()}</h3>
    ${n.content ? `<div class="md">${markdownHtml(n.content)}</div>` : ''}
    <div class="meta">
      ${n.due_at ? `<span class="due ${late ? 'late' : ''}">⏰ ${fmtDate(n.due_at)}</span>` : ''}${n.kind === 'todo' ? repeatChip(n.repeat) : ''}
      ${n.has_audio ? `<span title="${esc(t("notes.telefondaki_ses_kaydi"))}">🎙</span>` : ''}
      ${n.tags.map((t) => `<span class="tag">#${esc(t)}</span>`).join('')}
      ${folderOf(n) ? `<span class="folder-chip">${folderIcon(folderOf(n))}${esc(folderName(folderOf(n)))}</span>` : ''}
      ${spaceBadge(n)}
      <span style="margin-left:auto">${fmtDate(n.updated_at)}</span>
    </div>
  </article>`;
}

const copyName = (title: string) => (title ? t("notes.kopya_baslik", { p0: title }) : '');

/** The right-click menu of a note or todo; `hint` letters also work on a focused card. */
function noteActions(n: NoteDoc, select: (id: string) => void): MenuAction[] {
  const actions: MenuAction[] = [
    { label: t("expense-import.duzenle"), icon: icons.edit, run: () => void openNoteEditor(n), hint: 'Enter' },
    {
      label: n.is_pinned ? t("notes.sabitlemeyi_kaldir") : t("notes.sabitle"),
      icon: n.is_pinned ? icons.pinOff : icons.pin,
      hint: 'P',
      run: () => background(save('notes', { ...n, is_pinned: !n.is_pinned })),
    },
  ];
  actions.push({ label: t('notes.share'), icon: icons.external, run: () => shareText(n) });
  actions.push({ label: t('folders.klasore_tasi'), icon: icons.moveTo, hint: 'M', run: () => void moveToFolder([n]) });
  actions.push({ label: t('bulk.sec'), icon: icons.select, hint: 'S', run: () => select(n.id) });
  actions.push({
    label: t('colors.renk'),
    icon: icons.palette,
    run: () => void pickColor(n.color).then((color) => color && color !== asColor(n.color) && background(save('notes', { ...n, color }))),
  });
  if (n.kind === 'todo') {
    actions.push({
      label: n.is_done ? t("notes.tamamlanmadi_olarak_isaretle") : t("notes.tamamlandi_olarak_isaretle"),
      icon: n.is_done ? icons.undo : icons.check,
      hint: 'X',
      run: () => completeTodo(n, !n.is_done),
    });
    if (!n.is_done) actions.push(focusAction({ id: n.id, coll: 'notes', title: n.title || t('notes.gorev') }));
  }
  actions.push(
    {
      label: n.kind === 'todo' ? t("notes.nota_cevir") : t("notes.goreve_cevir"),
      icon: n.kind === 'todo' ? icons.note : icons.todo,
      run: () => background(save('notes', { ...n, kind: n.kind === 'todo' ? 'note' : 'todo', is_done: false })),
    },
    {
      label: t("notes.cogalt"),
      icon: icons.copy,
      hint: 'D',
      run: () => {
        const copy = draft<NoteDoc>('notes', { ...n, id: undefined, created_at: '', updated_at: '', title: copyName(n.title), is_pinned: false } as Partial<NoteDoc>);
        background(save('notes', copy));
        toast(t("notes.kopya_olusturuldu"));
      },
    },
    {
      label: t("notes.metni_kopyala"),
      icon: icons.clipboard,
      hint: 'C',
      run: () => {
        const text = [n.title.trim(), plainText(n.content)].filter(Boolean).join('\n\n');
        navigator.clipboard.writeText(text).then(() => toast(t("notes.panoya_kopyalandi")), () => toast(t("notes.kopyalanamadi")));
      },
    },
    {
      label: t('templates.sablon_olarak_kaydet'),
      icon: icons.layout,
      run: () => void import('./templates').then((m) => m.saveAsTemplate(n)),
    },
    deleteAction('notes', n),
  );
  return actions;
}

function shareText(n: NoteDoc) {
  const text = [n.title.trim(), plainText(n.content)].filter(Boolean).join('\n\n');
  const label = esc(t('notes.share'));
  const dlg = dialog(`<div class="sheet"><h2>${label}</h2>
    <label class="field"><textarea aria-label="${label}" rows="9"></textarea></label>
    <div class="share-actions">
      ${typeof navigator.share === 'function' ? `<button class="btn primary" data-send>${label}</button>` : ''}
      <button class="btn" data-copy>${esc(t('notes.metni_kopyala'))}</button>
      <button class="btn" data-download>${esc(t('files.indir'))} (.txt)</button>
      <button class="btn" data-close>${esc(t('create.kapat'))}</button>
    </div></div>`);
  const area = dlg.querySelector('textarea')!;
  area.value = text;
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  dlg.querySelector('[data-send]')?.addEventListener('click', async () => {
    try {
      await navigator.share({ text: area.value });
      dlg.close();
    } catch (error) {
      if ((error as Error).name !== 'AbortError') area.select();
    }
  });
  dlg.querySelector('[data-copy]')!.addEventListener('click', async () => {
    try { await navigator.clipboard.writeText(area.value); toast(t('notes.panoya_kopyalandi')); }
    catch { area.select(); toast(t('notes.kopyalanamadi')); }
  });
  dlg.querySelector('[data-download]')!.addEventListener('click', () => {
    const link = document.createElement('a');
    link.href = URL.createObjectURL(new Blob([area.value], { type: 'text/plain;charset=utf-8' }));
    link.download = 'Reminote.txt';
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 30000);
  });
}

/** Clicks on note cards inside `root`: open, tick a todo, tick a checklist item. */
function bindNoteCards(root: HTMLElement, find: (id: string) => NoteDoc | undefined, select: (id: string) => void) {
  bindRecordMenu(root, 'notes', find, openNoteEditor, (n) => noteActions(n, select));
  root.addEventListener('click', (e) => {
    const target = e.target as HTMLElement;
    const card = target.closest<HTMLElement>('.card.note');
    const n = card && find(card.dataset.id!);
    if (!n) return;
    if (target.closest('[data-pin]')) {
      background(save('notes', { ...n, is_pinned: !n.is_pinned }));
      return;
    }
    if (target.matches('[data-done]')) {
      completeTodo(n, (target as HTMLInputElement).checked);
      return;
    }
    if (target.matches('[data-task]')) {
      const box = target as HTMLInputElement;
      background(save('notes', { ...n, content: toggleTask(n.content, Number(box.dataset.task), box.checked) }));
      return;
    }
    if (target.closest('a, audio')) return;
    openNoteEditor(n);
  });
}

export function renderNoteGrid(list: HTMLElement, items: NoteDoc[], empty: string) {
  if (!items.length) {
    list.innerHTML = `<div class="empty">${empty}</div>`;
    return;
  }
  const pinned = items.filter((n) => n.is_pinned);
  const rest = items.filter((n) => !n.is_pinned);
  const grid = (group: string, notes: NoteDoc[]) => `<div class="grid" data-drop data-group="${group}">${notes.map(noteCard).join('')}</div>`;
  list.innerHTML =
    pinned.length && rest.length
      ? `<div class="section-title">${t("notes.sabitlenenler")}</div>${grid('pinned', pinned)}
         <div class="section-title">${t("notes.digerleri")}</div>${grid('rest', rest)}`
      : grid(pinned.length ? 'pinned' : 'rest', items);
  hydrate(list);
}

/** Saves a new hand-made order of one group; moving across groups pins or unpins. */
function saveOrder(notes: NoteDoc[], id: string, order: string[], group: string) {
  const byId = new Map(notes.map((n) => [n.id, n]));
  const moved = byId.get(id);
  if (!moved) return;
  const pinned = group === 'pinned';
  const changes = positionsFor(order, id, (other) => {
    const p = byId.get(other)?.position;
    return typeof p === 'number' ? p : null;
  });
  for (const [noteId, position] of changes) {
    const n = byId.get(noteId)!;
    background(save('notes', { ...n, position, ...(noteId === id ? { is_pinned: pinned } : {}) }));
  }
  if (!changes.has(id) && moved.is_pinned !== pinned) background(save('notes', { ...moved, is_pinned: pinned }));
}

/** Separate lists share storage, card actions and the editor. */
export function mountNotes(host: HTMLElement, getQuery: () => string, kind: NoteDoc['kind']) {
  const tasks = kind === 'todo';
  const primary = !host.closest('.split-side');
  let currentFolder: string | null = null;
  let done = false;
  host.innerHTML = `
    ${tasks ? '' : `<h1 class="page-title">${esc(t('recipes.notlar'))}</h1>`}
    <div class="scope-tabs" role="tablist" aria-label="${esc(t(tasks ? 'notes.gorevler' : 'places.kimin_notlari'))}"></div>
    <div class="toolbar list-tools">
      ${tasks ? `<div class="seg">
        <button type="button" class="on" data-filter="open" aria-pressed="true">${esc(t('tasks.acik'))}</button>
        <button type="button" data-filter="done" aria-pressed="false">${esc(t('notes.tamamlanan'))}</button>
      </div>` : ''}
      <span class="status" data-note-count></span><span class="spacer"></span>
      ${tasks ? '' : `<button type="button" class="btn small" data-from-template title="${esc(t('templates.sablondan_not'))}">${icons.layout}<span class="hide-narrow">${t('templates.sablondan')}</span></button>`}
      <button type="button" class="btn small" data-select-mode title="${esc(t('bulk.sec'))}">${icons.select}<span class="hide-narrow">${t('bulk.sec')}</span></button>
    </div>
    <div data-folder-bar></div>
    <div data-note-list><div class="empty">${t('admin.yukleniyor')}</div></div>`;
  let notes: NoteDoc[] = [];
  const list = field<HTMLElement>(host, '[data-note-list]');
  // Private notes and each shared space's notes are kept apart: one tab each.
  const tabs = field<HTMLElement>(host, '.scope-tabs');
  const SCOPE_KEY = 'remi.notes.scope';
  let scope: string = localStorage.getItem(SCOPE_KEY) ?? 'personal';
  const drawTabs = () => {
    const spaces = openSpaces().filter((sp) => sp.modules.notes);
    if (scope !== 'personal' && scope !== 'all' && !spaces.some((sp) => sp.id === scope)) scope = 'personal';
    if (primary) setViewingSpace('notes', scope === 'all' ? undefined : scope === 'personal' ? null : scope);
    tabs.hidden = !spaces.length;
    const count = (id: string | null) => notes.filter((n) => (n._space ?? null) === id && matchesFilter(n)).length;
    const tab = (id: string, icon: string, label: string, n: number | null) =>
      `<button type="button" role="tab" class="scope-tab ${scope === id ? 'on' : ''}" aria-selected="${scope === id}" data-scope="${esc(id)}">${icon}<span>${esc(label)}</span>${n ? `<span class="n">${n}</span>` : ''}</button>`;
    tabs.innerHTML = tab('personal', icons.lock, t('places.kisisel'), count(null))
      + spaces.map((sp) => tab(sp.id, icons.users, sp.name, count(sp.id))).join('')
      + tab('all', icons.grid, t('fridge.tumu'), null);
  };
  tabs.addEventListener('click', (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>('[data-scope]');
    if (!b) return;
    endSelect();
    currentFolder = null;
    scope = b.dataset.scope!;
    if (primary) localStorage.setItem(SCOPE_KEY, scope);
    drawTabs();
    render();
  });
  // ---- Folders: tiles at the top level, a header with a way back inside one.
  const folderBar = field<HTMLElement>(host, '[data-folder-bar]');
  const matchesFilter = (n: NoteDoc) => !tasks || n.is_done === done;
  const drawFolders = (visible: NoteDoc[], searching: boolean) => {
    const folders = foldersIn(visible);
    if (currentFolder && !folders.includes(currentFolder) && !notes.some((n) => inScope(n) && folderOf(n) === currentFolder)) currentFolder = null;
    if (primary) activeFolder = currentFolder && !searching ? { kind, name: currentFolder } : null;
    list.classList.toggle('in-folder', !!currentFolder && !searching);
    if (searching) { folderBar.innerHTML = ''; return; }
    if (currentFolder) {
      const f = currentFolder;
      folderBar.innerHTML = `<div class="folder-head">
        <button type="button" class="btn small" data-folder-up>${icons.back}<span>${esc(t(tasks ? 'notes.gorevler' : 'folders.tum_notlar'))}</span></button>
        <h3><span class="folder-ico">${folderIcon(f)}</span>${esc(folderName(f))}</h3>
        ${isBuiltIn(f) ? '' : `<button type="button" class="btn small" data-folder-act="rename">${icons.edit}<span class="hide-narrow">${esc(t('folders.yeniden_adlandir'))}</span></button>`}
        <button type="button" class="btn small" data-folder-act="empty" title="${esc(t('folders.klasoru_kaldir_aciklama'))}">${icons.folderOpen}<span class="hide-narrow">${esc(t('folders.klasoru_kaldir'))}</span></button>
      </div>`;
      return;
    }
    folderBar.innerHTML = folders.length
      ? `<div class="folder-row">${folders.map((f) => {
          const inside = visible.filter((n) => folderOf(n) === f);
          const open = inside.filter((n) => n.kind === 'todo' && !n.is_done && n.due_at).sort((a, b) => String(a.due_at).localeCompare(String(b.due_at)))[0];
          return `<button type="button" class="folder-tile" data-folder="${esc(f)}">
            <span class="folder-ico">${folderIcon(f)}</span>
            <span class="folder-text"><b>${esc(folderName(f))}</b>
              <small>${esc(t('notes.kayit', { p0: inside.length }))}${open ? ` · ${esc(t('folders.siradaki', { p0: noteTitle(open) }))}` : ''}</small></span></button>`;
        }).join('')}</div>`
      : '';
  };
  folderBar.addEventListener('click', (e) => {
    const target = e.target as HTMLElement;
    const tile = target.closest<HTMLElement>('[data-folder]');
    if (tile) {
      currentFolder = tile.dataset.folder!;
      render();
      host.scrollIntoView({ block: 'start', behavior: 'smooth' });
      return;
    }
    if (target.closest('[data-folder-up]')) {
      currentFolder = null;
      render();
      return;
    }
    const act = target.closest<HTMLElement>('[data-folder-act]')?.dataset.folderAct;
    const f = currentFolder;
    if (!act || !f) return;
    const inside = notes.filter((n) => inScope(n) && folderOf(n) === f);
    if (act === 'rename') {
      const name = prompt(t('folders.yeni_ad'), f)?.trim();
      if (!name || name === f) return;
      inside.forEach((n) => background(save('notes', { ...n, folder: name })));
      currentFolder = name;
    } else if (act === 'empty') {
      if (!confirm(t('folders.klasoru_kaldir_onay', { p0: folderName(f), p1: inside.length }))) return;
      inside.forEach((n) => background(save('notes', { ...n, folder: '' })));
      currentFolder = null;
    }
  });

  const inScope = (n: NoteDoc) => scope === 'all' || !openSpaces().some((sp) => sp.modules.notes) || (n._space ?? null) === (scope === 'personal' ? null : scope);

  const render = () => {
    const q = getQuery().trim().toLocaleLowerCase(locale());
    const visible = notes.filter((n) => inScope(n) && matchesFilter(n));
    drawFolders(visible, !!q);
    const items = visible
      .filter((n) => {
        if (!q) return folderOf(n) === currentFolder;
        return [n.title, plainText(n.content), n.tags.join(' '), String(n.transcript ?? '')]
          .join('\n')
          .toLocaleLowerCase(locale())
          .includes(q);
      })
      .sort((a, b) => Number(b.is_pinned) - Number(a.is_pinned) || byPosition(a, b));
    field(host, '[data-note-count]').textContent = t('notes.kayit', { p0: q || currentFolder ? items.length : visible.length });
    shown = items;
    const hasFolders = !q && !currentFolder && visible.length > items.length;
    const empty = q ? t(tasks ? 'palette.sonuc_yok' : 'notes.eslesen_not_yok')
      : currentFolder ? t('folders.klasor_bos')
      : tasks ? t('home.liste_bos')
      : t('notes.henuz_not_yok_ekle_ile_ekleyin');
    list.hidden = !items.length && hasFolders;
    renderNoteGrid(list, items, empty);
    paintSelection();
    if (focusAfterRender) {
      list.querySelector<HTMLElement>(`[data-id="${focusAfterRender}"]`)?.focus({ preventScroll: false });
      focusAfterRender = '';
    }
  };

  host.querySelectorAll<HTMLButtonElement>('[data-filter]').forEach((b) =>
    b.addEventListener('click', () => {
      endSelect();
      done = b.dataset.filter === 'done';
      host.querySelectorAll('[data-filter]').forEach((x) => {
        x.classList.toggle('on', x === b);
        x.setAttribute('aria-pressed', String(x === b));
      });
      drawTabs();
      render();
    }),
  );
  // ---- Selecting several notes: from the "Select" button, Ctrl/Shift+click, or a card's menu.
  let shown: NoteDoc[] = [];
  let selected: Set<string> | null = null;
  let lastPicked = '';
  const bar = document.createElement('div');
  bar.className = 'bulk-bar';
  bar.hidden = true;
  host.append(bar);
  const picked = () => notes.filter((n) => selected?.has(n.id));
  const paintSelection = () => {
    list.classList.toggle('selecting', !!selected);
    host.querySelector('[data-select-mode]')?.classList.toggle('on', !!selected);
    list.querySelectorAll<HTMLElement>('.card.note').forEach((c) => {
      const on = !!selected?.has(c.dataset.id!);
      c.classList.toggle('selected', on);
      c.setAttribute('aria-selected', String(on));
    });
    bar.hidden = !selected;
    if (!selected) return;
    const list_ = picked();
    const todos = list_.filter((n) => n.kind === 'todo' && !n.is_done);
    const allPinned = list_.length > 0 && list_.every((n) => n.is_pinned);
    const spaces = spacesFor('notes');
    bar.innerHTML = `<span class="bulk-count">${esc(t('bulk.secildi', { p0: list_.length }))}</span>
      <button type="button" class="btn small" data-bulk="all">${esc(shown.length && shown.every((n) => selected!.has(n.id)) ? t('bulk.secimi_temizle') : t('bulk.tumunu_sec'))}</button>
      <span class="spacer"></span>
      ${todos.length ? `<button type="button" class="btn small" data-bulk="done" ${list_.length ? '' : 'disabled'}>${icons.check}<span>${esc(t('bulk.tamamla'))}</span></button>` : ''}
      <button type="button" class="btn small" data-bulk="pin" ${list_.length ? '' : 'disabled'}>${allPinned ? icons.pinOff : icons.pin}<span>${esc(allPinned ? t('notes.sabitlemeyi_kaldir') : t('notes.sabitle'))}</span></button>
      <button type="button" class="btn small" data-bulk="folder" ${list_.length ? '' : 'disabled'}>${icons.moveTo}<span>${esc(t('folders.klasore_tasi'))}</span></button>
      ${spaces.length ? `<select class="bulk-space" data-bulk-space ${list_.length ? '' : 'disabled'} aria-label="${esc(t('sharing.kimler_gorsun'))}">
        <option value="">${esc(t('bulk.alana_tasi'))}</option>
        <option value="@me">🔒 ${esc(t('sharing.yalnizca_ben'))}</option>
        ${spaces.map((sp) => `<option value="${esc(sp.id)}">👥 ${esc(sp.name)}</option>`).join('')}</select>` : ''}
      <button type="button" class="btn small danger" data-bulk="delete" ${list_.length ? '' : 'disabled'}>${icons.trash}<span>${esc(t('notes.sil'))}</span></button>
      <button type="button" class="icon-btn" data-bulk="exit" title="${esc(t('bulk.secimden_cik'))}" aria-label="${esc(t('bulk.secimden_cik'))}">${icons.close}</button>`;
  };
  const startSelect = (id?: string) => {
    selected ??= new Set();
    if (id) { selected.add(id); lastPicked = id; }
    haptic();
    paintSelection();
  };
  const endSelect = () => {
    selected = null;
    paintSelection();
  };
  const togglePick = (id: string, range: boolean) => {
    if (!selected) return;
    if (range && lastPicked) {
      const ids = [...list.querySelectorAll<HTMLElement>('.card.note')].map((c) => c.dataset.id!);
      const [a, b] = [ids.indexOf(lastPicked), ids.indexOf(id)].sort((x, y) => x - y);
      if (a >= 0) ids.slice(a, b + 1).forEach((x) => selected!.add(x));
    } else if (selected.has(id)) selected.delete(id);
    else selected.add(id);
    lastPicked = id;
    paintSelection();
  };
  host.querySelector('[data-select-mode]')!.addEventListener('click', () => (selected ? endSelect() : startSelect()));
  host.querySelector('[data-from-template]')?.addEventListener('click', () => void import('./templates').then((m) => m.openTemplatePicker()));
  list.addEventListener('click', (e) => {
    const card = (e.target as HTMLElement).closest<HTMLElement>('.card.note');
    if (!card) return;
    const mod = e.ctrlKey || e.metaKey || e.shiftKey;
    if (!selected && !mod) return;
    if ((e.target as HTMLElement).closest('a') && !mod) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (!selected) startSelect();
    togglePick(card.dataset.id!, e.shiftKey);
  }, { capture: true });
  const onKey = (e: KeyboardEvent) => {
    if (!selected || document.querySelector('dialog[open]')) return;
    if (e.key === 'Escape') { e.preventDefault(); endSelect(); }
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a' && !(e.target as HTMLElement).closest('input, textarea, [contenteditable]')) {
      e.preventDefault();
      shown.forEach((n) => selected!.add(n.id));
      paintSelection();
    } else if (e.key === 'Delete' && !(e.target as HTMLElement).closest('input, textarea, [contenteditable]')) {
      e.preventDefault();
      bar.querySelector<HTMLButtonElement>('[data-bulk=delete]')?.click();
    }
  };
  document.addEventListener('keydown', onKey);
  bar.addEventListener('change', (e) => {
    const sel = (e.target as HTMLElement).closest<HTMLSelectElement>('[data-bulk-space]');
    if (!sel || !sel.value) return;
    const to = sel.value === '@me' ? null : sel.value;
    const list_ = picked().filter((n) => (n._space ?? null) !== to);
    list_.forEach((n) => background(save('notes', { ...n, _space: to })));
    toast(t('bulk.alana_tasindi', { p0: list_.length, p1: to ? spaceName(to) : t('sharing.yalnizca_ben') }));
    endSelect();
  });
  bar.addEventListener('click', (e) => {
    const act = (e.target as HTMLElement).closest<HTMLElement>('[data-bulk]')?.dataset.bulk;
    if (!act || !selected) return;
    const list_ = picked();
    if (act === 'exit') return endSelect();
    if (act === 'all') {
      const every = shown.every((n) => selected!.has(n.id));
      shown.forEach((n) => (every ? selected!.delete(n.id) : selected!.add(n.id)));
      return paintSelection();
    }
    if (!list_.length) return;
    if (act === 'done') {
      list_.filter((n) => n.kind === 'todo' && !n.is_done).forEach((n) => completeTodo(n, true));
      return endSelect();
    }
    if (act === 'pin') {
      const pin = !list_.every((n) => n.is_pinned);
      list_.forEach((n) => n.is_pinned !== pin && background(save('notes', { ...n, is_pinned: pin })));
      return endSelect();
    }
    if (act === 'folder') return void moveToFolder(list_).then((moved) => moved && endSelect());
    if (act === 'delete') {
      if (!confirm(t('bulk.silinsin_mi', { p0: list_.length }))) return;
      list_.forEach((n) => background(remove('notes', n.id, n), t('expenses.silinemedi')));
      endSelect();
      haptic();
      toast(t('bulk.silindi', { p0: list_.length }), {
        label: t('bulk.geri_al'),
        run: () => list_.forEach((n) => background(save('notes', { ...n }))),
      });
    }
  });

  bindNoteCards(list, (id) => notes.find((n) => n.id === id), startSelect);
  const reorderable = () => !getQuery().trim() && !selected;
  list.classList.add('reorderable');
  enableReorder(list, {
    enabled: reorderable,
    onDrop: ({ id, order, container }) => saveOrder(notes, id, order, container.dataset.group ?? 'rest'),
  });
  list.addEventListener('keydown', (e) => {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') || !reorderable()) return;
    const card = (e.target as HTMLElement).closest<HTMLElement>('.card.note');
    const grid = card?.parentElement;
    if (!card || !grid) return;
    e.preventDefault();
    const order = [...grid.querySelectorAll<HTMLElement>(':scope > [data-id]')].map((el) => el.dataset.id!);
    const i = order.indexOf(card.dataset.id!);
    const j = i + (e.key === 'ArrowUp' ? -1 : 1);
    if (j < 0 || j >= order.length) return;
    [order[i], order[j]] = [order[j], order[i]];
    focusAfterRender = card.dataset.id!;
    saveOrder(notes, card.dataset.id!, order, grid.dataset.group ?? 'rest');
  });
  let focusAfterRender = '';
  const stopNotes = watch<NoteDoc>('notes', (docs) => {
    notes = docs.filter((n) => n.kind === kind);
    drawTabs();
    render();
  });
  const stopSpaces = onSpaces(() => { drawTabs(); render(); });
  drawTabs();
  return {
    searchPlaceholder: t(tasks ? 'tasks.search' : 'home.notlarda_ara'),
    refresh: render,
    stop: () => {
      stopNotes();
      stopSpaces();
      if (primary) {
        activeFolder = null;
        setViewingSpace('notes', undefined);
      }
      document.removeEventListener('keydown', onKey);
      bar.remove();
    },
  };
}

/** `preset` prefills a new note (from a template). */
export async function openNoteEditor(existing: NoteDoc | null, kind: 'note' | 'todo' = 'note', preset: Partial<NoteDoc> | null = null) {
  const uid = currentUid();
  const module = await import('./editor').catch(() => null);
  if (!module) {
    toast(t("notes.not_duzenleyicisi_acilamadi_sayfayi_yenileyip_tekrar"));
    return;
  }
  if (!uid || currentUid() !== uid) return;
  let currentKind = existing?.kind ?? preset?.kind ?? kind;
  const fresh = existing ? null : preset;
  const currentFolder = activeFolder?.kind === currentKind ? activeFolder.name : null;
  let pinned = existing?.is_pinned ?? false;
  const dlg = dialog(
    `<form class="editor" method="dialog">
      <div class="head">
        <div class="seg"><button type="button" data-kind="note">${t("notes.not")}</button><button type="button" data-kind="todo">${t("notes.gorev")}</button></div>
        <span style="flex:1"></span>
        ${existing || preset ? '' : `<button type="button" class="btn small" id="templateBtn" title="${esc(t('templates.sablondan_not'))}">${icons.layout}<span class="hide-narrow">${t('templates.sablondan')}</span></button>`}
        <button type="button" class="icon-btn pin-toggle" id="pinBtn" title="${esc(t("notes.sabitle"))}" aria-label="${esc(t("notes.sabitle"))}">${icons.pin}</button>
        <button type="button" class="icon-btn" id="closeBtn" title="${esc(t("notes.kapat_esc"))}">✕</button>
      </div>
      <div class="content">
        <input class="title-input" id="title" aria-label="${esc(t("editor.baslik"))}" placeholder="${esc(t("editor.baslik"))}" value="${esc(existing?.title ?? fresh?.title ?? '')}">
        <div id="body"></div>
        <div class="note-dictation"><button type="button" class="btn" id="dictation">${t("notes.dikte", { p1: (icons.mic) })}</button></div>
        ${existing?.has_audio ? `<div class="hint">${t("notes.bu_notun_sesli_notu_yalnizca_telefonda")}</div>` : ''}
        ${existing?.transcript ? `<div class="hint"><b>${t("notes.dokum")}</b> ${esc(existing.transcript)}</div>` : ''}
        <div class="opts">
          <label class="todo-only">${t("notes.hatirlatma")} <input type="datetime-local" id="due" value="${toLocalInput(existing?.due_at ?? fresh?.due_at)}"></label>
          <label class="todo-only">${t('tasks.hatirlatici')} <select id="remind">${selectOptions(REMINDS, asRemind(existing?.remind), remindLabel, (v) => (v === null ? '' : String(v)))}</select></label>
          <label class="todo-only">${t('tasks.tekrar')} <select id="repeat">${selectOptions(REPEATS, asRepeat(existing?.repeat), repeatLabel)}</select></label>
          <label class="todo-only"><input type="checkbox" id="done" ${existing?.is_done ? 'checked' : ''}> ${t("notes.tamamlandi")}</label>
          <label>${t('folders.klasor')} <input type="text" id="folder" list="folderNames" maxlength="60" placeholder="${esc(t('folders.klasorsuz'))}" value="${esc(existing ? (folderOf(existing) ? folderName(folderOf(existing)) : '') : typeof fresh?.folder === 'string' && fresh.folder ? folderName(fresh.folder) : currentFolder ? folderName(currentFolder) : '')}">
            <datalist id="folderNames">${foldersIn(snapshot<NoteDoc>('notes')).map((f) => `<option value="${esc(folderName(f))}">`).join('')}</datalist></label>
          <label>${t("notes.etiketler")} <input type="text" id="tags" placeholder="${esc(t("notes.is_ev"))}" value="${esc((existing?.tags ?? fresh?.tags)?.join(', ') ?? '')}"></label>
          ${spaceField('notes', existing ?? draft<NoteDoc>('notes'))}
          <div class="opts-wide"><span class="opts-label">${t('colors.renk')}</span>${swatches(existing?.color)}</div>
        </div>
      </div>
      <div class="foot">
        ${existing ? `<button type="button" class="btn danger" id="del">${t("notes.sil")}</button>` : ''}
        <span class="spacer"></span>
        <button type="button" class="btn" id="cancel">${t("ai.vazgec")}</button>
        <button type="submit" class="btn primary">${t("ai.kaydet")}</button>
      </div>
    </form>`,
    'wide',
  );
  const $ = <T extends HTMLElement>(s: string) => field<T>(dlg, s);
  dlg.setAttribute('aria-label', existing ? t("expenses.kaydi_duzenle") : t("notes.not_veya_gorev_ekle"));
  // The editor takes the chosen colour as you pick it.
  const tint = () => {
    dlg.classList.forEach((c) => c.startsWith('note-c-') && dlg.classList.remove(c));
    const c = colorClass(readSwatch(dlg));
    if (c) dlg.classList.add(c);
  };
  tint();
  dlg.addEventListener('change', (e) => (e.target as HTMLInputElement).name === 'color' && tint());
  const rich = module.createEditor($('#body'), existing?.content ?? fresh?.content ?? '');
  const readDraft = () => JSON.stringify({
    title: $<HTMLInputElement>('#title').value,
    content: rich.markdown(),
    kind: currentKind,
    pinned,
    due: $<HTMLInputElement>('#due').value,
    done: $<HTMLInputElement>('#done').checked,
    tags: $<HTMLInputElement>('#tags').value,
    repeat: $<HTMLSelectElement>('#repeat').value,
    remind: $<HTMLSelectElement>('#remind').value,
    color: readSwatch(dlg),
  });
  const initialDraft = readDraft();
  $('#dictation').addEventListener('click', () => {
    const sheet = formDialog({
      title: t("notes.notu_dikte_et"),
      body: `<label class="field">${t("notes.metin")}<textarea name="text" rows="4" maxlength="4000" required></textarea></label>
        <div><button class="btn" type="button" data-dictate>${t("create.konusarak_yaz")}</button></div>
        <div class="hint" role="status"></div>`,
      submitLabel: t("notes.nota_ekle"),
      onSubmit: (form) => {
        const area = form.querySelector('textarea')!;
        if (!dlg.open || area.readOnly || !val(form, 'text')) return false;
        rich.editor.commands.insertContentAt(rich.editor.state.doc.content.size, {
          type: 'paragraph', content: [{ type: 'text', text: val(form, 'text') }],
        });
      },
    });
    wireDictation(sheet, sheet.querySelector('textarea')!, sheet.querySelector('[data-dictate]')!, sheet.querySelector('[role=status]')!);
  });
  dlg.addEventListener('close', () => rich.destroy());

  const sync = () => {
    dlg.querySelectorAll<HTMLButtonElement>('[data-kind]').forEach((b) => {
      const selected = b.dataset.kind === currentKind;
      b.classList.toggle('on', selected);
      b.setAttribute('aria-pressed', String(selected));
    });
    dlg.querySelectorAll<HTMLElement>('.todo-only').forEach((el) => el.classList.toggle('hidden', currentKind !== 'todo'));
    $('#pinBtn').classList.toggle('on', pinned);
    $('#pinBtn').setAttribute('aria-pressed', String(pinned));
  };
  dlg.querySelectorAll<HTMLButtonElement>('[data-kind]').forEach((b) =>
    b.addEventListener('click', () => {
      currentKind = b.dataset.kind as 'note' | 'todo';
      sync();
    }),
  );
  $('#pinBtn').addEventListener('click', () => {
    pinned = !pinned;
    sync();
  });
  const close = () => {
    if (readDraft() !== initialDraft && !confirm(t("notes.kaydedilmemis_degisiklikler_silinsin_mi"))) return;
    dlg.close();
  };
  $('#closeBtn').addEventListener('click', close);
  dlg.querySelector('#templateBtn')?.addEventListener('click', () => {
    if (readDraft() !== initialDraft && !confirm(t("notes.kaydedilmemis_degisiklikler_silinsin_mi"))) return;
    dlg.close();
    void import('./templates').then((m) => m.openTemplatePicker());
  });
  $('#cancel').addEventListener('click', close);
  dlg.addEventListener('cancel', (e) => {
    e.preventDefault();
    close();
  });
  dlg.querySelector('#del')?.addEventListener('click', () => {
    if (!existing || !confirm(t("notes.bu_not_silinsin_mi"))) return;
    background(remove('notes', existing.id, existing), t("expenses.silinemedi"));
    dlg.close();
  });
  $<HTMLFormElement>('form').addEventListener('submit', (e) => {
    e.preventDefault();
    if (rich.isBusy()) {
      $<HTMLElement>('.rich-status').textContent = t("notes.once_ses_kaydini_bitirin_veya_ekin");
      return;
    }
    const title = $<HTMLInputElement>('#title').value.trim();
    const content = rich.markdown();
    if (!title && !content) {
      dlg.close();
      return;
    }
    const due = $<HTMLInputElement>('#due').value;
    const base = existing ?? draft<NoteDoc>('notes');
    background(
      save<NoteDoc>('notes', {
        ...base,
        _space: readSpaceField($<HTMLFormElement>('form'), base),
        title,
        content,
        kind: currentKind,
        is_pinned: pinned,
        ...todoTiming(
          currentKind === 'todo' && $<HTMLInputElement>('#done').checked && !existing?.is_done,
          currentKind === 'todo' && due ? new Date(due).toISOString() : null,
          currentKind === 'todo' ? asRepeat($<HTMLSelectElement>('#repeat').value) : 'none',
          currentKind === 'todo' && $<HTMLInputElement>('#done').checked,
        ),
        repeat: currentKind === 'todo' ? asRepeat($<HTMLSelectElement>('#repeat').value) : 'none',
        remind: $<HTMLSelectElement>('#remind').value === '' ? null : Number($<HTMLSelectElement>('#remind').value),
        tags: $<HTMLInputElement>('#tags')
          .value.split(',')
          .map((t) => t.trim().replace(/^#/, ''))
          .filter(Boolean),
        attachments: attachmentIds(content),
        color: readSwatch(dlg),
        ...folderField(existing, $<HTMLInputElement>('#folder').value),
      }),
    );
    dlg.close();
  });
  sync();
  if (existing || fresh?.content) rich.editor.commands.focus('end');
  else $<HTMLInputElement>('#title').focus();
}

/** The `folder` to store from the editor's text: unchanged when the shown name was left alone. */
function folderField(existing: NoteDoc | null, typed: string): { folder?: string } {
  const name = typed.trim();
  const before = existing ? folderOf(existing) : null;
  if (existing && name === (before ? folderName(before) : '')) return {};
  // A built-in folder's shown name picks that folder.
  const builtIn = foldersIn(snapshot<NoteDoc>('notes')).find((f) => isBuiltIn(f) && folderName(f) === name);
  if (builtIn) return existing && before === builtIn ? {} : { folder: builtIn };
  return { folder: name };
}

/** Done and due for a saved to-do: finishing a repeating one moves it to its next time instead. */
function todoTiming(finishing: boolean, due: string | null, repeat: ReturnType<typeof asRepeat>, done: boolean) {
  const next = finishing && due ? nextOccurrence(due, repeat) : null;
  if (next) {
    toast(t('tasks.sonraki_tekrar', { p0: fmtDate(next) }));
    return { is_done: false, due_at: next };
  }
  return { is_done: done, due_at: due };
}

/** Marks a to-do done (or open again); a repeating one moves on to its next time. */
export function completeTodo(n: NoteDoc, done: boolean) {
  if (done) haptic();
  const next = done && n.due_at ? nextOccurrence(n.due_at, asRepeat(n.repeat)) : null;
  if (next) {
    toast(t('tasks.sonraki_tekrar', { p0: fmtDate(next) }));
    return void background(save('notes', { ...n, is_done: false, due_at: next }));
  }
  void background(save('notes', { ...n, is_done: done }));
}
