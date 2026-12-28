// Backups: every record this account can read, opened, and the attachments they show, in one ZIP file
// (backup.json, attachments/<place>/<id>.json and .bin), and every note as Markdown. Importing merges a
// backup into what is here; the JSON files of earlier versions, without attachments, still work.

import { Zip, ZipDeflate, ZipPassThrough, strToU8, unzipSync } from 'fflate';
import type { AttachmentMeta } from './attachments';
import { importable, makeBackup, mergeAction, notesMarkdown, parseBackup, type Backup } from './backup-logic';
import { desktop } from './desktop';
import { folderName, folderOf } from './folders';
import { t } from './i18n';
import { icons } from './icons';
import { isNative } from './native';
import { collections, loadNote, loaded, save, spacesFor, type Collection, type Doc, type NoteDoc } from './sync';
import { dialog, esc, fmtDate, toast } from './ui';
import './trash.css';

/** Collections that go into a backup: the trash is a holding place, not data of its own. */
const BACKED_UP = collections.filter((c) => c !== 'trash' && c !== 'snoozes');

/** A module's name and icon, for the trash list and the backup summary. */
export function moduleLabel(name: Collection): { label: string; icon: string } {
  const map: Record<Collection, [string, string]> = {
    notes: [t('trash.notlar'), icons.note],
    shopping: [t('trash.alisveris'), icons.cart],
    fridge: [t('trash.buzdolabi'), icons.refrigerator],
    expenses: [t('trash.harcamalar'), icons.wallet],
    recipes: [t('trash.tarifler'), icons.book],
    captures: [t('trash.hizli_kayitlar'), icons.mic],
    plans: [t('trash.planlama'), icons.kanban],
    counters: [t('trash.gun_sayaclari'), icons.hourglass],
    habits: [t('trash.aliskanliklar'), icons.habit],
    budgets: [t('trash.butceler'), icons.chart],
    meals: [t('trash.yemek_plani'), icons.utensils],
    templates: [t('trash.sablonlar'), icons.layout],
    docs: [t('nav.dosyalar'), icons.fileText],
    focus: [t('trash.odak'), icons.timer],
    trash: [t('nav.cop_kutusu'), icons.trash],
    comments: [t('comments.yorumlar'), icons.comment],
    layouts: [t('layouts.duzenler'), icons.overview],
    products: [t('barcode.urunler'), icons.barcode],
    snoozes: [t('tasks.hatirlatici'), icons.bell],
  };
  const [label, icon] = map[name] ?? [name, icons.file];
  return { label, icon };
}

const stamp = () => new Date().toISOString().slice(0, 10);

