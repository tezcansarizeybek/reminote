// Files screen: a notepad and code editor on every platform. Cloud files ("docs" records, private or in a
// shared space) are always there; the desktop app adds folders of this computer next to them. Tabs,
// a second editor beside the first (Ctrl+\), quick open (Ctrl+P), Markdown and CSV previews.
// Cloud files save themselves; local files save with Ctrl+S. Unsaved text survives closing the app.
import './files.css';
import { liveUpdates } from './api';
import { fileBlob, uploadAttachment } from './attachments';
import { myUid } from './spaces';
import { canEdit, commentsLabel, fileComments, fileSpace, shareLabel, shareSelection } from './spaces-files';
import type { CodeEditor, Counts } from './code-editor';
import { desktop, type FileEntry } from './desktop';
import {
  badName, baseName, buildTree, folderPaths, isFolderMarker, isWithin, joinPath, namesIn, normalizePath, parentOf, rebase, uniqueName,
  type FolderNode,
} from './doc-paths';
import { t } from './i18n';
import { icons } from './icons';
import { lockFile } from './file-lock';
import { hasExtension, isCsvName, isMarkdownName, parseCsv } from './languages';
import { markdownHtml } from './preview';
import { mergeText } from './note-merge';
import { openMenu, type MenuAction } from './record-menu';
import { routes } from './routes';
import { currentUid, draft, recordVersions, refreshNow, remove, save as saveRecord, snapshot, spaceName, spacesFor, watch, type Doc as Rec } from './sync';
import { ask, dialog, esc, fmtDate, formDialog, toast, val } from './ui';

type CM = typeof import('./code-editor');
/** A cloud file. `path` is "folder/sub/name.ext"; a path ending in "/" only keeps an empty folder. */
type DocRec = Rec & { path: string; content?: string; attachment?: string; format?: string; language?: string | null };
type SaveState = 'saved' | 'saving' | 'offline' | 'error' | 'big';
type Doc = {
  key: string; // the local path, "cloud:<id>" or "untitled:n"
  kind: 'local' | 'cloud' | 'untitled';
  path: string | null; // local: full path; cloud: path inside its root
  id?: string;
  space?: string | null;
  name: string;
  saved: string; // the text on disk / in the cloud
  text: string; // what the editor holds
  state: unknown | null; // CodeMirror state while open
  mtime: number;
  bom: boolean;
  encoding?: string; // as read from the disk, and written back the same; UTF-8 when missing
  eol: '\n' | '\r\n';
  preview: boolean;
  language?: string | null; // chosen by the user; otherwise from the name or the text
  problem?: string; // binary / too big
  loading?: boolean; // a restored cloud tab waiting for the records
  conflict?: { text: string } | 'deleted';
  status?: SaveState;
  sent?: string[]; // texts this device wrote lately, so their echoes are not taken for remote edits
};
type Group = { tabs: string[]; active: string | null };
/** A cloud node in the tree: a file, a folder, or a root ("" path). */
type Loc = { scope: string | null; path: string; dir: boolean; id?: string };

const SESSION_KEY = 'remi.files.session';
/** One sealed record must stay under the server's limit; text grows a little when sealed. */
const CLOUD_LIMIT = 900_000;
/** Text of a restored cloud tab that had nothing unsaved: it comes from the records. */
const NOT_LOADED = '\u0000';
const docs = new Map<string, Doc>();
let groups: Group[] = [{ tabs: [], active: null }];
let focused = 0;
let roots: { name: string; path: string }[] = [];
const expanded = new Set<string>(JSON.parse(localStorage.getItem('remi.files.expanded') ?? '[]'));
const children = new Map<string, FileEntry[]>();
let untitled = 0;
let restored = false;
let cloud: DocRec[] | null = null; // the records while the screen watches them

const base = (p: string) => p.split(/[\\/]/).pop() || p;
const dirOf = (p: string) => p.replace(/[\\/][^\\/]*$/, '');
const dirty = (d: Doc) => d.text !== d.saved || (d.kind === 'untitled' && d.text !== '');
const hasPreview = (name: string) => isMarkdownName(name) || isCsvName(name);
const bytes = (s: string) => new TextEncoder().encode(s).length;
const cloudKey = (id: string) => `cloud:${id}`;
const treeKey = (scope: string | null, path: string) => `c:${scope ?? ''}:${path}`;
const rootName = (scope: string | null | undefined) => (scope ? spaceName(scope) || t('files.bulut') : t('files.bulut'));
const coarse = () => matchMedia('(pointer: coarse)').matches;
const narrow = () => matchMedia('(max-width: 760px)').matches;

function cloudRecords(): DocRec[] {
  const list = cloud ?? snapshot<DocRec>('docs');
  return list.filter((r) => typeof r.path === 'string');
}
const inScope = (scope: string | null) => cloudRecords().filter((r) => ((r._space as string | null) ?? null) === scope);
const recordById = (id: string) => cloudRecords().find((r) => r.id === id);
/** Shared spaces that hold files, plus the private cloud. */
function cloudRoots(): (string | null)[] {
  const shared = new Set(spacesFor('docs').map((s) => s.id));
  cloudRecords().forEach((r) => { if (r._space) shared.add(r._space as string); });
  return [null, ...shared];
}

// Keeping the session (open tabs, unsaved text)
let saveTimer = 0;
function keepSession() {
  clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    const open = [...docs.values()].map((d) => {
      // Only what is not saved yet; the rest is read again.
      const unsaved = dirty(d) && d.text !== NOT_LOADED;
      return {
        key: d.key, kind: d.kind, path: d.path, id: d.id, space: d.space, name: d.name, preview: d.preview, language: d.language,
        text: unsaved ? d.text : undefined, saved: unsaved && d.kind !== 'untitled' ? d.saved : undefined, mtime: d.mtime,
        bom: d.bom, eol: d.eol, encoding: d.encoding,
      };
    });
    try {
      localStorage.setItem(SESSION_KEY, JSON.stringify({ groups, focused, open, untitled }));
    } catch {
      // Storage full: tabs come back without their unsaved text.
    }
  }, 400);
}

async function restoreSession() {
  if (restored) return;
  restored = true;
  let saved: { groups: Group[]; focused: number; untitled: number; open: (Partial<Doc> & { key: string })[] } | null = null;
  try { saved = JSON.parse(localStorage.getItem(SESSION_KEY) ?? 'null'); } catch {}
  if (!saved) return;
  untitled = saved.untitled ?? 0;
  for (const o of saved.open ?? []) {
    // Sessions from before cloud files had no kind.
    const kind = o.kind ?? (o.path ? 'local' : 'untitled');
    const doc: Doc = {
      key: o.key, kind, path: o.path ?? null, id: o.id, space: o.space ?? null, name: o.name ?? base(o.key), saved: o.saved ?? '', text: o.text ?? '',
      state: null, mtime: o.mtime ?? 0, bom: false, eol: kind === 'untitled' ? '\r\n' : '\n', preview: !!o.preview, language: o.language ?? null,
    };
    if (kind === 'local') {
      if (!desktop || !doc.path) continue;
      // A tab from before these opened in an editor of their own.
      if (desktop.files.bytes && editorFormat(doc.path)) continue;
      const disk = await desktop.files.read(doc.path).catch(() => null);
      if (!disk) {
        // Deleted, or its drive is away: unsaved text is kept, as is how the file was written.
        if (o.text === undefined) continue;
        doc.bom = !!o.bom;
        doc.eol = o.eol ?? '\n';
        doc.encoding = o.encoding;
        docs.set(doc.key, doc);
        continue;
      }
      if (disk.text === undefined) doc.problem = disk.binary ? t('files.ikili_dosya') : t('files.dosya_cok_buyuk');
      doc.bom = !!disk.bom;
      doc.encoding = disk.encoding;
      doc.eol = disk.eol ?? '\n';
      doc.mtime = disk.mtime ?? 0;
      if (o.text === undefined) { doc.saved = doc.text = disk.text ?? ''; }
      else doc.saved = disk.text ?? doc.saved;
    } else if (kind === 'cloud') {
      if (!doc.id) continue;
      // Filled in when the records arrive (see reconcile); `text` set here is unsaved work.
      doc.loading = true;
      if (o.text === undefined) doc.text = NOT_LOADED;
    }
    docs.set(doc.key, doc);
  }
  groups = (saved.groups ?? []).map((g) => ({ tabs: g.tabs.filter((k) => docs.has(k)), active: g.active && docs.has(g.active) ? g.active : null })).filter((g, i) => i === 0 || g.tabs.length);
  if (!groups.length) groups = [{ tabs: [], active: null }];
  groups.forEach((g) => { if (!g.active) g.active = g.tabs[0] ?? null; });
  focused = Math.min(saved.focused ?? 0, groups.length - 1);
}

// Opening, saving, closing
export async function openPath(path: string, group = focused) {
  const existing = docs.get(path);
  if (existing) return show(path, groupOf(path) ?? group);
  if (!desktop) return;
  const disk = await desktop.files.read(path).catch((e: Error) => { toast(e.message); return null; });
  if (!disk) return;
  if (desktop.files.bytes && editorFormat(path)) return openOnDisk(path, disk.mtime);
  const doc: Doc = {
    key: path, kind: 'local', path, name: base(path), saved: disk.text ?? '', text: disk.text ?? '', state: null,
    mtime: disk.mtime ?? 0, bom: !!disk.bom, encoding: disk.encoding, eol: disk.eol ?? '\n', preview: false,
    problem: disk.text === undefined ? (disk.binary ? t('files.ikili_dosya') : t('files.dosya_cok_buyuk')) : undefined,
  };
  docs.set(path, doc);
  show(path, group);
}

export function openCloud(id: string, group = focused) {
  const key = cloudKey(id);
  if (docs.has(key)) return show(key, groupOf(key) ?? group);
  const rec = recordById(id);
  if (!rec) return;
  if (rec.attachment) return void openBinary(rec);
  const content = rec.content ?? '';
  docs.set(key, {
    key, kind: 'cloud', path: normalizePath(rec.path), id, space: (rec._space as string | null) ?? null, name: baseName(rec.path),
    saved: content, text: content, state: null, mtime: 0, bom: false, eol: '\n', preview: false, language: rec.language ?? null, status: 'saved',
  });
  show(key, group);
}

function newUntitled(name?: string, text = '') {
  untitled++;
  const key = `untitled:${untitled}`;
  docs.set(key, { key, kind: 'untitled', path: null, name: name ?? t('files.adsiz', { p0: untitled }), saved: '', text: text.replace(/\r\n/g, '\n'), state: null, mtime: 0, bom: false, eol: '\r\n', preview: false });
  show(key, focused);
}

