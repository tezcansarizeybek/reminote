import { bindRecordMenu, deleteAction, recordMenuButton, type MenuAction } from './record-menu';
import { focusAction } from './focus';
import { parseWhen } from './when';
import { locale, t } from './i18n';
import { asRemind, asRepeat, nextOccurrence, repeatDay, REMINDS, remindLabel, repeatChip, REPEATS, repeatLabel, selectOptions } from './tasks';
import { wireDictation } from './dictation';
import { haptic } from './native';
import { asColor, colorClass, pickColor, readSwatch, swatches } from './colors';
import { isAllDay, overdue } from './due';
import { icons } from './icons';
import { liveUpdates } from './api';
import { commentChip, mountComments } from './comments';
import { openNoteHistory } from './note-history';
import { attachmentIds, mergeNote, sameNote } from './note-merge';
import { byPosition, enableReorder, positionsFor } from './reorder';
import { trimAttachmentCache } from './attachments';
import { hydrate, markdownHtml, plainText, toggleTask } from './preview';
import { currentUid, loadNote, loadPreview, draft, openSpaces, remove, removeForever, save, setViewingSpace, snapshot, spaceName, spacesFor, watch, type NoteDoc } from './sync';
import { nextOccasion } from './occasions';
import { onSpaces } from './spaces';
import { folderIcon, folderName, folderOf, foldersIn, isBuiltIn, isSpecial, pickFolder, storedFolder } from './folders';
import { readSpaceField, spaceBadge, spaceField } from './sharing';
import { ask, askText, background, dialog, emptyState, esc, field, fmtDate, formDialog, toast, toLocalInput, val } from './ui';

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

export const noteTitle = (n: NoteDoc) => n.title.trim() || autoTitle(n.content || String(n._firstLine ?? '')) || t("notes.basliksiz");

const previewHeight = (n: NoteDoc) => Math.min(12, Number(n._lines) || 1) * 1.5;

export function noteCard(n: NoteDoc): string {
  const height = n.content || n._hasBody ? previewHeight(n) : 0;
  return `<article class="card note ${n.is_done ? 'done' : ''} ${n.is_pinned ? 'pinned' : ''} ${colorClass(n.color)}" data-id="${n.id}" tabindex="0"
      aria-label="${esc(noteTitle(n))}" style="min-height:calc(116px + ${height * 0.93}rem)">
    <h3 class="stub"><span class="title">${esc(noteTitle(n))}</span></h3>
  </article>`;
}