/** Hands a file to the user: a save dialog on the desktop, the share sheet on the phone, a download elsewhere. */
export async function offerFile(name: string, text: string | Blob, type: string) {
  if (desktop) {
    if (await (typeof text === 'string' ? desktop.files.saveAs(name, text) : desktop.files.saveBinary!(name, text))) toast(t('trash.dosya_kaydedildi'));
    return;
  }
  const blob = new Blob([text], { type });
  if (isNative() && typeof navigator.canShare === 'function') {
    const file = new File([blob], name, { type });
    if (navigator.canShare({ files: [file] })) {
      try {
        await navigator.share({ files: [file], title: name });
        return;
      } catch (e) {
        if ((e as DOMException).name === 'AbortError') return;
        // Fall through to a plain download.
      }
    }
  }
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

async function exportableNotes() {
  const notes = await loaded<NoteDoc>('notes');
  const full: NoteDoc[] = [];
  for (let i = 0; i < notes.length; i += 8) full.push(...await Promise.all(notes.slice(i, i + 8).map(loadNote)));
  return full;
}

/** The attachments a record shows. */
const attachmentsOf = (name: string, doc: Record<string, unknown>) => [
  ...(name === 'docs' && typeof doc.attachment === 'string' ? [doc.attachment] : []),
  ...(typeof doc.content === 'string' && name !== 'docs' ? [...doc.content.matchAll(/\]\(att:([0-9a-f]{24})/g)].map((m) => m[1]) : []),
];

async function exportAll(progress: (text: string) => void) {
  const data: Record<string, Doc[]> = {};
  for (const name of BACKED_UP) {
    const docs = name === 'notes' ? await exportableNotes() : await loaded(name);
    if (docs.length) data[name] = docs;
  }
  const wanted = new Map<string, { id: string; space: string | null }>();
  for (const [name, docs] of Object.entries(data)) for (const d of docs) for (const id of attachmentsOf(name, d)) {
    const space = typeof d._space === 'string' && d._space ? d._space : null;
    wanted.set(`${space ?? 'me'}/${id}`, { id, space });
  }
  const { attachmentData } = await import('./attachments');
  const pieces: Uint8Array<ArrayBuffer>[] = [];
  let failure: Error | null = null;
  const zip = new Zip((err, piece) => { if (err) failure = err; else pieces.push(new Uint8Array(piece)); });
  const add = (path: string, bytes: Uint8Array, packed: boolean) => {
    const entry = packed ? new ZipDeflate(path, { level: 6 }) : new ZipPassThrough(path);
    zip.add(entry);
    entry.push(bytes, true);
  };
  add('backup.json', strToU8(JSON.stringify(makeBackup(data), null, 2)), true);
  let done = 0;
  let missing = 0;
  for (const [path, { id, space }] of wanted) {
    progress(t('trash.ekler_hazirlaniyor', { p0: ++done, p1: wanted.size }));
    const found = await attachmentData(id, space).catch((e) => { console.warn('Attachment left out of the backup', e); return null; });
    if (!found) { missing++; continue; }
    add(`attachments/${path}.json`, strToU8(JSON.stringify(found.meta)), true);
    add(`attachments/${path}.bin`, new Uint8Array(await new Blob(found.bytes).arrayBuffer()), false);
  }
  zip.end();
  if (failure) throw failure;
  progress(missing ? t('trash.eksik_ekler', { p0: missing }) : '');
  await offerFile(`reminote-${stamp()}.zip`, new Blob(pieces, { type: 'application/zip' }), 'application/zip');
}

async function exportNotes() {
  const notes = await exportableNotes();
  if (!notes.length) return toast(t('trash.disa_aktarilacak_not_yok'));
  const md = notesMarkdown(
    notes,
    { untitled: t('trash.basliksiz'), folder: t('trash.klasor'), tags: t('trash.etiketler') },
    (n) => {
      const f = folderOf(n as NoteDoc);
      return f ? folderName(f) : null;
    },
  );
  await offerFile(`reminote-notes-${stamp()}.md`, md, 'text/markdown');
}

type Outcome = { added: number; replaced: number; skipped: number; failed: number };

/** What an opened backup file has of an attachment. */
type Attached = (space: string | null, id: string) => { meta: AttachmentMeta; bytes: Uint8Array<ArrayBuffer> } | null;

async function openBackupFile(file: File): Promise<{ backup: Backup; attached: Attached }> {
  const start = new Uint8Array(await file.slice(0, 2).arrayBuffer());
  if (start[0] !== 0x50 || start[1] !== 0x4b) return { backup: parseBackup(await file.text(), BACKED_UP), attached: () => null };
  const zip = new Uint8Array(await file.arrayBuffer());
  // One file at a time: the attachments together can be large.
  const read = (path: string) => unzipSync(zip, { filter: (f) => f.name === path })[path] as Uint8Array<ArrayBuffer> | undefined;
  const json = read('backup.json');
  if (!json) throw new Error('not-backup');
  return {
    backup: parseBackup(new TextDecoder().decode(json), BACKED_UP),
    attached: (space, id) => {
      const path = `attachments/${space ?? 'me'}/${id}`;
      const [meta, bytes] = [read(`${path}.json`), read(`${path}.bin`)];
      return meta && bytes ? { meta: { ...JSON.parse(new TextDecoder().decode(meta)), id }, bytes } : null;
    },
  };
}

async function importBackup(backup: Backup, attached: Attached, progress: (done: number, total: number) => void): Promise<Outcome> {
  const { attachmentsIn, fileBlob, restoreAttachment } = await import('./attachments');
  const held = new Map<string | null, Set<string>>();
  /** Brings a record's attachments to where the record goes; false when one is neither there nor in the backup. */
  const bring = async (ids: string[], from: string | null, to: string | null) => {
    let whole = true;
    for (const id of new Set(ids)) {
      let there = held.get(to);
      if (!there) held.set(to, (there = await attachmentsIn(to)));
      if (there.has(id)) continue;
      const kept = attached(from, id);
      if (!kept) { whole = false; continue; }
      await restoreAttachment(kept.meta, kept.bytes, to);
      there.add(id);
    }
    return whole;
  };
  const out: Outcome = { added: 0, replaced: 0, skipped: 0, failed: 0 };
  const total = Object.values(backup.collections).reduce((n, docs) => n + docs.length, 0);
  let done = 0;
  for (const [name, docs] of Object.entries(backup.collections) as [Collection, Record<string, unknown>[]][]) {
    const here = new Map((await loaded(name)).map((d) => [d.id, d]));
    const open = new Set(spacesFor(name).map((s) => s.id));
    for (const doc of docs) {
      const { fields, space } = importable(doc);
      const existing = here.get(fields.id as string);
      const action = mergeAction(existing, fields);
      try {
        const ids = action === 'skip' ? [] : attachmentsOf(name, fields);
        if (ids.length) {
          const target = existing ? (existing._space as string | null) ?? null : space && open.has(space) ? space : null;
          const whole = await bring(ids, space, target);
          // Never replace a working file with a broken link. A note is worth having without its pictures.
          if (name === 'docs') {
            if (!whole) throw new Error('Missing attachment');
            await fileBlob(ids[0], target);
          }
        }
        if (action === 'replace') {
          // The newer copy goes where the record already is, so it is not duplicated in another space.
          await save(name, { ...(fields as Doc), _space: existing!._space ?? null, _from: existing!._from });
          out.replaced++;
        } else if (action === 'add') {
          await save(name, { ...(fields as Doc), _space: space && open.has(space) ? space : null });
          out.added++;
        } else out.skipped++;
      } catch (e) {
        console.warn('Import failed for a record', e);
        out.failed++;
      }
      if (++done % 20 === 0) progress(done, total);
    }
  }
  progress(total, total);
  return out;
}

/** The backup dialog: export everything, export notes as Markdown, import a backup. */
export function openBackup() {
  const dlg = dialog(`<div class="dlg-body backup-dialog">
      <h2>${esc(t('trash.yedekleme'))}</h2>
      <p class="muted">${esc(t('trash.yedek_aciklama'))}</p>
      <p class="backup-note">${esc(t('trash.yedek_sifresiz'))}</p>
      <div class="backup-actions">
        <button type="button" class="btn primary" data-act="export">${icons.download}<span>${esc(t('trash.disa_aktar'))}</span></button>
        <button type="button" class="btn" data-act="markdown">${icons.fileText}<span>${esc(t('trash.notlari_markdown'))}</span></button>
      </div>
      <p class="backup-status" data-export aria-live="polite" hidden></p>
      <h3>${esc(t('trash.ice_aktar'))}</h3>
      <p class="muted">${esc(t('trash.ice_aktar_aciklama'))}</p>
      <label class="btn backup-pick">${icons.upload}<span>${esc(t('trash.yedek_dosyasi_sec'))}</span>
        <input type="file" accept=".zip,.json,application/zip,application/json" hidden></label>
      <div class="backup-preview" aria-live="polite"></div>
    </div>
    <div class="dlg-foot"><span class="spacer"></span><button type="button" class="btn" data-act="close">${esc(t('trash.kapat'))}</button></div>`, 'backup');
  const preview = dlg.querySelector<HTMLElement>('.backup-preview')!;
  let busy = false;
  const run = async (button: HTMLButtonElement, task: () => Promise<void>) => {
    if (busy) return;
    busy = true;
    button.disabled = true;
    try {
      await task();
    } catch (e) {
      console.error(e);
      toast(t('trash.disa_aktarilamadi'));
    } finally {
      busy = false;
      button.disabled = false;
    }
  };
  dlg.addEventListener('click', (e) => {
    const b = (e.target as Element).closest<HTMLButtonElement>('button[data-act]');
    if (!b) return;
    if (b.dataset.act === 'close') dlg.close();
    else if (b.dataset.act === 'export') void run(b, () => exportAll((text) => {
      const line = dlg.querySelector<HTMLElement>('[data-export]')!;
      line.hidden = !text;
      line.textContent = text;
    }));
    else if (b.dataset.act === 'markdown') void run(b, exportNotes);
  });
  dlg.addEventListener('cancel', (e) => {
    if (busy) e.preventDefault();
  });

  dlg.querySelector<HTMLInputElement>('input[type=file]')!.addEventListener('change', async (e) => {
    const input = e.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file || busy) return;
    let backup: Backup;
    let attached: Attached;
    try {
      ({ backup, attached } = await openBackupFile(file));
    } catch (err) {
      const reason = (err as Error).message;
      preview.innerHTML = `<p class="backup-error">${esc(reason === 'newer-version' ? t('trash.yedek_yeni_surum') : t('trash.gecersiz_yedek'))}</p>`;
      return;
    }
    const entries = Object.entries(backup.collections) as [Collection, unknown[]][];
    if (!entries.length) {
      preview.innerHTML = `<p class="backup-error">${esc(t('trash.yedek_bos'))}</p>`;
      return;
    }
    preview.innerHTML = `
      <p class="muted">${esc(backup.exported_at ? t('trash.yedek_tarihi', { p0: fmtDate(backup.exported_at) }) : file.name)}</p>
      <ul class="backup-counts">${entries.map(([name, docs]) => {
        const { label, icon } = moduleLabel(name);
        return `<li>${icon}<span>${esc(label)}</span><b>${docs.length}</b></li>`;
      }).join('')}</ul>
      <p class="muted">${esc(t('trash.birlestirme_kurali'))}</p>
      <button type="button" class="btn primary" data-import>${esc(t('trash.ice_aktar'))}</button>
      <p class="backup-status" hidden></p>`;
    const go = preview.querySelector<HTMLButtonElement>('[data-import]')!;
    const status = preview.querySelector<HTMLElement>('.backup-status')!;
    go.addEventListener('click', async () => {
      if (busy) return;
      busy = true;
      go.disabled = true;
      status.hidden = false;
      try {
        const out = await importBackup(backup, attached, (done, total) => {
          status.textContent = t('trash.ice_aktariliyor', { p0: done, p1: total });
        });
        status.textContent = t('trash.ice_aktarma_sonucu', { p0: out.added, p1: out.replaced, p2: out.skipped });
        if (out.failed) status.textContent += ` ${t('trash.ice_aktarilamayan', { p0: out.failed })}`;
        toast(t('trash.ice_aktarildi'));
      } catch (err) {
        console.error(err);
        status.textContent = t('trash.ice_aktarilamadi');
        go.disabled = false;
      } finally {
        busy = false;
      }
    });
  });
}