const groupOf = (key: string) => { const i = groups.findIndex((g) => g.tabs.includes(key)); return i < 0 ? null : i; };

function show(key: string, group: number) {
  if (!groups[group]) groups[group] = { tabs: [], active: null };
  const g = groups[group];
  if (!g.tabs.includes(key)) g.tabs.splice(g.active ? g.tabs.indexOf(g.active) + 1 : g.tabs.length, 0, key);
  g.active = key;
  focused = group;
  keepSession();
  render?.();
}

/** The tab now stands for another file (saved under a new name, or moved to the cloud). */
function rekey(doc: Doc, key: string) {
  docs.delete(doc.key);
  groups.forEach((g) => { g.tabs = g.tabs.map((k) => (k === doc.key ? key : k)); if (g.active === doc.key) g.active = key; });
  doc.key = key;
  docs.set(key, doc);
}

async function save(key: string | null, as = false) {
  const doc = key ? docs.get(key) : null;
  if (!doc || doc.problem || doc.loading) return;
  if (doc.kind === 'cloud') return cloudSave(doc);
  // Typing goes on while the dialog is open or the disk is slow: only this text is saved.
  const text = doc.text;
  try {
    if (doc.kind === 'untitled' && !desktop) return void saveToCloud(doc);
    if (!desktop) return;
    if (doc.kind === 'untitled' || as || !doc.path) {
      const target = await desktop.files.saveAs(doc.path ? base(doc.path) : `${doc.name}.txt`, doc.eol === '\r\n' ? text.replace(/\n/g, '\r\n') : text);
      if (!target) return;
      rekey(doc, target);
      Object.assign(doc, { kind: 'local', path: target, name: base(target), saved: text, bom: false, encoding: undefined });
      ownWrites.set(target, Date.now());
    } else {
      ownWrites.set(doc.path, Date.now());
      doc.mtime = await desktop.files.write(doc.path, text, { bom: doc.bom, eol: doc.eol, encoding: doc.encoding });
      doc.saved = text;
    }
    keepSession();
    render?.();
  } catch (e) {
    toast(`${t('files.kaydedilemedi')}: ${(e as Error).message}`);
  }
}

/** An untitled tab becomes a cloud file in the private cloud's top folder. */
async function saveToCloud(doc: Doc) {
  const name = await askName(t('files.dosya_adi'), `${doc.name}.txt`);
  if (!name) return;
  const text = doc.text;
  const id = await cloudCreate({ scope: null, path: '', dir: true }, name, false, text);
  if (!id) return;
  const rec = recordById(id);
  rekey(doc, cloudKey(id));
  Object.assign(doc, { kind: 'cloud', id, path: rec ? normalizePath(rec.path) : name, space: null, name: baseName(rec?.path ?? name), saved: text, status: 'saved' });
  keepSession();
  render?.();
}

async function close(key: string, group = groupOf(key) ?? focused, force = false) {
  const doc = docs.get(key);
  if (doc && !force) {
    if (doc.kind === 'cloud' && !doc.conflict && !doc.loading) { if (dirty(doc)) void cloudSave(doc); }
    else if (doc.kind === 'cloud' && doc.conflict === 'deleted') { /* Closing is how the user lets it go. */ }
    else if (dirty(doc) && !doc.loading && !(await ask(t('files.kaydedilmemis_degisiklikler_kaybolsun_mu', { p0: doc.name }), { danger: true }))) return;
  }
  const g = groups[group];
  const at = g.tabs.indexOf(key);
  if (at < 0) return;
  g.tabs.splice(at, 1);
  if (g.active === key) g.active = g.tabs[Math.min(at, g.tabs.length - 1)] ?? null;
  if (groupOf(key) === null) docs.delete(key);
  if (!g.tabs.length && groups.length > 1) { groups.splice(group, 1); focused = 0; }
  keepSession();
  render?.();
}

// Cloud files: saving and changes from elsewhere
const saveTimers = new Map<string, number>();
const SAVE_AFTER = 800;
/** Someone who never stops typing is still seen by the others this often. */
const SAVE_AT_LEAST = 2_500;
const unsavedSince = new Map<string, number>();

function scheduleCloudSave(doc: Doc) {
  clearTimeout(saveTimers.get(doc.key));
  if (doc.conflict || doc.loading) return;
  setStatus(doc, 'saving');
  const since = unsavedSince.get(doc.key) ?? Date.now();
  unsavedSince.set(doc.key, since);
  saveTimers.set(doc.key, window.setTimeout(() => void cloudSave(doc), Math.max(0, Math.min(SAVE_AFTER, since + SAVE_AT_LEAST - Date.now()))));
}

async function cloudSave(doc: Doc) {
  clearTimeout(saveTimers.get(doc.key));
  saveTimers.delete(doc.key);
  unsavedSince.delete(doc.key);
  if (doc.kind !== 'cloud' || !doc.id || doc.conflict || doc.loading) return;
  const text = doc.text;
  if (bytes(text) > CLOUD_LIMIT) return setStatus(doc, 'big');
  const rec = recordById(doc.id);
  if (rec && text === (rec.content ?? '') && (rec.language ?? null) === (doc.language ?? null)) {
    doc.saved = text;
    markTab?.(doc);
    return setStatus(doc, navigator.onLine ? 'saved' : 'offline');
  }
  // A file deleted elsewhere and kept by the user is written again under the same id.
  const target: DocRec = rec ?? { id: doc.id, created_at: '', updated_at: '', path: doc.path ?? doc.name, _space: doc.space ?? null };
  const before = doc.saved;
  // Set first: our own write comes back through watch() before save() resolves.
  doc.saved = text;
  doc.sent = [text, ...(doc.sent ?? [])].slice(0, 4);
  setStatus(doc, 'saving');
  try {
    await saveRecord('docs', { ...target, content: text, language: doc.language ?? null });
    setStatus(doc, navigator.onLine ? 'saved' : 'offline');
  } catch (e) {
    console.error(e);
    if (doc.saved === text) doc.saved = before;
    setStatus(doc, 'error');
  }
  markTab?.(doc);
  keepSession();
}

function flushCloudSaves() {
  for (const key of [...saveTimers.keys()]) { const d = docs.get(key); if (d) void cloudSave(d); }
}

/** Brings open cloud tabs in line with the records: renames, moves, newer text, deletions. */
function reconcile(list: DocRec[]) {
  let redraw = false;
  for (const doc of docs.values()) {
    if (doc.kind !== 'cloud' || !doc.id) continue;
    const rec = list.find((r) => r.id === doc.id);
    if (!rec) {
      if (doc.loading) {
        doc.loading = false;
        if (doc.text === NOT_LOADED) { for (const g of [...groups]) if (g.tabs.includes(doc.key)) close(doc.key, groups.indexOf(g), true); continue; }
        doc.conflict = 'deleted';
        redraw = true;
      } else if (!doc.conflict && !saveTimers.has(doc.key) && doc.status !== 'saving') {
        doc.conflict = 'deleted';
        redraw = true;
      }
      continue;
    }
    if (doc.conflict === 'deleted') { doc.conflict = undefined; redraw = true; }
    const path = normalizePath(rec.path);
    const space = (rec._space as string | null) ?? null;
    if (path !== doc.path || space !== (doc.space ?? null)) { doc.path = path; doc.space = space; doc.name = baseName(path); redraw = true; }
    if ((rec.language ?? null) !== (doc.language ?? null) && !saveTimers.has(doc.key)) { doc.language = rec.language ?? null; redraw = true; }
    const content = rec.content ?? '';
    if (doc.loading) {
      doc.loading = false;
      if (doc.text === NOT_LOADED) doc.text = content;
      else if (doc.saved !== content && doc.text !== content) doc.conflict = { text: content };
      doc.saved = content;
      if (dirty(doc) && !doc.conflict) scheduleCloudSave(doc);
      redraw = true;
      continue;
    }
    if (content === doc.saved || doc.sent?.includes(content)) continue;
    if (!dirty(doc) || doc.text === content) {
      doc.saved = content;
      if (doc.text !== content) {
        doc.text = content;
        if (!replaceInView?.(doc, true)) { doc.state = null; redraw = true; }
      }
      markTab?.(doc);
    } else if (!doc.conflict) {
      // Others write in the same file: their changes come in around what is being typed here.
      const merged = mergeText(doc.saved, doc.text, content);
      doc.saved = content;
      doc.text = merged;
      if (!replaceInView?.(doc, true)) { doc.state = null; redraw = true; }
      if (dirty(doc)) scheduleCloudSave(doc);
      markTab?.(doc);
    } else {
      clearTimeout(saveTimers.get(doc.key));
      saveTimers.delete(doc.key);
      doc.conflict = { text: content };
      redraw = true;
    }
  }
  if (redraw) { keepSession(); render?.(); }
}

function setStatus(doc: Doc, status: SaveState) {
  doc.status = status;
  paintStatus?.(doc);
}

// Cloud files: tree operations
/** Asks for a name; with `nested`, "a/b/c.txt" is allowed and makes the folders on the way. */
async function askName(title: string, value = '', nested = false): Promise<string | null> {
  return new Promise((resolve) => {
    let done = false;
    const dlg = formDialog({
      title,
      body: `<label class="field full"><input name="name" value="${esc(value)}" required autocomplete="off" autocapitalize="off" spellcheck="false" aria-label="${esc(title)}"></label>`,
      submitLabel: t('ai.kaydet'),
      onSubmit: (form) => {
        const name = nested ? val(form, 'name').split('/').map((p) => p.trim()).filter(Boolean).join('/') : val(form, 'name');
        const bad = nested ? (name ? name.split('/').map(badName).find(Boolean) ?? null : 'empty') : badName(name);
        if (bad) { toast(t('files.gecersiz_ad')); return false; }
        done = true;
        resolve(name);
      },
    });
    const input = dlg.querySelector<HTMLInputElement>('input')!;
    // Select the name without its extension, like file managers do.
    const dot = value.lastIndexOf('.');
    input.setSelectionRange(0, dot > 0 ? dot : value.length);
    dlg.addEventListener('close', () => { if (!done) resolve(null); });
  });
}