function cardDetails(n: NoteDoc) {
  const late = n.kind === 'todo' && !n.is_done && n.due_at && overdue(n.due_at, isAllDay(n));
  return `<h3>${n.kind === 'todo' ? `<input type="checkbox" class="todo-box" data-done ${n.is_done ? 'checked' : ''} title="${esc(t("notes.tamamlandi"))}">` : ''}
      <span class="title">${esc(noteTitle(n))}</span>
      <button type="button" class="pin-toggle" data-pin aria-pressed="${n.is_pinned}"
        title="${esc(n.is_pinned ? t("notes.sabitlemeyi_kaldir") : t("notes.sabitle"))}" aria-label="${esc(n.is_pinned ? t("notes.sabitlemeyi_kaldir") : t("notes.sabitle"))}">${icons.pin}</button>
      ${recordMenuButton()}</h3>
    ${n.content || n._hasBody ? `<div class="md" data-preview style="height:${previewHeight(n)}em"></div>` : ''}
    <div class="meta">
      ${n.due_at ? `<span class="due ${late ? 'late' : ''}">${icons.bell}${fmtDate(n.due_at)}</span>` : ''}${n.kind === 'todo' ? repeatChip(n.repeat) : ''}
      ${n.has_audio ? `<span title="${esc(t("notes.telefondaki_ses_kaydi"))}">${icons.mic}</span>` : ''}
      ${n.tags.map((t) => `<span class="tag">#${esc(t)}</span>`).join('')}
      ${folderOf(n) ? `<span class="folder-chip">${folderIcon(folderOf(n))}${esc(folderName(folderOf(n)))}</span>` : ''}
      ${spaceBadge(n)}${commentChip(n.id)}
      <span style="margin-left:auto">${fmtDate(n.updated_at)}</span>
    </div>`;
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
  actions.push({ label: t('notes.share'), icon: icons.external, run: () => background(loadNote(n).then(shareText)) });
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
      run: () => background(loadNote(n).then((n) => {
        const copy = draft<NoteDoc>('notes', { ...n, id: undefined, created_at: '', updated_at: '', title: copyName(n.title), is_pinned: false } as Partial<NoteDoc>);
        background(save('notes', copy));
        toast(t("notes.kopya_olusturuldu"));
      })),
    },
    {
      label: t("notes.metni_kopyala"),
      icon: icons.clipboard,
      hint: 'C',
      run: () => background(loadNote(n).then((n) => {
        const text = [n.title.trim(), plainText(n.content)].filter(Boolean).join('\n\n');
        navigator.clipboard.writeText(text).then(() => toast(t("notes.panoya_kopyalandi")), () => toast(t("notes.kopyalanamadi")));
      })),
    },
    {
      label: t('templates.sablon_olarak_kaydet'),
      icon: icons.layout,
      run: () => background(loadNote(n).then(async (full) => (await import('./templates')).saveAsTemplate(full))),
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
      background(loadNote(n).then((full) => save('notes', { ...full, content: toggleTask(full.content, Number(box.dataset.task), box.checked) })));
      return;
    }
    if (target.closest('a, audio')) return;
    openNoteEditor(n);
  });
}

const previews = new WeakMap<HTMLElement, IntersectionObserver>();

export function renderNoteGrid(list: HTMLElement, items: NoteDoc[], empty: string, icon = icons.note) {
  previews.get(list)?.disconnect();
  if (!items.length) {
    list.innerHTML = emptyState(icon, empty);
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
  const byId = new Map(items.map((n) => [n.id, n]));
  const visible = new Set<HTMLElement>();
  const queue = new Set<HTMLElement>();
  let active = 0;
  const drain = () => {
    while (active < 4 && queue.size) {
      const card = queue.values().next().value!;
      queue.delete(card);
      const n = byId.get(card.dataset.id!);
      if (!n || !card.isConnected) continue;
      active++;
      void loadPreview(n).then((text) => {
        if (!visible.has(card) || !card.isConnected) return;
        const preview = card.querySelector<HTMLElement>('[data-preview]')!;
        preview.style.height = '';
        preview.innerHTML = markdownHtml(text);
        hydrate(preview);
      }).catch(() => {
        // The title still opens the editor, which retries and reports a failure.
      }).finally(() => { active--; drain(); });
    }
  };
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      const card = entry.target as HTMLElement;
      const n = byId.get(card.dataset.id!);
      if (!n || !card.isConnected) continue;
      if (entry.isIntersecting) {
        visible.add(card);
        if (card.firstElementChild?.classList.contains('stub')) {
          card.innerHTML = cardDetails(n);
          card.style.minHeight = '';
        }
        const preview = card.querySelector<HTMLElement>('[data-preview]');
        if (preview && !preview.childNodes.length) queue.add(card);
      } else if (visible.delete(card)) {
        queue.delete(card);
        if (card.contains(document.activeElement) || Array.from(card.querySelectorAll('audio')).some((a) => !a.paused)) continue;
        // Preserve the measured height so releasing a card doesn't move the next column.
        card.style.minHeight = entry.boundingClientRect.height + 'px';
        card.innerHTML = `<h3 class="stub"><span class="title">${esc(noteTitle(n))}</span></h3>`;
        trimAttachmentCache();
      }
    }
    drain();
  });
  previews.set(list, observer);
  list.querySelectorAll('.card.note').forEach((card) => observer.observe(card));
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
    <div class="scope-tabs" role="tablist" aria-label="${esc(t(tasks ? 'notes.gorevler' : 'places.kimin_notlari'))}"></div>
    ${tasks ? `<form class="line-add task-add"><input name="title" maxlength="300" autocomplete="off" enterkeyhint="done" aria-label="${esc(t('shortcuts.yeni_gorev'))}" placeholder="${esc(t('tasks.hizli_ekle'))}">
      <button class="btn primary">${icons.plus}<span class="hide-narrow">${esc(t('admin.ekle'))}</span></button></form>` : ''}
    <div class="toolbar list-tools">
      ${tasks ? `<div class="seg">
        <button type="button" class="on" data-filter="open" aria-pressed="true">${esc(t('tasks.acik'))}</button>
        <button type="button" data-filter="done" aria-pressed="false">${esc(t('notes.tamamlanan'))}</button>
      </div>` : ''}
      <span class="status" data-note-count></span>
      <button type="button" class="btn small" data-search-body hidden>${esc(t('notes.search_body'))}</button><span class="spacer"></span>
      ${tasks ? '' : `<button type="button" class="btn small" data-from-template title="${esc(t('templates.sablondan_not'))}">${icons.layout}<span class="hide-narrow">${t('templates.sablondan')}</span></button>`}
      <button type="button" class="btn small" data-select-mode title="${esc(t('bulk.sec'))}">${icons.select}<span class="hide-narrow">${t('bulk.sec')}</span></button>
    </div>
    <div data-folder-bar></div>
    <div data-note-list><div class="empty">${t('admin.yukleniyor')}</div></div>`;
  let notes: NoteDoc[] = [];
  const list = field<HTMLElement>(host, '[data-note-list]');
  list.classList.toggle('task-list', tasks);
  // A task in one line; a time in it ("yarın 9'da") becomes its date, as the editor offers.
  host.querySelector<HTMLFormElement>('.task-add')?.addEventListener('submit', (e) => {
    e.preventDefault();
    const line = field(e.currentTarget as HTMLElement, 'input'), text = line.value.trim();
    if (!text) return;
    const when = parseWhen(text), title = when?.rest.trim() || text, due_at = when?.due.toISOString() ?? null;
    line.value = '';
    background(save('notes', draft<NoteDoc>('notes', { kind: 'todo', title, due_at, ...(currentFolder ? { folder: currentFolder } : {}) }))
      .then(() => { if (due_at) toast(t('notes.tarihi_ayarla', { p0: fmtDate(due_at) })); }));
  });
  // Private notes and each shared space's notes are kept apart: one tab each.
  const tabs = field<HTMLElement>(host, '.scope-tabs');
  const SCOPE_KEY = 'remi.notes.scope';
  let chosen: string = localStorage.getItem(SCOPE_KEY) ?? 'personal';
  let scope = 'personal';
  const drawTabs = () => {
    const spaces = openSpaces().filter((sp) => sp.modules.notes);
    // The chosen space may not be loaded yet: personal until it is.
    scope = chosen === 'all' || spaces.some((sp) => sp.id === chosen) ? chosen : 'personal';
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
    chosen = b.dataset.scope!;
    if (primary) localStorage.setItem(SCOPE_KEY, chosen);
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
  folderBar.addEventListener('click', async (e) => {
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
      const name = (await askText(t('folders.yeni_ad'), f))?.trim();
      if (!name || name === f) return;
      inside.forEach((n) => background(save('notes', { ...n, folder: name })));
      currentFolder = name;
    } else if (act === 'empty') {
      if (!(await ask(t('folders.klasoru_kaldir_onay', { p0: folderName(f), p1: inside.length }), { danger: true }))) return;
      inside.forEach((n) => background(save('notes', { ...n, folder: '' })));
      currentFolder = null;
    }
  });

  const inScope = (n: NoteDoc) => scope === 'all' || !openSpaces().some((sp) => sp.modules.notes) || (n._space ?? null) === (scope === 'personal' ? null : scope);

  const searchBody = host.querySelector<HTMLButtonElement>('[data-search-body]')!;
  let generation = 0;
  let searched = '';
  const matches = new Set<NoteDoc>();
  const render = () => {
    const turn = ++generation;
    const q = getQuery().trim().toLocaleLowerCase(locale());
    const visible = notes.filter((n) => inScope(n) && matchesFilter(n));
    if (searched !== q) {
      searched = q;
      matches.clear();
    }
    drawFolders(visible, !!q);
    const items = visible
      .filter((n) => {
        if (!q) return folderOf(n) === currentFolder;
        return matches.has(n) || [n.title, plainText(n.content || String(n._firstLine ?? '')), n.tags.join(' '), String(n.transcript ?? '')]
          .join('\n')
          .toLocaleLowerCase(locale())
          .includes(q);
      })
      .sort((a, b) => Number(b.is_pinned) - Number(a.is_pinned) || byPosition(a, b) || a.id.localeCompare(b.id));
    field(host, '[data-note-count]').textContent = t('notes.kayit', { p0: q || currentFolder ? items.length : visible.length });
    shown = items;
    searchBody.hidden = !q || !visible.some((n) => n._lazy);
    searchBody.disabled = false;
    searchBody.textContent = t('notes.search_body');
    searchBody.onclick = async () => {
      searchBody.disabled = true;
      const found = new Set(items);
      const pending = visible.filter((n) => n._lazy && !found.has(n));
      let failed = false;
      for (let i = 0; i < pending.length; i += 4) {
        searchBody.textContent = t('document-text.metin_okunuyor', { p0: Math.round(i * 100 / pending.length) });
        await Promise.all(pending.slice(i, i + 4).map(async (header) => {
          try {
            const full = await loadNote(header);
            if (generation === turn && [plainText(full.content), String(full.transcript ?? '')]
              .some((s) => s.toLocaleLowerCase(locale()).includes(q))) matches.add(header);
          } catch { failed = true; }
        }));
        if (generation !== turn) return;
      }
      render();
      searchBody.hidden = !failed;
      if (failed) toast(t('notes.not_duzenleyicisi_acilamadi_sayfayi_yenileyip_tekrar'));
    };
    const hasFolders = !q && !currentFolder && visible.length > items.length;
    const empty = q ? t(tasks ? 'palette.sonuc_yok' : 'notes.eslesen_not_yok')
      : currentFolder ? t('folders.klasor_bos')
      : tasks ? t('home.liste_bos')
      : t('notes.henuz_not_yok_ekle_ile_ekleyin');
    list.hidden = !items.length && hasFolders;
    renderNoteGrid(list, items, empty, q ? icons.search : currentFolder ? icons.folderOpen : tasks ? icons.todo : icons.note);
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
  bar.addEventListener('click', async (e) => {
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
      if (!(await ask(t('bulk.silinsin_mi', { p0: list_.length }), { danger: true }))) return;
      const originals: NoteDoc[] = [];
      try {
        for (const n of list_) originals.push(await loadNote(n));
      } catch { return toast(t('expenses.silinemedi')); }
      originals.forEach((n) => background(remove('notes', n.id, n), t('expenses.silinemedi')));
      endSelect();
      haptic();
      toast(t('bulk.silindi', { p0: list_.length }), {
        label: t('bulk.geri_al'),
        run: () => originals.forEach((n) => background(save('notes', { ...n }))),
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
  const redraw = () => { drawTabs(); render(); };
  const stopNotes = watch<NoteDoc>('notes', (docs) => {
    // Special days and calendar events are on the calendar.
    notes = docs.filter((n) => n.kind === kind && !isSpecial(n));
    if (editorsOpen) return void drawLater.add(redraw);
    redraw();
  });
  // Counted on the cards.
  let counted = '';
  const stopComments = watch('comments', (docs) => {
    const now = docs.map((c) => c.record_id).sort().join();
    if (now === counted) return;
    counted = now;
    if (editorsOpen) drawLater.add(redraw);
    else redraw();
  });
  const stopSpaces = onSpaces(() => { drawTabs(); render(); });
  drawTabs();
  return {
    searchPlaceholder: t(tasks ? 'tasks.search' : 'home.notlarda_ara'),
    refresh: render,
    stop: () => {
      generation++;
      previews.get(list)?.disconnect();
      trimAttachmentCache();
      stopNotes();
      stopComments();
      drawLater.delete(redraw);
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

/** Lists wait with drawing while a note is being written: every save would draw them again behind it. */
let editorsOpen = 0;
const drawLater = new Set<() => void>();

const SAVE_AFTER = 800;
/** Somebody who never pauses is saved this often. */
const SAVE_AT_LEAST = 3000;
/** A sealed record may be 1.4 MB, a third of which is encoding. */
const MAX_NOTE_BYTES = 1_000_000;
/** What the editor changes; the rest of a note stays as it is. */
const EDITED = ['title', 'content', 'kind', 'is_pinned', 'is_done', 'due_at', 'repeat', 'remind', 'tags', 'color', 'folder', '_space'] as const;
const differs = (a: unknown, b: unknown) => JSON.stringify(a ?? null) !== JSON.stringify(b ?? null);

/**
 * The note editor. It saves by itself while you write; what others (or your other devices) change in the
 * same note meanwhile appears in it, merged with what you are writing.
 */
export async function openNoteEditor(existing: NoteDoc | null, kind: 'note' | 'todo' = 'note', preset: Partial<NoteDoc> | null = null) {
  const uid = currentUid();
  if (!uid) return;
  const module = await import('./editor').catch((e) => {
    console.error(e);
    return null;
  });
  if (!module) {
    toast(t("notes.not_duzenleyicisi_acilamadi_sayfayi_yenileyip_tekrar"));
    return;
  }
  if (!uid || currentUid() !== uid) return;
  // The card may be older than what has arrived since.
  if (existing) existing = snapshot<NoteDoc>('notes').find((n) => n.id === existing!.id) ?? existing;
  const initialHeader = existing;
  if (existing?._lazy) {
    try { existing = await loadNote(existing); }
    catch { return toast(t("notes.not_duzenleyicisi_acilamadi_sayfayi_yenileyip_tekrar")); }
    if (currentUid() !== uid) return;
  }
  const fresh = existing ? null : preset;
  /** The record as this device has it; what is typed is compared with, and saved on top of, this. */
  let base: NoteDoc = existing ?? draft<NoteDoc>('notes');
  let created = !!existing;
  let gone = false;
  let currentKind = existing?.kind ?? preset?.kind ?? kind;
  const currentFolder = activeFolder?.kind === currentKind ? activeFolder.name : null;
  let pinned = existing?.is_pinned ?? false;
  const dlg = dialog(
    `<form class="editor" method="dialog">
      <div class="head">
        <div class="seg"><button type="button" data-kind="note">${t("notes.not")}</button><button type="button" data-kind="todo">${t("notes.gorev")}</button></div>
        <span style="flex:1"></span>
        ${existing || preset ? '' : `<button type="button" class="btn small" id="templateBtn" title="${esc(t('templates.sablondan_not'))}">${icons.layout}<span class="hide-narrow">${t('templates.sablondan')}</span></button>`}
        <button type="button" class="icon-btn comments-btn" id="commentsBtn" title="${esc(t('comments.yorumlar'))}" aria-label="${esc(t('comments.yorumlar'))}">${icons.comment}<span class="n"></span></button>
        <button type="button" class="icon-btn" id="historyBtn" title="${esc(t('notes.duzenleme_gecmisi'))}" aria-label="${esc(t('notes.duzenleme_gecmisi'))}">${icons.history}</button>
        <button type="button" class="icon-btn pin-toggle" id="pinBtn" title="${esc(t("notes.sabitle"))}" aria-label="${esc(t("notes.sabitle"))}">${icons.pin}</button>
        <button type="button" class="icon-btn" id="closeBtn" title="${esc(t("notes.kapat_esc"))}" aria-label="${esc(t("notes.kapat_esc"))}">✕</button>
      </div>
      <div class="content">
        <input class="title-input" id="title" aria-label="${esc(t("editor.baslik"))}" placeholder="${esc(t("editor.baslik"))}" value="${esc(existing?.title ?? fresh?.title ?? '')}">
        <button type="button" class="chip when-chip hidden" id="when"></button>
        <div class="note-tools"><button type="button" class="btn small" id="dictation">${icons.mic}<span>${t("create.konusarak_yaz")}</span></button>
          ${existing || preset ? '' : `<button type="button" class="btn small" id="aiBtn">${icons.ai}<span>${t('create.yapay_zekayla_ekle')}</span></button>`}</div>
        <div id="body"></div>
        ${existing?.has_audio ? `<div class="hint">${t("notes.bu_notun_sesli_notu_yalnizca_telefonda")}</div>` : ''}
        ${existing?.transcript ? `<div class="hint"><b>${t("notes.dokum")}</b> ${esc(existing.transcript)}</div>` : ''}
        <div class="opts">
          <label class="todo-only">${t("notes.hatirlatma")} <input type="datetime-local" id="due" value="${toLocalInput(existing?.due_at ?? fresh?.due_at)}"></label>
          <label class="todo-only">${t('tasks.hatirlatici')} <select id="remind">${selectOptions(REMINDS, asRemind(existing?.remind), remindLabel, (v) => (v === null ? '' : String(v)))}</select></label>
          <label class="todo-only">${t('tasks.tekrar')} <select id="repeat">${selectOptions(REPEATS, asRepeat(existing?.repeat), repeatLabel)}</select></label>
          <label class="todo-only"><input type="checkbox" id="done" ${existing?.is_done ? 'checked' : ''}> ${t("notes.tamamlandi")}</label>
          <label>${t('folders.klasor')} <input type="text" id="folder" list="folderNames" maxlength="60" placeholder="${esc(t('folders.klasorsuz'))}" value="${esc(existing ? shownFolder(existing) : typeof fresh?.folder === 'string' && fresh.folder ? folderName(fresh.folder) : currentFolder ? folderName(currentFolder) : '')}">
            <datalist id="folderNames">${foldersIn(snapshot<NoteDoc>('notes')).map((f) => `<option value="${esc(folderName(f))}">`).join('')}</datalist></label>
          <label>${t("notes.etiketler")} <input type="text" id="tags" placeholder="${esc(t("notes.is_ev"))}" value="${esc((existing?.tags ?? fresh?.tags)?.join(', ') ?? '')}"></label>
          ${spaceField('notes', base)}
          <div class="opts-wide"><span class="opts-label">${t('colors.renk')}</span>${swatches(existing?.color)}</div>
        </div>
        <section id="comments"></section>
      </div>
      <div class="foot">
        <button type="button" class="btn danger" id="del">${t("notes.sil")}</button>
        <span class="save-state" role="status"></span>
        <span class="spacer"></span>
        <button type="submit" class="btn primary">${t("create.kapat")}</button>
      </div>
    </form>`,
    'wide',
  );
  const $ = <T extends HTMLElement>(s: string) => field<T>(dlg, s);
  const form = $<HTMLFormElement>('form');
  const input = (id: string) => $<HTMLInputElement>(`#${id}`);
  dlg.setAttribute('aria-label', existing ? t("expenses.kaydi_duzenle") : t("notes.not_veya_gorev_ekle"));
  // The editor takes the chosen colour as you pick it.
  const tint = () => {
    dlg.classList.forEach((c) => c.startsWith('note-c-') && dlg.classList.remove(c));
    const c = colorClass(readSwatch(dlg));
    if (c) dlg.classList.add(c);
  };
  tint();
  dlg.addEventListener('change', (e) => (e.target as HTMLInputElement).name === 'color' && tint());
  const chosenSpace = () => readSpaceField(form, base);
  const rich = module.createEditor($('#body'), existing?.content ?? fresh?.content ?? '', { onChange: () => touched(), space: chosenSpace });
  /** Text saved elsewhere can read a little differently once this editor writes it: untouched, it stays as it was. */
  let untouched = { markdown: rich.markdown(), content: existing?.content ?? fresh?.content ?? '' };

  /** The note as the form shows it. */
  const current = (): NoteDoc => {
    const markdown = rich.markdown();
    const content = markdown === untouched.markdown ? untouched.content : markdown;
    const todo = currentKind === 'todo';
    const due = todo ? input('due').value : '';
    const remind = $<HTMLSelectElement>('#remind').value;
    return {
      ...base,
      title: input('title').value.trim(),
      content,
      kind: currentKind,
      is_pinned: pinned,
      is_done: todo && input('done').checked,
      due_at: !due ? null : due === toLocalInput(base.due_at) ? base.due_at : new Date(due).toISOString(),
      repeat: todo ? asRepeat($<HTMLSelectElement>('#repeat').value) : 'none',
      remind: remind === '' ? null : Number(remind),
      tags: input('tags').value.split(',').map((tag) => tag.trim().replace(/^#/, '')).filter(Boolean),
      attachments: attachmentIds(content),
      color: readSwatch(dlg),
      ...folderField(created ? base : null, input('folder').value),
      _space: chosenSpace(),
    };
  };
  /** The form as it was when it last matched `base`: what differs from this was changed here. */
  let settled = current();
  const edited = (now: NoteDoc) => EDITED.filter((k) => differs(now[k], settled[k]));

  const state = $<HTMLElement>('.save-state');
  const say = (text: string, problem = false) => {
    state.textContent = text;
    state.classList.toggle('problem', problem);
  };

  // Saving
  let timer = 0;
  let unsavedSince = 0;
  let typed = 0;
  let saves = 0;
  let discarded = false;
  function touched() {
    typed = Date.now();
    unsavedSince ||= typed;
    clearTimeout(timer);
    timer = window.setTimeout(saveNow, Math.max(0, Math.min(SAVE_AFTER, unsavedSince + SAVE_AT_LEAST - typed)));
  }
  /** Saves what changed here; false when it cannot be. */
  function saveNow(last = false): boolean {
    clearTimeout(timer);
    if (discarded || currentUid() !== uid) return true;
    // What has arrived goes in first: saving without it would undo it.
    if (!takeIn(last)) {
      timer = window.setTimeout(saveNow, 300);
      return true;
    }
    unsavedSince = 0;
    const now = current();
    if (created ? !edited(now).length : !now.title && !now.content) return true;
    const finishing = now.is_done && !settled.is_done;
    const doc: NoteDoc = { ...now, ...todoTiming(finishing, now.due_at, asRepeat(now.repeat), now.is_done, created ? base : null) };
    if (new TextEncoder().encode(JSON.stringify(doc)).length > MAX_NOTE_BYTES) {
      say(t('notes.not_cok_uzun'), true);
      return false;
    }
    // Its space was left or stopped sharing notes: another place has to be chosen.
    if (typeof doc._space === 'string' && !spacesFor('notes').some((s) => s.id === doc._space)) {
      say(t('files.kaydedilemedi'), true);
      return false;
    }
    const before = { base, settled, untouched, created };
    untouched = { markdown: rich.markdown(), content: doc.content };
    base = doc;
    created = true;
    gone = false;
    // A repeating to-do ticked here has moved on to its next time.
    if (doc.is_done !== now.is_done) input('done').checked = doc.is_done;
    if (doc.due_at !== now.due_at) input('due').value = toLocalInput(doc.due_at);
    settled = current();
    paint();
    const turn = ++saves;
    say(t('files.kaydediliyor'));
    // The new copy comes back through watch() before save() returns.
    save<NoteDoc>('notes', doc).then(
      () => turn === saves && say(t(navigator.onLine ? 'files.kaydedildi' : 'files.cevrimdisi_kaydedildi')),
      (e) => {
        console.error(e);
        if (turn !== saves) return;
        ({ base, settled, untouched, created } = before);
        if (dlg.open) say(t('files.kaydedilemedi'), true);
        else toast(t('files.kaydedilemedi'));
      },
    );
    return true;
  }

  // What others change meanwhile
  let arrived: NoteDoc | null = null;
  let retry = 0;
  /** Brings what has arrived into the form; false while that would disturb a word being composed (phone keyboards). */
  function takeIn(force = false): boolean {
    clearTimeout(retry);
    if (!arrived) return true;
    if (!force && rich.editor.view.composing && Date.now() - typed < 2000) {
      retry = window.setTimeout(takeIn, 300);
      return false;
    }
    const theirs = arrived;
    arrived = null;
    const mine = current();
    const here = edited(mine);
    const merged = mergeNote(settled, mine, theirs);
    if (merged.content !== mine.content) rich.patch(mine.content, merged.content);
    if (merged.title !== mine.title) input('title').value = merged.title;
    currentKind = merged.kind;
    pinned = merged.is_pinned;
    if (merged.is_done !== mine.is_done) input('done').checked = merged.is_done;
    if (merged.due_at !== mine.due_at) input('due').value = toLocalInput(merged.due_at);
    if (differs(merged.repeat, mine.repeat)) $<HTMLSelectElement>('#repeat').value = asRepeat(merged.repeat);
    if (differs(merged.remind, mine.remind)) $<HTMLSelectElement>('#remind').value = String(asRemind(merged.remind) ?? '');
    if (differs(merged.tags, mine.tags)) input('tags').value = merged.tags.join(', ');
    if (differs(merged.folder, mine.folder)) input('folder').value = shownFolder(merged);
    if (differs(merged.color, mine.color)) {
      dlg.querySelectorAll<HTMLInputElement>('input[name=color]').forEach((o) => (o.checked = o.value === asColor(merged.color)));
      tint();
    }
    const place = form.querySelector<HTMLSelectElement>('select[name=_space]');
    if (place && !here.includes('_space')) place.value = typeof theirs._space === 'string' ? theirs._space : '';
    if (theirs.title !== base.title || theirs.content !== base.content) say(t('notes.baskasinin_degisikligi_eklendi'));
    base = theirs;
    untouched = { markdown: rich.markdown(), content: merged.content };
    settled = current();
    for (const k of here) (settled as Record<string, unknown>)[k] = theirs[k];
    paint();
    if (here.length) touched();
    return true;
  }
  // Before the watch: what it brings in is painted, the comments included.
  const comments = mountComments($('#comments'), {
    on: 'notes', id: base.id, button: $<HTMLButtonElement>('#commentsBtn'),
    space: () => (created ? (typeof base._space === 'string' ? base._space : null) : undefined),
  });
  let revision = 0;
  let lastHeader = initialHeader ?? undefined;
  const stopWatch = watch<NoteDoc>('notes', async (docs) => {
    let record = docs.find((n) => n.id === base.id);
    if (record && record === lastHeader) return;
    lastHeader = record;
    const turn = ++revision;
    if (record?._lazy) {
      try { record = await loadNote(record); }
      catch { if (!discarded && revision === turn) say(t('files.kaydedilemedi'), true); return; }
      if (discarded || revision !== turn) return;
    }
    if (!record) {
      if (created && !discarded && !gone) {
        gone = true;
        say(t('notes.baska_yerde_silindi'), true);
      }
      return;
    }
    gone = false;
    if (!arrived && sameNote(record, base) && !differs(record._space, base._space)) base = record;
    else {
      arrived = record;
      takeIn();
    }
  });
  const stopLive = liveUpdates();
  const compositionEnd = () => takeIn();
  $('#body').addEventListener('compositionend', () => setTimeout(compositionEnd));
  const onHide = () => document.visibilityState === 'hidden' && saveNow();
  document.addEventListener('visibilitychange', onHide);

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

  // Starts from what is written so far. The note itself stays, unless there is nothing in it.
  dlg.querySelector('#aiBtn')?.addEventListener('click', () => {
    const text = [input('title').value.trim(), rich.editor.getText({ blockSeparator: '\n' }).trim()].filter(Boolean).join('\n');
    void import('./create').then((m) => m.capture(text, () => {
      const now = current();
      if (dlg.open && !now.title && !now.content) close();
    }));
  });

  /** A day and time read out of the title of a to-do that has none yet. */
  const readWhen = () => (currentKind === 'todo' && !input('due').value ? parseWhen(input('title').value) : null);
  const suggestWhen = () => {
    const found = readWhen(), chip = $('#when');
    chip.classList.toggle('hidden', !found);
    if (found) chip.textContent = `⏰ ${t('notes.tarihi_ayarla', { p0: fmtDate(found.due.toISOString()) })}`;
  };
  $('#when').addEventListener('click', () => {
    const found = readWhen();
    if (!found) return;
    input('due').value = toLocalInput(found.due.toISOString());
    // A title that is nothing but a time keeps it.
    if (found.rest) input('title').value = found.rest;
    suggestWhen();
    touched();
    input('title').focus();
  });

  function paint() {
    suggestWhen();
    dlg.querySelectorAll<HTMLButtonElement>('[data-kind]').forEach((b) => {
      const selected = b.dataset.kind === currentKind;
      b.classList.toggle('on', selected);
      b.setAttribute('aria-pressed', String(selected));
    });
    dlg.querySelectorAll<HTMLElement>('.todo-only').forEach((el) => el.classList.toggle('hidden', currentKind !== 'todo'));
    $('#pinBtn').classList.toggle('on', pinned);
    $('#pinBtn').setAttribute('aria-pressed', String(pinned));
    // Nothing to delete or look back on before the first save.
    $('#del').classList.toggle('hidden', !created);
    $('#historyBtn').classList.toggle('hidden', !created);
    comments.refresh();
  }
  dlg.querySelectorAll<HTMLButtonElement>('[data-kind]').forEach((b) =>
    b.addEventListener('click', () => {
      currentKind = b.dataset.kind as 'note' | 'todo';
      paint();
      touched();
    }),
  );
  $('#pinBtn').addEventListener('click', () => {
    pinned = !pinned;
    paint();
    touched();
  });
  for (const type of ['input', 'change']) {
    form.addEventListener(type, (e) => {
      if ((e.target as Element).matches('#title, #due')) suggestWhen();
      if (!(e.target as Element).closest('#body, #comments')) touched();
    });
  }
  $('#historyBtn').addEventListener('click', () => {
    saveNow();
    openNoteHistory(base.id, typeof base._space === 'string' ? base._space : null, (version) => {
      if (!dlg.open) return;
      input('title').value = version.title;
      rich.editor.commands.setContent(version.content, { contentType: 'markdown' });
      touched();
      saveNow();
    });
  });

  // Closing keeps everything. What cannot be kept (a recording, an upload, a note too long) is said once first.
  let warned = false;
  const close = () => {
    const busy = rich.isBusy();
    if (busy) $<HTMLElement>('.rich-status').textContent = t("notes.once_ses_kaydini_bitirin_veya_ekin");
    if ((busy || !saveNow(true)) && !warned) {
      warned = true;
      return;
    }
    dlg.close();
  };
  $('#closeBtn').addEventListener('click', close);
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    close();
  });
  dlg.addEventListener('cancel', (e) => {
    e.preventDefault();
    close();
  });
  dlg.querySelector('#templateBtn')?.addEventListener('click', () => {
    close();
    if (!dlg.open) void import('./templates').then((m) => m.openTemplatePicker());
  });
  $('#del').addEventListener('click', async () => {
    if (!(await ask(t("notes.bu_not_silinsin_mi"), { danger: true }))) return;
    const now = current();
    discarded = true;
    background(remove('notes', base.id, now), t("expenses.silinemedi"));
    dlg.close();
  });
  editorsOpen++;
  dlg.addEventListener('close', () => {
    saveNow(true);
    // Started here and emptied again: there is no note.
    if (!discarded && !existing && created && !base.title && !base.content && currentUid() === uid) background(removeForever('notes', base.id, base));
    discarded = true;
    clearTimeout(timer);
    clearTimeout(retry);
    stopWatch();
    stopLive();
    comments.stop();
    document.removeEventListener('visibilitychange', onHide);
    rich.destroy();
    editorsOpen--;
    if (editorsOpen) return;
    const waiting = [...drawLater];
    drawLater.clear();
    waiting.forEach((draw) => draw());
  });
  paint();
  // Text handed over by a template or a tool is kept without having to type first.
  if (fresh?.title || fresh?.content) touched();
  if (existing || fresh?.content) rich.editor.commands.focus('end');
  else input('title').focus();
}

/** A note's folder as the form shows it. */
function shownFolder(n: NoteDoc) {
  const f = folderOf(n);
  return f ? folderName(f) : '';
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

/** What changes when a repeating to-do moves on, or null when it does not repeat. */
function nextTime(due: string, repeat: ReturnType<typeof asRepeat>, note: NoteDoc | null): Partial<NoteDoc> | null {
  // A birthday goes by its own day and says the new age.
  const occasion = repeat === 'yearly' && note?.due_at === due ? nextOccasion(note) : null;
  if (occasion) return occasion;
  const next = nextOccurrence(due, repeat, new Date(), note?.repeat_day);
  if (!next) return null;
  return repeat === 'monthly' || repeat === 'yearly' ? { due_at: next, repeat_day: repeatDay(due, note?.repeat_day) } : { due_at: next };
}

/** Done and due for a saved to-do: finishing a repeating one moves it to its next time instead. */
function todoTiming(finishing: boolean, due: string | null, repeat: ReturnType<typeof asRepeat>, done: boolean, note: NoteDoc | null): Partial<NoteDoc> {
  const moved = finishing && due ? nextTime(due, repeat, note) : null;
  if (moved) {
    toast(t('tasks.sonraki_tekrar', { p0: fmtDate(moved.due_at!) }));
    return { is_done: false, ...moved };
  }
  return { is_done: done, due_at: due };
}

/** Marks a to-do done (or open again); a repeating one moves on to its next time. */
export function completeTodo(n: NoteDoc, done: boolean) {
  if (done) haptic();
  const moved = done && n.due_at ? nextTime(n.due_at, asRepeat(n.repeat), n) : null;
  if (moved) {
    toast(t('tasks.sonraki_tekrar', { p0: fmtDate(moved.due_at!) }));
    return void background(save('notes', { ...n, is_done: false, ...moved }));
  }
  void background(save('notes', { ...n, is_done: done }));
}