/** Writes a new file or folder marker inside `where` (a folder or root); returns the new id. */
async function cloudCreate(where: Loc, name: string, folder: boolean, content = '', binary?: Pick<DocRec, 'attachment' | 'format'>): Promise<string | null> {
  const dir = where.dir ? where.path : parentOf(where.path);
  const full = joinPath(dir, name);
  const taken = name.includes('/')
    ? inScope(where.scope).some((r) => normalizePath(r.path) === full)
    : namesIn(inScope(where.scope), dir).has(name);
  if (taken) { toast(t('files.ayni_ad_var')); return null; }
  if (!folder && bytes(content) > CLOUD_LIMIT) { toast(t('files.dosya_cok_buyuk_bulut', { p0: name })); return null; }
  const rec = draft<DocRec>('docs', { path: full + (folder ? '/' : ''), content, ...binary, _space: where.scope });
  try {
    await saveRecord('docs', rec);
  } catch (e) {
    console.error(e);
    toast(t('ui.kaydedilemedi_baglantinizi_kontrol_edin'));
    return null;
  }
  // Open every folder on the way to the new item.
  const parts = full.split('/').slice(0, -1);
  parts.forEach((_, i) => expanded.add(treeKey(where.scope, parts.slice(0, i + 1).join('/'))));
  expanded.delete(`!${treeKey(where.scope, '')}`);
  saveExpanded();
  return rec.id;
}

const affected = (from: Loc) => (from.dir ? inScope(from.scope).filter((r) => isWithin(normalizePath(r.path), from.path)) : inScope(from.scope).filter((r) => r.id === from.id));

/** Moves or renames a file or folder to `dest` (a full path) in `scope`. */
async function relocate(from: Loc, scope: string | null, dest: string) {
  const list = affected(from);
  // A reference alone would leave the destination without the bytes or their key.
  const copies = new Map<string, string>();
  if (from.scope !== scope) {
    for (const r of list) {
      if (!r.attachment || copies.has(r.attachment)) continue;
      const blob = await fileBlob(r.attachment, from.scope);
      copies.set(r.attachment, await uploadAttachment(blob, { name: baseName(r.path), space: scope, cache: false }));
    }
    for (const r of list) ensureCurrent(r);
  }
  await Promise.all(list.map((r) => saveRecord('docs', {
    ...r,
    attachment: r.attachment && (copies.get(r.attachment) ?? r.attachment),
    path: from.dir ? rebase(normalizePath(r.path), from.path, dest) : dest,
    _space: scope,
  })));
  if (from.dir && expanded.has(treeKey(from.scope, from.path))) { expanded.add(treeKey(scope, dest)); saveExpanded(); }
}

async function moveTo(from: Loc, scope: string | null, folder: string) {
  if (from.dir && scope === from.scope && isWithin(folder, from.path)) return toast(t('files.kendi_icine_tasinamaz'));
  if (scope === from.scope && parentOf(from.path) === folder) return;
  const name = uniqueName(baseName(from.path), namesIn(inScope(scope), folder));
  await relocate(from, scope, joinPath(folder, name)).catch(() => toast(t('ui.kaydedilemedi_baglantinizi_kontrol_edin')));
  if (folder) { expanded.add(treeKey(scope, folder)); saveExpanded(); }
}

async function renameCloud(from: Loc) {
  const old = baseName(from.path);
  const name = await askName(t('files.yeni_ad'), old);
  if (!name || name === old) return;
  const parent = parentOf(from.path);
  if (namesIn(inScope(from.scope), parent).has(name)) return toast(t('files.ayni_ad_var'));
  await relocate(from, from.scope, joinPath(parent, name)).catch(() => toast(t('ui.kaydedilemedi_baglantinizi_kontrol_edin')));
}

async function duplicateCloud(from: Loc) {
  const parent = parentOf(from.path);
  const name = uniqueName(baseName(from.path), namesIn(inScope(from.scope), parent));
  const dest = joinPath(parent, name);
  const list = affected(from);
  await Promise.all(list.map((r) => {
    const open = docs.get(cloudKey(r.id));
    return saveRecord('docs', draft<DocRec>('docs', {
      path: from.dir ? rebase(normalizePath(r.path), from.path, dest) : dest,
      content: open && !open.loading ? open.text : r.content ?? '',
      language: r.language ?? null,
      attachment: r.attachment, format: r.format,
      _space: from.scope,
    }));
  })).catch(() => toast(t('ui.kaydedilemedi_baglantinizi_kontrol_edin')));
}

async function deleteCloud(from: Loc) {
  const list = affected(from);
  const files = list.filter((r) => !isFolderMarker(normalizePath(r.path))).length;
  const question = from.dir ? t('files.klasor_silinsin_mi', { p0: baseName(from.path), p1: files }) : t('files.silinsin_mi', { p0: baseName(from.path) });
  if (!(await ask(question, { danger: true }))) return;
  for (const r of list) {
    const key = cloudKey(r.id);
    clearTimeout(saveTimers.get(key));
    saveTimers.delete(key);
    for (let gi = groups.length - 1; gi >= 0; gi--) if (groups[gi].tabs.includes(key)) close(key, gi, true);
  }
  await Promise.all(list.map((r) => remove('docs', r.id, r))).catch(() => toast(t('ui.kaydedilemedi_baglantinizi_kontrol_edin')));
}

/** "Move to…": every cloud folder of every root, as a list to tap. */
function moveDialog(from: Loc) {
  const options: { scope: string | null; folder: string }[] = [];
  for (const scope of cloudRoots()) {
    for (const folder of folderPaths(buildTree(inScope(scope)))) {
      if (from.dir && scope === from.scope && isWithin(folder, from.path)) continue;
      options.push({ scope, folder });
    }
  }
  const dlg = dialog(`<div class="dlg-body files-move"><h2>${esc(t('files.nereye_tasinsin'))}</h2>
    <p class="muted">${esc(baseName(from.path))}</p>
    <div class="files-move-list">${options.map((o, i) => `<button type="button" class="files-move-row ${o.scope === from.scope && o.folder === parentOf(from.path) ? 'here' : ''}" data-i="${i}" style="--d:${o.folder ? o.folder.split('/').length : 0}">
      ${o.folder ? icons.folder : o.scope ? icons.users : icons.cloud}<span>${esc(o.folder ? baseName(o.folder) : rootName(o.scope))}</span></button>`).join('')}</div></div>
    <div class="dlg-foot"><span class="spacer"></span><button type="button" class="btn" data-act="cancel">${esc(t('ai.vazgec'))}</button></div>`, 'files-move-dialog');
  dlg.querySelector('[data-act=cancel]')!.addEventListener('click', () => dlg.close());
  dlg.querySelector('.files-move-list')!.addEventListener('click', (ev) => {
    const b = (ev.target as HTMLElement).closest<HTMLElement>('[data-i]');
    if (!b) return;
    const o = options[Number(b.dataset.i)];
    dlg.close();
    void moveTo(from, o.scope, o.folder);
  });
}

const fileScope = (r: DocRec) => (r._space as string | null) ?? null;

function ensureCurrent(r: DocRec) {
  const current = recordById(r.id);
  const tab = docs.get(cloudKey(r.id));
  if (!current || current.updated_at !== r.updated_at || fileScope(current) !== fileScope(r)
      || current.attachment !== r.attachment || (tab && (dirty(tab) || tab.conflict))) {
    throw new Error(t('files.uzakta_degisti'));
  }
}

async function saveBinary(r: DocRec, blob: Blob) {
  await refreshNow();
  ensureCurrent(r);
  const attachment = await uploadAttachment(blob, { name: baseName(r.path), space: fileScope(r), cache: false });
  ensureCurrent(r);
  await saveRecord('docs', { ...r, attachment });
  toast(t('files.kaydedildi'));
}

/** The format of a file that opens in the PDF or Office editor instead of a tab. */
const editorFormat = (name: string) => /\.(pdf|docx|xlsx|pptx)$/i.exec(name)?.[1].toLowerCase();

async function editBinary(name: string, blob: Blob, format: string, save?: (file: Blob) => Promise<void>) {
  if (format === 'pdf') return (await import('./file-pdf')).editPdf(name, blob, save);
  const { editOffice } = await import('./file-office');
  return editOffice(name, blob, format, { save, onFile: (n, file) => void download(n, file) });
}

/** Files of this computer open in an editor, which saves back to the same place. */
const onDisk = new Set<string>();
async function openOnDisk(path: string, mtime?: number) {
  if (onDisk.has(path)) return;
  onDisk.add(path);
  const files = desktop!.files;
  const name = base(path);
  let dlg: HTMLDialogElement | undefined;
  try {
    const blob = new Blob([await files.bytes!(path)]);
    dlg = await editBinary(name, blob, editorFormat(path)!, async (file) => {
      let saved = await files.writeBytes!(path, file, mtime);
      if (saved === null && await ask(t('files.dosya_disarida_degisti', { p0: name }), { danger: true })) saved = await files.writeBytes!(path, file);
      if (saved === null) throw new Error(t('files.kaydedilemedi'));
      mtime = saved;
      toast(t('files.kaydedildi'));
    });
  } catch (e) { toast((e as Error).message); }
  finally {
    if (dlg?.open) dlg.addEventListener('close', () => onDisk.delete(path), { once: true });
    else onDisk.delete(path);
  }
}

/** Dragged in where the system does not say from which folder: saving asks for a place. */
async function openDropped(file: File) {
  try {
    await editBinary(file.name, file, editorFormat(file.name)!, async (edited) => {
      if (!await desktop!.files.saveBinary!(file.name, edited)) throw new Error(t('files.kaydedilemedi'));
      toast(t('files.kaydedildi'));
    });
  } catch (e) { toast((e as Error).message); }
}

async function openBinary(r: DocRec, downloadOnly = false) {
  const editable = !downloadOnly && !!r.format && ['pdf', 'docx', 'xlsx', 'pptx'].includes(r.format) && canEdit(fileSpace(fileScope(r)));
  const lock = editable ? await lockFile(fileScope(r), r.id) : null;
  let dlg: HTMLDialogElement | undefined;
  try {
    if (lock?.mine) {
      // Whoever had it open until now may have just saved.
      await refreshNow();
      r = recordById(r.id) ?? r;
    }
    const blob = await fileBlob(r.attachment!, fileScope(r));
    const name = baseName(r.path);
    const save = lock?.mine ? async (file: Blob) => {
      await saveBinary(r, file);
      // The full editor stays open and may save again.
      r = recordById(r.id) ?? r;
    } : undefined;
    if (downloadOnly || !r.format || !['pdf', 'docx', 'xlsx', 'pptx'].includes(r.format)) return await download(name, blob);
    dlg = await editBinary(name, blob, r.format, save);
  } catch (e) { toast((e as Error).message); }
  finally {
    const status = dlg?.querySelector('[role=status]');
    if (status && lock && !lock.mine) status.textContent = lock.by ? t('files.kilitli', { p0: lock.by }) : t('files.kilitli_diger_pencere');
    if (dlg?.open) dlg.addEventListener('close', () => lock?.release(), { once: true });
    else lock?.release();
  }
}

function replaceBinary(r: DocRec) {
  const input = document.createElement('input');
  input.type = 'file';
  input.accept = '.' + r.format;
  input.onchange = () => {
    const file = input.files?.[0];
    if (!file) return;
    if (!file.name.toLowerCase().endsWith(input.accept)) return toast(t('files.gecersiz_ad'));
    void saveBinary(r, file).catch((e) => toast(e.message));
  };
  input.click();
}

function fileHistory(r: DocRec) {
  const uid = currentUid();
  const dlg = dialog(`<div class="note-history"><div class="dlg-body">
    <h2>${icons.history} ${esc(t('notes.duzenleme_gecmisi'))} · ${esc(baseName(r.path))}</h2>
    <div class="versions"><div class="version-list"></div><div class="version-view"></div></div>
    </div><div class="dlg-foot"><button class="btn" data-more>${esc(t('notes.daha_eski_surumler'))}</button>
    <span class="spacer"></span><button class="btn" data-close>${esc(t('create.kapat'))}</button>
    <button class="btn primary" data-restore disabled>${esc(t('notes.bu_surume_don'))}</button></div></div>`, 'wide');
  const list = dlg.querySelector<HTMLElement>('.version-list')!;
  const view = dlg.querySelector<HTMLElement>('.version-view')!;
  const more = dlg.querySelector<HTMLButtonElement>('[data-more]')!;
  const restore = dlg.querySelector<HTMLButtonElement>('[data-restore]')!;
  dlg.querySelector<HTMLButtonElement>('[data-close]')!.onclick = () => dlg.close();
  let before: number | undefined;
  let picked = r;
  function add(version: DocRec, current = false) {
    const button = document.createElement('button');
    button.className = 'version';
    button.innerHTML = `<b>${esc(fmtDate(version.updated_at))}</b><small>${esc(current ? t('notes.simdiki_surum') : baseName(version.path))}</small>`;
    list.append(button);
    button.onclick = () => {
      picked = version;
      list.querySelector('.on')?.classList.remove('on');
      button.classList.add('on');
      restore.disabled = current || !!r.attachment !== !!version.attachment;
      if (version.attachment) {
        view.innerHTML = `<button class="btn">${icons.download} ${esc(t('files.indir'))} · ${esc(baseName(version.path))}</button>`;
        view.querySelector('button')!.onclick = () => void openBinary(version, true);
      } else {
        view.innerHTML = '<pre></pre>';
        view.firstChild!.textContent = version.content ?? '';
      }
    };
    if (current) button.click();
  }
  add(r, true);
  const load = async () => {
    more.disabled = true;
    try {
      const page = await recordVersions<DocRec>('docs', r.id, fileScope(r), before);
      if (!dlg.open || currentUid() !== uid) return;
      for (const { note } of page.versions) {
        if (note.updated_at !== r.updated_at) add(note);
      }
      before = page.last;
      more.hidden = !page.more;
    } catch { toast(t('ui.kaydedilemedi_baglantinizi_kontrol_edin')); }
    finally { more.disabled = false; }
  };
  more.onclick = load;
  restore.onclick = async () => {
    const version = picked;
    restore.disabled = true;
    try {
      if (version.attachment) await fileBlob(version.attachment, fileScope(r));
      if (!dlg.open || currentUid() !== uid) return;
      ensureCurrent(r);
      // An intentional restore must not be mistaken for a delayed echo of our own edit.
      const tab = docs.get(cloudKey(r.id));
      if (tab) tab.sent = [];
      await saveRecord('docs', { ...r, attachment: version.attachment, format: version.format,
        content: version.content ?? '', language: version.language ?? null });
      dlg.close();
    } catch (e) { toast((e as Error).message); restore.disabled = false; }
  };
  void load();
}

async function uploadInto(where: Loc, files: File[]) {
  let done = 0;
  const dir = where.dir ? where.path : parentOf(where.path);
  for (const f of files) {
    const format = editorFormat(f.name);
    if (format) {
      try {
        const attachment = await uploadAttachment(f, { name: f.name, space: where.scope, cache: false });
        const name = uniqueName(f.name.replace(/[\\/]/g, '_'), namesIn(inScope(where.scope), dir));
        if (await cloudCreate({ ...where, path: dir, dir: true }, name, false, '', { attachment, format })) done++;
      } catch (e) { toast((e as Error).message); }
      continue;
    }
    if (f.size > CLOUD_LIMIT) { toast(t('files.dosya_cok_buyuk_bulut', { p0: f.name })); continue; }
    const text = await f.text().catch(() => null);
    // A NUL byte early on means this is not text (an image, a zip…).
    if (text === null || /\u0000/.test(text.slice(0, 8000))) { toast(t('files.metin_dosyasi_degil', { p0: f.name })); continue; }
    const name = uniqueName(f.name.replace(/[\\/]/g, '_'), namesIn(inScope(where.scope), dir));
    if (await cloudCreate({ ...where, path: dir, dir: true }, name, false, text.replace(/\r\n/g, '\n'))) done++;
  }
  if (done) toast(t('files.yuklendi', { p0: done }));
}

function pickUpload(where: Loc) {
  const input = document.createElement('input');
  input.type = 'file';
  input.multiple = true;
  input.addEventListener('change', () => void uploadInto(where, [...(input.files ?? [])]));
  input.click();
}

async function download(name: string, text: string | Blob) {
  if (typeof text !== 'string' && desktop?.files.saveBinary) {
    await desktop.files.saveBinary(name, text);
    return;
  }
  if (desktop && typeof text === 'string') { await desktop.files.saveAs(name, text).catch((e: Error) => toast(e.message)); return; }
  const file = new File([text], name, { type: typeof text === 'string' ? 'text/plain' : text.type });
  // Phones have no downloads folder for web pages; the share sheet can save to Files or Drive.
  if (coarse() && navigator.canShare?.({ files: [file] })) {
    try { await navigator.share({ files: [file] }); return; } catch (e) { if ((e as Error).name === 'AbortError') return; }
  }
  const url = URL.createObjectURL(file);
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

function saveExpanded() {
  localStorage.setItem('remi.files.expanded', JSON.stringify([...expanded]));
}

// Changes made outside (another editor, git)
const ownWrites = new Map<string, number>();
async function changedOnDisk(list: string[]) {
  let tree = false;
  for (const p of list) {
    if (children.has(dirOf(p))) { children.delete(dirOf(p)); tree = true; }
    const doc = docs.get(p);
    if (!doc || Date.now() - (ownWrites.get(p) ?? 0) < 1500) continue;
    const disk = await desktop!.files.read(p).catch(() => null);
    if (!disk || disk.text === undefined || disk.text === doc.saved) continue;
    if (!dirty(doc)) { doc.saved = doc.text = disk.text; doc.mtime = disk.mtime ?? 0; doc.encoding = disk.encoding; doc.bom = !!disk.bom; if (!replaceInView?.(doc)) doc.state = null; }
    else { doc.saved = disk.text; toast(t('files.dosya_disarida_degisti', { p0: doc.name })); }
    render?.();
  }
  if (tree) void drawTree?.();
}

// Quick open (Ctrl+P)
function score(name: string, full: string, q: string) {
  const n = name.toLowerCase(); const f = full.toLowerCase();
  if (!q) return 1;
  if (n === q) return 1000;
  if (n.startsWith(q)) return 500 - n.length;
  if (n.includes(q)) return 300 - n.indexOf(q);
  let i = 0; let s = 0; let last = -2;
  for (const ch of q) { const at = f.indexOf(ch, i); if (at < 0) return 0; s += at === last + 1 ? 3 : 1; last = at; i = at + 1; }
  return s;
}

export async function quickOpen() {
  const items: { id: string; label: string; detail: string; icon: string }[] = [];
  for (const r of cloudRecords()) {
    const path = normalizePath(r.path);
    if (!path || isFolderMarker(path)) continue;
    const scope = (r._space as string | null) ?? null;
    items.push({ id: cloudKey(r.id), label: baseName(path), detail: [rootName(scope), parentOf(path)].filter(Boolean).join('/'), icon: scope ? icons.users : icons.cloud });
  }
  if (desktop) {
    const list = await desktop.files.all().catch(() => [] as string[]);
    const rel = (p: string) => { const r = roots.find((x) => p.toLowerCase().startsWith(x.path.toLowerCase())); return r ? `${r.name}${p.slice(r.path.length)}` : p; };
    for (const p of list) items.push({ id: p, label: base(p), detail: rel(dirOf(p)), icon: icons.file });
  }
  const { pick } = await import('./palette');
  const chosen = await pick(items, {
    placeholder: t('files.dosya_adi_yazin'), score: (item, q) => score(item.label, `${item.detail}/${item.label}`, q.toLowerCase()),
  });
  if (!chosen) return;
  if (chosen.id.startsWith('cloud:')) openCloud(chosen.id.slice(6));
  else void openPath(chosen.id);
}

// The screen
let render: (() => void) | null = null;
let drawTree: (() => Promise<void>) | null = null;
let markTab: ((doc: Doc) => void) | null = null;
let paintStatus: ((doc: Doc) => void) | null = null;
let replaceInView: ((doc: Doc, remote?: boolean) => boolean) | null = null;

/** Keys of the accessory bar shown above a phone's keyboard. */
const KEYS: { label: string; title?: string; run(v: CodeEditor): void }[] = [
  { label: '⇥', title: 'Tab', run: (v) => v.indent() },
  { label: '{ }', run: (v) => v.insert('{}', 1) },
  { label: '( )', run: (v) => v.insert('()', 1) },
  { label: '[ ]', run: (v) => v.insert('[]', 1) },
  { label: '< >', run: (v) => v.insert('<>', 1) },
  { label: '" "', run: (v) => v.insert('""', 1) },
  { label: "' '", run: (v) => v.insert("''", 1) },
  { label: ';', run: (v) => v.insert(';') },
  { label: '=', run: (v) => v.insert('=') },
  { label: ':', run: (v) => v.insert(':') },
  { label: '/', run: (v) => v.insert('/') },
  { label: '#', run: (v) => v.insert('#') },
  { label: '-', run: (v) => v.insert('-') },
];

routes.files = (host) => {
  const api = desktop?.files ?? null;
  host.classList.add('files-host');
  host.innerHTML = `<div class="files">
    <aside class="files-side" aria-label="${esc(t('files.gezgin'))}">
      <div class="files-side-head"><span>${esc(t('files.gezgin'))}</span>
        <button type="button" class="icon-btn" data-act="cloud-new-file" title="${esc(t('files.yeni_dosya'))}">${icons.filePlus}</button>
        <button type="button" class="icon-btn" data-act="cloud-new-folder" title="${esc(t('files.yeni_klasor'))}">${icons.folderPlus}</button>
        <button type="button" class="icon-btn" data-act="upload" title="${esc(t('files.dosya_yukle'))}">${icons.upload}</button>
        ${api ? `<button type="button" class="icon-btn" data-act="open-file" title="${esc(t('files.dosya_ac'))} (Ctrl+O)">${icons.file}</button>
        <button type="button" class="icon-btn" data-act="open-folder" title="${esc(t('files.klasor_ac'))}">${icons.folder}</button>` : ''}
        <button type="button" class="icon-btn" data-act="refresh" title="${esc(t('files.yenile'))}">${icons.refresh}</button>
        <button type="button" class="icon-btn files-drawer-close" data-act="tree" aria-label="${esc(t('create.kapat'))}">${icons.close}</button></div>
      <div class="files-tree" role="tree"></div>
    </aside>
    <div class="files-scrim" data-act="tree"></div>
    <div class="files-groups"></div>
  </div>`;
  const tree = host.querySelector<HTMLElement>('.files-tree')!;
  const groupsEl = host.querySelector<HTMLElement>('.files-groups')!;
  let cm: CM | null = null;
  const views: { view: CodeEditor | null; key: string | null }[] = [];
  let stopped = false;
  const setDrawer = (open: boolean) => host.classList.toggle('tree-open', open);

  // Tree
  const more = coarse() ? `<button type="button" class="tree-more" data-more aria-label="${esc(t('recordMenu.actions'))}">${icons.more}</button>` : '';
  const row = (e: FileEntry, depth: number) => `<div class="tree-row ${e.dir ? 'dir' : 'file'} ${e.dir && expanded.has(e.path) ? 'open' : ''}"
      role="treeitem" tabindex="-1" data-path="${esc(e.path)}" ${e.dir ? '' : `data-key="${esc(e.path)}"`} data-dir="${e.dir ? 1 : ''}" style="--d:${depth}" ${e.dir ? `aria-expanded="${expanded.has(e.path)}"` : ''} draggable="false">
      <span class="tw">${e.dir ? icons.chevron : ''}</span>${e.dir ? (expanded.has(e.path) ? icons.folderOpen : icons.folder) : icons.fileText}<span class="nm">${esc(e.name)}</span>${more}</div>`;
  const branch = async (dir: string, depth: number): Promise<string> => {
    if (!children.has(dir)) children.set(dir, await api!.list(dir).catch(() => []));
    let html = '';
    for (const e of children.get(dir)!) {
      html += row(e, depth);
      if (e.dir && expanded.has(e.path)) html += await branch(e.path, depth + 1);
    }
    return html;
  };
  const cloudAttrs = (scope: string | null, path: string, kind: 'root' | 'dir' | 'file', id?: string) =>
    `data-cloud="${kind}" data-scope="${esc(scope ?? '')}" data-cpath="${esc(path)}" ${id ? `data-id="${esc(id)}" data-key="${esc(cloudKey(id))}"` : ''}`;
  const cloudBranch = (scope: string | null, node: FolderNode, depth: number): string => {
    let html = '';
    for (const f of node.folders) {
      const open = expanded.has(treeKey(scope, f.path));
      html += `<div class="tree-row dir ${open ? 'open' : ''}" role="treeitem" tabindex="-1" ${cloudAttrs(scope, f.path, 'dir')} style="--d:${depth}" aria-expanded="${open}" draggable="true">
        <span class="tw">${icons.chevron}</span>${open ? icons.folderOpen : icons.folder}<span class="nm">${esc(f.name)}</span>${more}</div>`;
      if (open) html += cloudBranch(scope, f, depth + 1);
    }
    for (const f of node.files) {
      html += `<div class="tree-row file" role="treeitem" tabindex="-1" ${cloudAttrs(scope, f.path, 'file', f.id)} style="--d:${depth}" draggable="true">
        <span class="tw"></span>${icons.fileText}<span class="nm">${esc(f.name)}</span>${more}</div>`;
    }
    return html;
  };
  const cloudHtml = () => {
    let html = '';
    for (const scope of cloudRoots()) {
      const collapsed = expanded.has(`!${treeKey(scope, '')}`);
      html += `<div class="tree-root cloud ${collapsed ? '' : 'open'}" role="treeitem" tabindex="-1" ${cloudAttrs(scope, '', 'root')}>${icons.chevron}${scope ? icons.users : icons.cloud}<span class="nm">${esc(rootName(scope))}</span>${more}</div>`;
      if (collapsed) continue;
      const node = buildTree(inScope(scope));
      html += node.folders.length || node.files.length ? cloudBranch(scope, node, 1)
        : `<div class="tree-hint" style="--d:1">${esc(cloud === null && !snapshot('docs').length ? t('files.yukleniyor') : t('files.bulut_bos'))}</div>`;
    }
    return html;
  };
  drawTree = async () => {
    let html = cloudHtml();
    if (api) {
      roots = await api.roots();
      if (stopped) return;
      if (!roots.length) {
        html += `<div class="files-empty"><p>${esc(t('files.klasor_acilmadi'))}</p>
          <button type="button" class="btn" data-act="open-folder">${icons.folderPlus} ${esc(t('files.klasor_ac'))}</button>
          <p class="hint">${esc(t('files.surukle_birak_ipucu'))}</p></div>`;
      }
      for (const r of roots) {
        html += `<div class="tree-root ${expanded.has(`!${r.path}`) ? '' : 'open'}" data-root="${esc(r.path)}" data-path="${esc(r.path)}" data-dir="1">${icons.chevron}<span class="nm">${esc(r.name)}</span>${more}</div>`;
        if (!expanded.has(`!${r.path}`)) html += await branch(r.path, 1);
      }
    }
    if (stopped) return;
    tree.innerHTML = html;
    highlightTree();
  };
  let treeTimer = 0;
  const redrawTreeSoon = () => { clearTimeout(treeTimer); treeTimer = window.setTimeout(() => void drawTree?.(), 80); };

  const locOf = (el: HTMLElement): Loc => ({
    scope: el.dataset.scope || null, path: el.dataset.cpath ?? '', dir: el.dataset.cloud !== 'file', id: el.dataset.id,
  });
  tree.addEventListener('click', (ev) => {
    const target = ev.target as HTMLElement;
    const el = target.closest<HTMLElement>('[data-cloud], [data-path]');
    if (!el) return;
    if (target.closest('[data-more]')) { ev.stopPropagation(); return openTreeMenu(el, target.closest<HTMLElement>('[data-more]')!); }
    if (el.dataset.cloud) {
      const loc = locOf(el);
      if (el.dataset.cloud === 'root') return toggle(`!${treeKey(loc.scope, '')}`);
      if (el.dataset.cloud === 'dir') return toggle(treeKey(loc.scope, loc.path));
      openCloud(loc.id!);
      if (narrow()) setDrawer(false);
      return;
    }
    const p = el.dataset.path!;
    if (el.dataset.root !== undefined) { toggle(`!${p}`); return; }
    if (el.dataset.dir) toggle(p);
    else { void openPath(p); if (narrow()) setDrawer(false); }
  });
  const toggle = (key: string) => {
    if (expanded.has(key)) expanded.delete(key); else expanded.add(key);
    saveExpanded();
    void drawTree!();
  };
  tree.addEventListener('contextmenu', (ev) => {
    const el = (ev.target as HTMLElement).closest<HTMLElement>('[data-cloud], [data-path]');
    if (!el) return;
    ev.preventDefault();
    openTreeMenu(el, el, ev.clientX || ev.clientY ? { x: ev.clientX, y: ev.clientY } : undefined);
  });

  const openTreeMenu = (el: HTMLElement, anchor: HTMLElement, point?: { x: number; y: number }) => {
    if (el.dataset.cloud) return openMenu(cloudActions(locOf(el)), anchor, point);
    if (!api) return;
    const p = el.dataset.path!;
    const isDir = !!el.dataset.dir;
    const isRoot = el.dataset.root !== undefined;
    const where = isDir ? p : dirOf(p);
    const actions: MenuAction[] = [
      { label: t('files.yeni_dosya'), icon: icons.filePlus, run: () => void make(where, false) },
      { label: t('files.yeni_klasor'), icon: icons.folderPlus, run: () => void make(where, true) },
      ...(!isRoot ? [{ label: t('files.yeniden_adlandir'), icon: icons.edit, hint: 'F2', run: () => void rename(p) }] : []),
      { label: t('files.gezginde_goster'), icon: icons.external, run: () => void api.reveal(p) },
      ...(!isDir ? [{ label: t('files.yanda_ac'), icon: icons.columns, run: () => void openPath(p, groups.length > 1 ? 1 - focused : 1) }] : []),
      ...(isRoot ? [{ label: t('files.klasoru_kapat'), icon: icons.close, run: () => void api.closeFolder(p).then(drawTree!) }]
        : [{ label: t('files.geri_donusume_tasi'), icon: icons.trash, danger: true, hint: 'Del', run: () => void trash(p) }]),
    ];
    openMenu(actions, anchor, point);
  };

  const cloudActions = (loc: Loc): MenuAction[] => {
    const isRoot = loc.dir && !loc.path;
    const actions: MenuAction[] = [];
    const shared = fileSpace(loc.scope);
    if (shared && !loc.dir) actions.push({ label: commentsLabel(), icon: icons.comment, run: () => fileComments(shared, loc.id!) });
    if (shared && shared.owner === myUid() && isRoot) {
      actions.push({ label: t('sharing.davet_et'), icon: icons.users, run: () => shareSelection(loc, [], ensureCurrent, shared) });
    }
    if (!canEdit(shared)) return actions;
    if (!isRoot && !loc.scope) {
      actions.push({ label: shareLabel(), icon: icons.users, run: () => shareSelection(loc, affected(loc), ensureCurrent) });
    }
    if (loc.dir) {
      actions.push(
        { label: t('files.yeni_dosya'), icon: icons.filePlus, run: () => void newCloud(loc, false) },
        { label: t('files.yeni_klasor'), icon: icons.folderPlus, run: () => void newCloud(loc, true) },
        { label: t('files.dosya_yukle'), icon: icons.upload, run: () => pickUpload(loc) },
      );
    } else {
      const record = recordById(loc.id!);
      if (record) actions.push({ label: t('notes.duzenleme_gecmisi'), icon: icons.history, run: () => fileHistory(record) });
      if (record?.attachment) {
        actions.push({ label: t('files.yeni_surum_yukle'), icon: icons.upload, run: () => replaceBinary(record) });
      } else actions.push({ label: t('files.yanda_ac'), icon: icons.columns, run: () => openCloud(loc.id!, groups.length > 1 ? 1 - focused : 1) });
    }
    if (isRoot) return actions;
    actions.push(
      { label: t('files.yeniden_adlandir'), icon: icons.edit, hint: 'F2', run: () => void renameCloud(loc) },
      { label: t('files.tasi'), icon: icons.moveTo, run: () => moveDialog(loc) },
      { label: t('files.cogalt'), icon: icons.copy, run: () => void duplicateCloud(loc) },
    );
    if (!loc.dir) {
      actions.push({ label: t('files.indir'), icon: icons.download, run: () => {
        const open = docs.get(cloudKey(loc.id!));
        const rec = recordById(loc.id!);
        if (rec?.attachment) return void openBinary(rec, true);
        void download(baseName(loc.path), open && !open.loading ? open.text : recordById(loc.id!)?.content ?? '');
      } });
    }
    // Moving between the private cloud and shared spaces, like notes.
    if (loc.scope) actions.push({ label: t('sharing.yalnizca_bana_tasi'), icon: icons.lock, run: () => void moveTo(loc, null, parentOf(loc.path)) });
    for (const s of spacesFor('docs')) {
      if (s.id !== loc.scope && canEdit(fileSpace(s.id))) actions.push({ label: t('sharing.alanina_tasi', { p0: s.name }), icon: icons.users, run: () => void moveTo(loc, s.id, parentOf(loc.path)) });
    }
    actions.push({ label: t('notes.sil'), icon: icons.trash, danger: true, hint: 'Del', run: () => void deleteCloud(loc) });
    return actions;
  };

  const newCloud = async (where: Loc, folder: boolean) => {
    const name = await askName(folder ? t('files.klasor_adi') : t('files.dosya_adi'), '', true);
    if (!name) return;
    const id = await cloudCreate(where, name, folder);
    if (id && !folder) { openCloud(id); if (narrow()) setDrawer(false); }
  };

  const make = async (dir: string, folder: boolean) => {
    const name = await askName(folder ? t('files.klasor_adi') : t('files.dosya_adi'));
    if (!name || !api) return;
    try {
      const made = await api.create(dir, name, folder);
      expanded.add(dir);
      children.delete(dir);
      await drawTree!();
      if (!folder) void openPath(made);
    } catch (e) { toast((e as Error).message); }
  };
  const rename = async (p: string) => {
    const name = await askName(t('files.yeni_ad'), base(p));
    if (!name || name === base(p) || !api) return;
    try {
      const to = await api.rename(p, name);
      children.delete(dirOf(p));
      const doc = docs.get(p);
      if (doc) {
        rekey(doc, to);
        Object.assign(doc, { path: to, name: base(to) });
      }
      await drawTree!();
      render!();
    } catch (e) { toast((e as Error).message); }
  };
  const trash = async (p: string) => {
    if (!api || !(await ask(t('files.geri_donusume_tasinsin_mi', { p0: base(p) }), { danger: true }))) return;
    try {
      await api.trash(p);
      children.delete(dirOf(p));
      for (const g of groups) if (g.tabs.includes(p)) { const d = docs.get(p); if (d) d.saved = '\u0000'; }
      await drawTree!();
    } catch (e) { toast((e as Error).message); }
  };

  // Dragging cloud files and folders onto cloud folders (mouse only; touch uses "Move to…").
  const DRAG = 'application/x-reminote-doc';
  tree.addEventListener('dragstart', (ev) => {
    const el = (ev.target as HTMLElement).closest<HTMLElement>('[data-cloud=file], [data-cloud=dir]');
    if (!el || !ev.dataTransfer) return;
    ev.dataTransfer.setData(DRAG, JSON.stringify(locOf(el)));
    ev.dataTransfer.effectAllowed = 'move';
  });
  const dropTarget = (ev: DragEvent) => (ev.target as HTMLElement).closest<HTMLElement>('[data-cloud]');
  tree.addEventListener('dragover', (ev) => {
    const el = dropTarget(ev);
    if (!el || !ev.dataTransfer?.types.includes(DRAG)) return;
    ev.preventDefault();
    ev.stopPropagation();
    ev.dataTransfer.dropEffect = 'move';
    tree.querySelectorAll('.drop-target').forEach((x) => x !== el && x.classList.remove('drop-target'));
    el.classList.add('drop-target');
  });
  tree.addEventListener('dragleave', (ev) => (ev.target as HTMLElement).closest?.('.drop-target')?.classList.remove('drop-target'));
  tree.addEventListener('drop', (ev) => {
    const el = dropTarget(ev);
    const raw = ev.dataTransfer?.getData(DRAG);
    tree.querySelectorAll('.drop-target').forEach((x) => x.classList.remove('drop-target'));
    if (!el || !raw) return;
    ev.preventDefault();
    ev.stopPropagation();
    const from = JSON.parse(raw) as Loc;
    const to = locOf(el);
    void moveTo(from, to.scope, to.dir ? to.path : parentOf(to.path));
  });

  // Editor groups
  const persistView = (i: number) => {
    const v = views[i];
    if (v?.view && v.key && docs.has(v.key)) docs.get(v.key)!.state = v.view.state;
  };
  const saveText = (d: Doc) => {
    if (d.kind !== 'cloud') return '';
    const label = { saved: t('files.kaydedildi'), saving: t('files.kaydediliyor'), offline: t('files.cevrimdisi_kaydedildi'), error: t('files.kaydedilemedi'), big: t('files.bulut_icin_cok_buyuk') }[d.status ?? 'saved'];
    return `<span class="save-state ${d.status ?? 'saved'}" data-save>${esc(label)}</span>`;
  };
  const where = (d: Doc) => {
    if (d.kind === 'cloud') return `<span class="where">${d.space ? icons.users : icons.cloud}${esc(rootName(d.space))}/${esc(d.path ?? '')}</span>`;
    return `<span class="where">${esc(d.path ?? t('files.kaydedilmedi'))}</span>`;
  };
  const notice = (d: Doc) => {
    if (d.conflict === 'deleted') {
      return `<div class="files-notice" role="alert"><span>${esc(t('files.baska_yerde_silindi'))}</span>
        <button type="button" class="btn small" data-act="resave">${esc(t('files.yeniden_kaydet'))}</button>
        <button type="button" class="btn small" data-act="drop">${esc(t('create.kapat'))}</button></div>`;
    }
    if (d.conflict) {
      return `<div class="files-notice" role="alert"><span>${esc(t('files.uzakta_degisti'))}</span>
        <button type="button" class="btn small" data-act="compare">${esc(t('files.karsilastir'))}</button>
        <button type="button" class="btn small" data-act="theirs">${esc(t('files.onlarinkini_al'))}</button>
        <button type="button" class="btn small" data-act="mine">${esc(t('files.benimkini_koru'))}</button></div>`;
    }
    return '';
  };
  const welcome = () => `<div class="files-welcome"><h2>${icons.fileText}</h2>
    <div class="files-welcome-actions">
      <button type="button" class="btn primary" data-act="cloud-new-file">${icons.filePlus} ${esc(t('files.yeni_dosya'))}</button>
      <button type="button" class="btn files-drawer-open" data-act="tree">${icons.folder} ${esc(t('files.gezgin'))}</button>
    </div>
    ${coarse() ? '' : `<p><kbd>Ctrl P</kbd> ${esc(t('files.dosyaya_git'))}</p><p><kbd>Ctrl N</kbd> ${esc(t('files.yeni_dosya'))}</p>
    ${api ? `<p><kbd>Ctrl O</kbd> ${esc(t('files.dosya_ac'))}</p>` : ''}<p><kbd>Ctrl Shift P</kbd> ${esc(t('palette.komut_paleti'))}</p>`}</div>`;

  // While a shared file is in front, what others write in it is asked for more often.
  let endLive: (() => void) | null = null;
  const followLive = () => {
    const shared = !stopped && groups.some((g) => g.active && docs.get(g.active)?.space);
    if (shared) endLive ??= liveUpdates();
    else { endLive?.(); endLive = null; }
  };
  render = () => {
    if (stopped) return;
    followLive();
    const hadFocus = !!document.activeElement?.closest('.cm-editor') && groupsEl.contains(document.activeElement);
    // Keep each open editor's state before redrawing.
    views.forEach((_, i) => persistView(i));
    views.forEach((v) => v.view?.destroy());
    views.length = 0;
    groupsEl.classList.toggle('split', groups.length > 1);
    groupsEl.innerHTML = groups.map((g, i) => {
      const active = g.active ? docs.get(g.active)! : null;
      const editable = !!active && !active.problem && !active.loading && canEdit(fileSpace(active.space ?? null));
      return `<section class="files-group ${i === focused ? 'focused' : ''}" data-group="${i}">
      <div class="tabs" role="tablist">
        <button type="button" class="icon-btn files-drawer-open" data-act="tree" title="${esc(t('files.gezgin'))}">${icons.menu}</button>
        ${g.tabs.map((k) => { const d = docs.get(k)!; return `<div class="tab ${k === g.active ? 'on' : ''} ${dirty(d) && d.kind !== 'cloud' ? 'dirty' : ''}" role="tab" aria-selected="${k === g.active}" data-key="${esc(k)}" title="${esc(d.kind === 'cloud' ? `${rootName(d.space)}/${d.path}` : d.path ?? d.name)}">
        ${d.kind === 'cloud' ? (d.space ? icons.users : icons.cloud) : ''}<span class="nm">${esc(d.name)}</span><button type="button" class="x" data-close-tab aria-label="${esc(t('create.kapat'))}">${dirty(d) && d.kind !== 'cloud' ? '●' : '✕'}</button></div>`; }).join('')}
        <span class="spacer"></span>
        ${active && hasPreview(active.name) ? `<button type="button" class="icon-btn ${active.preview ? 'on' : ''}" data-act="preview" title="${esc(isCsvName(active.name) ? t('files.tablo') : t('files.onizleme'))} (Ctrl+Shift+V)">${isCsvName(active.name) ? icons.grid : icons.eye}</button>` : ''}
        ${editable ? `<button type="button" class="icon-btn" data-act="doc-menu" title="${esc(t('recordMenu.actions'))}">${icons.more}</button>` : ''}
        <button type="button" class="icon-btn hide-narrow" data-act="split" title="${esc(t('files.yana_bol'))} (Ctrl+\\)">${icons.columns}</button>
      </div>
      ${active ? notice(active) : ''}
      <div class="pane">${active ? '' : welcome()}</div>
      ${editable && coarse() ? `<div class="files-keys" role="toolbar">${KEYS.map((k, n) => `<button type="button" data-k="${n}" ${k.title ? `aria-label="${esc(k.title)}"` : ''}>${esc(k.label)}</button>`).join('')}
        <button type="button" data-k="undo" aria-label="${esc(t('files.geri_al'))}">${icons.undo}</button>
        <button type="button" data-k="redo" aria-label="${esc(t('files.yinele'))}">${icons.undo}</button>
        <button type="button" data-k="save" aria-label="${esc(t('ai.kaydet'))}">${icons.save}</button></div>` : ''}
      ${active ? `<div class="status">${where(active)}${saveText(active)}<span class="spacer"></span>
        <button type="button" class="status-btn" data-act="problems" data-problems hidden></button>
        <span data-pos></span>
        <button type="button" class="status-btn" data-act="language" data-lang title="${esc(t('files.dil'))}"></button>
        ${active.kind === 'local' ? `<span class="hide-narrow">${active.eol === '\r\n' ? 'CRLF' : 'LF'}</span><span class="hide-narrow">${active.encoding ?? 'UTF-8'}${active.bom ? ' BOM' : ''}</span>` : ''}</div>` : ''}
    </section>`;
    }).join('');
    groups.forEach((g, i) => {
      views[i] = { view: null, key: g.active };
      if (!g.active) return;
      const doc = docs.get(g.active)!;
      const pane = groupsEl.querySelector<HTMLElement>(`[data-group="${i}"] .pane`)!;
      if (doc.loading) { pane.innerHTML = `<div class="files-welcome"><p>${esc(t('files.yukleniyor'))}</p></div>`; return; }
      if (doc.problem) {
        pane.innerHTML = `<div class="files-welcome"><p>${esc(doc.problem)}</p>${api ? `<button type="button" class="btn" data-act="reveal">${icons.external} ${esc(t('files.gezginde_goster'))}</button>` : ''}</div>`;
        return;
      }
      const editorHost = document.createElement('div');
      editorHost.className = 'cm-host';
      pane.append(editorHost);
      let previewEl: HTMLElement | null = null;
      const paintPreview = () => {
        if (!previewEl) return;
        previewEl.innerHTML = isCsvName(doc.name) ? csvTable(doc.text) : markdownHtml(doc.text);
      };
      if (doc.preview && hasPreview(doc.name)) {
        pane.classList.add('with-preview');
        previewEl = document.createElement('article');
        previewEl.className = isCsvName(doc.name) ? 'files-preview files-csv' : 'md files-preview';
        paintPreview();
        pane.append(previewEl);
      }
      if (!cm) return;
      const groupEl = groupsEl.querySelector<HTMLElement>(`[data-group="${i}"]`)!;
      const pos = groupEl.querySelector<HTMLElement>('[data-pos]');
      const langBtn = groupEl.querySelector<HTMLElement>('[data-lang]');
      const problemsBtn = groupEl.querySelector<HTMLElement>('[data-problems]');
      let previewTimer = 0;
      let sniffTimer = 0;
      let shownLabel = '';
      // A file whose name says nothing gets its colours once enough has been typed to tell.
      const resniff = () => {
        if (doc.language || hasExtension(doc.name)) return;
        clearTimeout(sniffTimer);
        sniffTimer = window.setTimeout(() => {
          if (!stopped && docs.get(doc.key) === doc && cm!.resolveLanguage(doc.name, doc.text).label !== shownLabel) render!();
        }, 1200);
      };
      views[i].view = cm.createCodeEditor(editorHost, {
        readOnly: !canEdit(fileSpace(doc.space ?? null)),
        name: doc.name,
        text: doc.text,
        state: doc.state,
        language: doc.language,
        onChange: (text) => {
          const wasDirty = dirty(doc);
          doc.text = text;
          if (wasDirty !== dirty(doc)) markTab!(doc);
          if (doc.kind === 'cloud' && dirty(doc)) scheduleCloudSave(doc);
          keepSession();
          if (previewEl) { clearTimeout(previewTimer); previewTimer = window.setTimeout(paintPreview, 200); }
          resniff();
        },
        onCursor: (line, col) => { if (pos) pos.textContent = t('files.satir_sutun', { p0: line, p1: col }); },
        onFocus: () => { if (focused !== i) { focused = i; groupsEl.querySelectorAll('.files-group').forEach((el, j) => el.classList.toggle('focused', j === i)); highlightTree(); } },
        onLanguage: (label, plain) => {
          shownLabel = label;
          if (langBtn) langBtn.textContent = label === cm!.PLAIN ? t('files.duz_metin') : label;
          if (problemsBtn && plain) problemsBtn.hidden = true;
        },
        onProblems: (c: Counts) => {
          if (!problemsBtn) return;
          problemsBtn.hidden = !(c.error + c.warning + c.info);
          problemsBtn.className = `status-btn problems ${c.error ? 'has-error' : c.warning ? 'has-warning' : ''}`;
          problemsBtn.textContent = `⊗ ${c.error}  ⚠ ${c.warning}${c.info ? `  ⓘ ${c.info}` : ''}`;
          problemsBtn.title = t('files.sorunlar');
        },
        words: () => [...docs.values()].filter((d) => d !== doc && !d.loading && !d.problem).map((d) => ({ key: d.key, text: d.text })),
      });
    });
    highlightTree();
    // On phones focusing opens the keyboard: only give focus back when the editor had it.
    if (!coarse() || hadFocus) views[focused]?.view?.focus();
  };
  const csvTable = (text: string) => {
    const rows = parseCsv(text, 500);
    if (!rows.length) return '';
    const [head, ...body] = rows;
    return `<table><thead><tr>${head.map((c) => `<th>${esc(c)}</th>`).join('')}</tr></thead>
      <tbody>${body.map((r) => `<tr>${r.map((c) => `<td>${esc(c)}</td>`).join('')}</tr>`).join('')}</tbody></table>`;
  };
  markTab = (doc: Doc) => groupsEl.querySelectorAll<HTMLElement>(`.tab[data-key="${CSS.escape(doc.key)}"]`).forEach((tab) => {
    const show = dirty(doc) && doc.kind !== 'cloud';
    tab.classList.toggle('dirty', show);
    tab.querySelector('.x')!.textContent = show ? '●' : '✕';
  });
  paintStatus = (doc: Doc) => groups.forEach((g, i) => {
    if (g.active !== doc.key) return;
    const el = groupsEl.querySelector<HTMLElement>(`[data-group="${i}"] [data-save]`);
    if (el) el.outerHTML = saveText(doc);
  });
  replaceInView = (doc: Doc, remote = false) => {
    let done = false;
    groups.forEach((g, i) => { if (g.active === doc.key && views[i]?.view) { views[i].view!.replaceText(doc.text, remote); done = true; } });
    return done;
  };
  const highlightTree = () => {
    const active = groups[focused]?.active;
    tree.querySelectorAll('.tree-row.on').forEach((el) => el.classList.remove('on'));
    if (active) tree.querySelector(`.tree-row[data-key="${CSS.escape(active)}"]`)?.classList.add('on');
  };

  groupsEl.addEventListener('click', (ev) => {
    const target = ev.target as HTMLElement;
    const groupEl = target.closest<HTMLElement>('[data-group]');
    const gi = groupEl ? Number(groupEl.dataset.group) : focused;
    const tab = target.closest<HTMLElement>('.tab');
    if (tab && target.closest('[data-close-tab]')) return close(tab.dataset.key!, gi);
    if (tab) { persistView(gi); groups[gi].active = tab.dataset.key!; focused = gi; keepSession(); return render!(); }
    const key = target.closest<HTMLElement>('[data-k]')?.dataset.k;
    const view = views[gi]?.view;
    if (key && view) {
      if (key === 'undo') view.undo();
      else if (key === 'redo') view.redo();
      else if (key === 'save') { persistView(gi); void save(groups[gi].active); }
      else KEYS[Number(key)]?.run(view);
    }
  });
  // The accessory bar must not take focus from the editor, or the keyboard closes.
  groupsEl.addEventListener('pointerdown', (ev) => { if ((ev.target as HTMLElement).closest('.files-keys')) ev.preventDefault(); });
  groupsEl.addEventListener('auxclick', (ev) => {
    const tab = (ev.target as HTMLElement).closest<HTMLElement>('.tab');
    if (tab && ev.button === 1) close(tab.dataset.key!, Number(tab.closest<HTMLElement>('[data-group]')!.dataset.group));
  });
  const rootLoc = (): Loc => ({ scope: null, path: '', dir: true });
  host.addEventListener('click', (ev) => {
    const target = ev.target as HTMLElement;
    const act = target.closest<HTMLElement>('[data-act]')?.dataset.act;
    if (!act) return;
    const gi = Number(target.closest<HTMLElement>('[data-group]')?.dataset.group ?? focused);
    const doc = docs.get(groups[gi]?.active ?? '');
    if (act === 'tree') return setDrawer(!host.classList.contains('tree-open'));
    if (act === 'cloud-new-file') return void newCloud(rootLoc(), false);
    if (act === 'cloud-new-folder') return void newCloud(rootLoc(), true);
    if (act === 'upload') return pickUpload(rootLoc());
    if (act === 'open-folder' && api) void api.openFolder().then((r) => { if (r) { api.watch(); void drawTree!(); } });
    if (act === 'open-file') void openFiles();
    if (act === 'refresh') { children.clear(); void refreshNow(); void drawTree!(); }
    if (act === 'split') split(gi);
    if (act === 'reveal' && doc?.path && api) void api.reveal(doc.path);
    if (act === 'preview') togglePreview(gi);
    if (act === 'problems') views[gi]?.view?.openProblems();
    if (act === 'language') void chooseLanguage(gi);
    if (act === 'doc-menu') docMenu(gi, target.closest<HTMLElement>('[data-act]')!);
    if (doc && act === 'compare' && typeof doc.conflict === 'object') compare(doc);
    if (doc && act === 'theirs') takeTheirs(doc);
    if (doc && act === 'mine') keepMine(doc);
    if (doc && act === 'resave') { doc.conflict = undefined; void cloudSave(doc).then(() => render!()); }
    if (doc && act === 'drop') close(doc.key, gi, true);
  });
  const takeTheirs = (doc: Doc) => {
    if (typeof doc.conflict !== 'object') return;
    const theirs = doc.conflict.text;
    doc.conflict = undefined;
    doc.saved = doc.text = theirs;
    // Through the editor, so undo can still bring the user's version back.
    if (!replaceInView!(doc)) doc.state = null;
    setStatus(doc, 'saved');
    keepSession();
    render!();
  };
  const keepMine = (doc: Doc) => {
    if (typeof doc.conflict !== 'object') return;
    doc.saved = doc.conflict.text;
    doc.conflict = undefined;
    void cloudSave(doc);
    render!();
  };
  const compare = (doc: Doc) => {
    if (typeof doc.conflict !== 'object') return;
    const theirs = doc.conflict.text.split('\n');
    const mine = doc.text.split('\n');
    const inTheirs = new Set(theirs);
    const inMine = new Set(mine);
    const lines = (list: string[], other: Set<string>) => list.map((l) => `<div class="${other.has(l) ? '' : 'changed'}">${esc(l) || '&nbsp;'}</div>`).join('');
    const dlg = dialog(`<div class="dlg-body"><h2>${esc(doc.name)}</h2>
      <div class="files-compare"><section><h3>${esc(t('files.seninki'))}</h3><pre>${lines(mine, inTheirs)}</pre></section>
      <section><h3>${esc(t('files.uzaktaki'))}</h3><pre>${lines(theirs, inMine)}</pre></section></div></div>
      <div class="dlg-foot"><span class="spacer"></span>
        <button type="button" class="btn" data-act="theirs">${esc(t('files.onlarinkini_al'))}</button>
        <button type="button" class="btn primary" data-act="mine">${esc(t('files.benimkini_koru'))}</button></div>`, 'files-compare-dialog');
    dlg.querySelector('[data-act=theirs]')!.addEventListener('click', () => { dlg.close(); takeTheirs(doc); });
    dlg.querySelector('[data-act=mine]')!.addEventListener('click', () => { dlg.close(); keepMine(doc); });
  };
  const chooseLanguage = async (gi: number) => {
    const doc = docs.get(groups[gi]?.active ?? '');
    if (!doc || !cm) return;
    const detected = cm.resolveLanguage(doc.name, doc.text, null).label;
    const { pick } = await import('./palette');
    const items = [
      { id: '', label: t('files.otomatik_dil', { p0: detected === cm.PLAIN ? t('files.duz_metin') : detected }) },
      { id: cm.PLAIN, label: t('files.duz_metin') },
      ...cm.languageNames().map((n) => ({ id: n, label: n })),
    ];
    const chosen = await pick(items, { placeholder: t('files.dil'), limit: 200 });
    if (!chosen) return;
    persistView(gi);
    doc.language = chosen.id || null;
    if (doc.kind === 'cloud') void cloudSave(doc);
    keepSession();
    render!();
  };
  const docMenu = (gi: number, anchor: HTMLElement) => {
    const doc = docs.get(groups[gi]?.active ?? '');
    const view = views[gi]?.view;
    if (!doc || !view) return;
    const actions: MenuAction[] = [
      { label: t('files.bicimlendir'), icon: icons.code, hint: 'Shift+Alt+F', run: () => { if (!view.format()) toast(t('files.bicimlendirme_yok')); } },
      { label: t('files.satira_git'), icon: icons.select, hint: 'Ctrl+G', run: () => view.gotoLine() },
      { label: t('files.sorunlar'), icon: icons.flag, hint: 'Ctrl+Shift+M', run: () => view.openProblems() },
      { label: t('files.dil'), icon: icons.code, run: () => void chooseLanguage(gi) },
      { label: t('files.indir'), icon: icons.download, run: () => void download(doc.kind === 'untitled' ? `${doc.name}.txt` : doc.name, doc.text) },
    ];
    if (doc.kind === 'cloud' && doc.id && doc.path) {
      const loc: Loc = { scope: doc.space ?? null, path: doc.path, dir: false, id: doc.id };
      actions.push(
        { label: t('files.yeniden_adlandir'), icon: icons.edit, run: () => void renameCloud(loc) },
        { label: t('files.tasi'), icon: icons.moveTo, run: () => moveDialog(loc) },
      );
    }
    if (doc.kind === 'untitled' && desktop) actions.push({ label: t('files.buluta_kaydet'), icon: icons.cloud, run: () => void saveToCloud(doc) });
    openMenu(actions, anchor);
  };
  const openFiles = async () => { if (api) for (const p of await api.openFiles()) await openPath(p); };
  const split = (gi: number) => {
    persistView(gi);
    const key = groups[gi].active;
    if (groups.length > 1) { focused = 1 - gi; return render!(); }
    groups.push({ tabs: [], active: null });
    if (key) { // The same file opens beside it as its own tab.
      const doc = docs.get(key)!;
      if (doc.kind !== 'untitled') { groups[gi].tabs = groups[gi].tabs.filter((k) => k !== key); groups[gi].active = groups[gi].tabs[0] ?? null; groups[1].tabs = [key]; groups[1].active = key; }
    }
    focused = 1;
    if (!groups[0].tabs.length && groups.length > 1) { groups.shift(); focused = 0; }
    keepSession();
    render!();
  };
  const togglePreview = (gi: number) => {
    const doc = docs.get(groups[gi].active ?? '');
    if (!doc || !hasPreview(doc.name)) return;
    persistView(gi);
    doc.preview = !doc.preview;
    keepSession();
    render!();
  };

  // Files dragged in from the computer: local folders on desktop, uploads to the cloud elsewhere
  // or when dropped on a cloud folder.
  const fromOutside = (ev: DragEvent) => !!ev.dataTransfer?.types.includes('Files');
  host.addEventListener('dragover', (ev) => { if (!fromOutside(ev)) return; ev.preventDefault(); host.classList.add('drop'); });
  host.addEventListener('dragleave', (ev) => { if (ev.target === host || !host.contains(ev.relatedTarget as Node)) host.classList.remove('drop'); });
  host.addEventListener('drop', (ev) => {
    if (!fromOutside(ev)) return;
    ev.preventDefault();
    host.classList.remove('drop');
    const files = [...(ev.dataTransfer?.files ?? [])];
    const onCloud = (ev.target as HTMLElement).closest<HTMLElement>('[data-cloud]');
    if (!api || onCloud) return void uploadInto(onCloud ? locOf(onCloud) : rootLoc(), files);
    void (async () => {
      for (const f of files) {
        const p = await api.grantDropped(f).catch(() => null);
        if (!p) {
          if (api.saveBinary && editorFormat(f.name)) { await openDropped(f); continue; }
          // Only the contents are known here, so they open as a new file.
          const text = f.size <= CLOUD_LIMIT ? await f.text().catch(() => null) : null;
          if (text === null || text.includes('\0')) toast(t('files.ikili_dosya'));
          else newUntitled(f.name, text);
          continue;
        }
        const entries = await api.list(p).then(() => true, () => false);
        if (entries) { api.watch(); await drawTree!(); } else await openPath(p);
      }
    })();
  });

  const onKey = (ev: KeyboardEvent) => {
    if (document.querySelector('dialog[open]')) return;
    const ctrl = ev.ctrlKey || ev.metaKey;
    const k = ev.key.toLowerCase();
    const run = (fn: () => void) => { ev.preventDefault(); ev.stopPropagation(); fn(); };
    if (ctrl && k === 's') return run(() => { persistView(focused); void save(groups[focused].active, ev.shiftKey); });
    if (ctrl && !ev.shiftKey && k === 'p') return run(() => void quickOpen());
    if (ctrl && k === 'n' && !ev.shiftKey) return run(() => newUntitled());
    if (ctrl && k === 'o' && api) return run(() => void (ev.shiftKey ? api.openFolder().then((r) => { if (r) { api.watch(); void drawTree!(); } }) : openFiles()));
    if (ctrl && k === 'w') return run(() => { const a = groups[focused].active; if (a) close(a); });
    if (ctrl && ev.key === '\\') return run(() => split(focused));
    if (ctrl && ev.shiftKey && k === 'v') return run(() => togglePreview(focused));
    if (ctrl && ev.key === 'Tab') return run(() => {
      const g = groups[focused];
      if (g.tabs.length < 2 || !g.active) return;
      persistView(focused);
      g.active = g.tabs[(g.tabs.indexOf(g.active) + (ev.shiftKey ? -1 : 1) + g.tabs.length) % g.tabs.length];
      render!();
    });
    const inTree = (ev.target as HTMLElement).closest?.('.files-tree');
    const sel = inTree ? (ev.target as HTMLElement).closest<HTMLElement>('[data-cloud], [data-path]') : null;
    if (sel?.dataset.cloud && sel.dataset.cloud !== 'root') {
      if (ev.key === 'F2') return run(() => void renameCloud(locOf(sel)));
      if (ev.key === 'Delete') return run(() => void deleteCloud(locOf(sel)));
    } else if (sel) {
      if (ev.key === 'F2' && sel.dataset.root === undefined) return run(() => void rename(sel.dataset.path!));
      if (ev.key === 'Delete' && sel.dataset.root === undefined) return run(() => void trash(sel.dataset.path!));
    }
  };
  document.addEventListener('keydown', onKey, true);
  const stopChanges = api?.onChanged((list) => void changedOnDisk(list)) ?? (() => {});
  const stopOpen = desktop?.onOpenFiles((list) => list.forEach((p) => void openPath(p))) ?? (() => {});
  const onNet = () => docs.forEach((d) => { if (d.kind === 'cloud' && (d.status === 'saved' || d.status === 'offline')) setStatus(d, navigator.onLine ? 'saved' : 'offline'); });
  window.addEventListener('online', onNet);
  window.addEventListener('offline', onNet);
  // On phones the keyboard shrinks the visible area; the editor follows so the cursor stays in view.
  // While typing on a phone the bottom navigation bar is hidden, so it does not ride on the keyboard.
  const vv = window.visualViewport;
  const fit = () => {
    const typing = coarse() && !!document.activeElement?.closest('.files-host .cm-editor');
    document.documentElement.classList.toggle('files-typing', typing);
    const nav = document.querySelector<HTMLElement>('nav.nav');
    const navH = !typing && nav && getComputedStyle(nav).position === 'fixed' ? nav.offsetHeight : 0;
    host.style.setProperty('--files-nav', `${navH}px`);
    if (vv) host.style.setProperty('--vvh', `${Math.round(vv.height)}px`);
  };
  vv?.addEventListener('resize', fit);
  host.addEventListener('focusin', fit);
  host.addEventListener('focusout', () => setTimeout(fit, 50));
  fit();
  let stopWatch = () => {};

  void (async () => {
    await restoreSession();
    if (stopped) return;
    if (!groups.some((g) => g.active) && narrow()) setDrawer(true);
    stopWatch = watch<DocRec>('docs', (list) => {
      cloud = list.filter((r) => typeof r.path === 'string');
      reconcile(cloud);
      redrawTreeSoon();
    });
    cm = await import('./code-editor');
    if (stopped) return;
    await drawTree!();
    api?.watch();
    if (desktop) for (const p of await desktop.pendingFiles()) await openPath(p);
    render!();
  })();

  return {
    stop: () => {
      stopped = true;
      followLive();
      flushCloudSaves();
      views.forEach((_, i) => persistView(i));
      views.forEach((v) => v.view?.destroy());
      document.removeEventListener('keydown', onKey, true);
      window.removeEventListener('online', onNet);
      window.removeEventListener('offline', onNet);
      vv?.removeEventListener('resize', fit);
      document.documentElement.classList.remove('files-typing');
      stopChanges();
      stopOpen();
      stopWatch();
      cloud = null;
      render = null;
      drawTree = null;
      markTab = null;
      paintStatus = null;
      replaceInView = null;
      keepSession();
    },
  };
};
