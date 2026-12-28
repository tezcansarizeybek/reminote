// The phone's share menu (android/.../share): text, links, photos and recordings from other apps become
// a note, a to-do or shopping items, or go into a note that is already there.

import { Capacitor, registerPlugin } from '@capacitor/core';
import { attachmentIds, MAX_ATTACHMENT_BYTES, prepareImage, uploadAttachment } from './attachments';
import { t } from './i18n';
import { isNative } from './native';
import { noteTitle, openNoteEditor } from './notes';
import { noteContent, sharedNote, shoppingLines } from './share-text';
import { readSpaceField, spaceField } from './sharing';
import { addToShopping } from './shopping';
import { currentUid, draft, loadNote, loaded, save, snapshot, spaceName, type NoteDoc } from './sync';
import { dialog, esc, toast, val } from './ui';
import './share.css';

type SharedFile = { path: string; name: string; mime: string };
type Shared = { id: string; text: string; subject: string; files: SharedFile[]; skipped: number };
type Bridge = {
  next(): Promise<Partial<Shared>>;
  done(options: { id: string }): Promise<void>;
  addListener(event: 'shared', cb: () => void): Promise<unknown>;
};
type Kind = 'note' | 'todo' | 'item' | 'add';

const ShareReceiver = registerPlugin<Bridge>('ShareReceiver');
const MAX_TEXT_BYTES = 500_000;
const MAX_NOTE_BYTES = 1_000_000;

let listening = false;
let showing = false;

/** Shows what is waiting to be saved, now and whenever something is shared. Called once records can be opened. */
export function startShares() {
  if (!isNative()) return;
  if (!listening) {
    listening = true;
    void ShareReceiver.addListener('shared', () => void showNext());
  }
  void showNext();
}

async function showNext() {
  if (showing || !currentUid()) return;
  showing = true;
  try {
    const share = await ShareReceiver.next();
    if (!share.id) return;
    const finished = await saveShared(share as Shared);
    if (!finished) return; // Signed out meanwhile: it waits for the next sign-in.
    await ShareReceiver.done({ id: share.id });
  } catch (e) {
    console.error(e);
    return;
  } finally {
    showing = false;
  }
  void showNext();
}

const fileUrl = (file: SharedFile) => Capacitor.convertFileSrc(file.path);
const readFile = async (file: SharedFile) => {
  const res = await fetch(fileUrl(file));
  if (!res.ok) throw new Error(`shared file ${res.status}`);
  return res.blob();
};

/** Asks where a share goes and saves it; true once it is saved or dismissed. */
async function saveShared(share: Shared): Promise<boolean> {
  const uid = currentUid();
  let skipped = share.skipped;
  let text = share.text;
  const media: SharedFile[] = [];
  for (const file of share.files) {
    if (!file.mime.startsWith('text/')) {
      media.push(file);
      continue;
    }
    const blob = await readFile(file).catch(() => null);
    if (blob && blob.size <= MAX_TEXT_BYTES) text = [text, await blob.text()].filter(Boolean).join('\n\n');
    else skipped++;
  }
  const shared = sharedNote(text, share.subject);
  if (!shared.text && !shared.title && !media.length) {
    toast(t('share.alinamadi'));
    return true;
  }
  const lines = shoppingLines(shared.text);
  const kinds: [Kind, string][] = [
    ['note', t('notes.not')],
    ['todo', t('notes.gorev')],
    ...(lines.length && !media.length ? [['item', t('food.alisveris')] as [Kind, string]] : []),
    ['add', t('notes.nota_ekle')],
  ];
  const fresh = draft<NoteDoc>('notes');
  let kind: Kind = 'note';
  let body = shared.text;

  const dlg = dialog(`<form method="dialog" class="share-form">
    <div class="dlg-body"><h2>${esc(t('share.kaydet'))}</h2>
      <div class="seg share-kinds">${kinds.map(([k, label]) => `<button type="button" data-kind="${k}">${esc(label)}</button>`).join('')}</div>
      <label class="field" data-for="add">${esc(t('share.hangi_nota'))}<select name="target"></select></label>
      <label class="field" data-for="note todo">${esc(t('editor.baslik'))}<input name="title" maxlength="300" value="${esc(shared.title)}"></label>
      <label class="field"><span data-text></span><textarea name="text" rows="5"></textarea></label>
      ${media.length ? `<ul class="share-files">${media.map((f) => (f.mime.startsWith('image/')
        ? `<li><img src="${esc(fileUrl(f))}" alt="${esc(f.name)}"></li>`
        : `<li class="share-audio">♪ ${esc(f.name || t('editor.ses_kaydi'))}</li>`)).join('')}</ul>` : ''}
      <label class="field" data-for="todo">${esc(t('notes.hatirlatma'))}<input type="datetime-local" name="due"></label>
      <div data-for="note todo">${spaceField('notes', fresh)}</div>
      ${skipped ? `<div class="hint">${esc(t('share.bazilari_alinamadi'))}</div>` : ''}
      <div class="hint" role="status"></div>
    </div>
    <div class="dlg-foot"><span class="spacer"></span>
      <button type="button" class="btn" data-act="cancel">${esc(t('ai.vazgec'))}</button>
      <button type="submit" class="btn primary" autofocus>${esc(t('ai.kaydet'))}</button></div>
  </form>`);
  const form = dlg.querySelector('form')!;
  const area = form.elements.namedItem('text') as HTMLTextAreaElement;
  const target = form.elements.namedItem('target') as HTMLSelectElement;
  const submit = form.querySelector<HTMLButtonElement>('[type=submit]')!;
  const status = form.querySelector<HTMLElement>('[role=status]')!;
  area.value = body;

  const notes = () => snapshot<NoteDoc>('notes');
  const choose = (next: Kind) => {
    // The list for the shop is another reading of the same text: going back brings the text as it was.
    if (next === 'item' && kind !== 'item') {
      body = area.value;
      area.value = shoppingLines(body).join('\n');
    } else if (kind === 'item' && next !== 'item') area.value = body;
    kind = next;
    form.querySelectorAll<HTMLButtonElement>('[data-kind]').forEach((b) => {
      b.classList.toggle('on', b.dataset.kind === kind);
      b.setAttribute('aria-pressed', String(b.dataset.kind === kind));
    });
    form.querySelectorAll<HTMLElement>('[data-for]').forEach((el) => (el.hidden = !el.dataset.for!.split(' ').includes(kind)));
    form.querySelector('[data-text]')!.textContent = t(kind === 'item' ? 'shopping.urunler' : 'notes.metin');
    submit.disabled = kind === 'add' && !target.value;
  };
  void loaded<NoteDoc>('notes').then((list) => {
    target.innerHTML = [...list]
      .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
      .slice(0, 200)
      .map((n) => `<option value="${esc(n.id)}">${esc([noteTitle(n), spaceName(n._space as string | null)].filter(Boolean).join(' · '))}</option>`)
      .join('');
    form.querySelector<HTMLElement>('[data-kind=add]')!.hidden = !list.length;
    if (kind === 'add') choose(kind);
  });
  form.querySelector('.share-kinds')!.addEventListener('click', (e) => {
    const button = (e.target as HTMLElement).closest<HTMLElement>('[data-kind]');
    if (button && !saving) choose(button.dataset.kind as Kind);
  });
  choose('note');

  /** Already sent when a first try stopped halfway. */
  const sent = new Map<SharedFile, { id: string; name: string; audio: boolean }>();
  const upload = async (space: string | null) => {
    for (const file of media) {
      if (sent.has(file)) continue;
      const audio = file.mime.startsWith('audio/');
      const raw = new File([await readFile(file)], file.name || 'file', { type: file.mime });
      if (audio && raw.size > MAX_ATTACHMENT_BYTES) throw new Error(t('attachments.ekler_en_fazla_50_mb_olabilir'));
      const name = file.name || (audio ? t('editor.ses_kaydi') : '');
      sent.set(file, { id: await uploadAttachment(audio ? raw : await prepareImage(raw), { name, space }), name, audio });
    }
    return media.map((file) => sent.get(file)!);
  };

  /** Saves the form; gives what "Open" in the message opens. */
  const store = async (): Promise<NoteDoc | null> => {
    if (kind === 'item') {
      // One by one, so a list that stops halfway goes on from there.
      for (let rest = shoppingLines(area.value); rest.length; rest = rest.slice(1)) {
        await addToShopping({ name: rest[0], quantity: null, unit: null });
        area.value = rest.slice(1).join('\n');
      }
      return null;
    }
    const old = kind === 'add' ? notes().find((n) => n.id === target.value) : null;
    if (kind === 'add' && !old) throw new Error(t('comments.kayit_yok'));
    const place = old ? ((old._space as string | null) ?? null) : readSpaceField(form, fresh);
    const added = noteContent(area.value, await upload(place));
    // Uploading takes a while: the note may have changed since.
    const header = old ? notes().find((n) => n.id === old.id) : null;
    const now = header ? await loadNote(header) : null;
    if (old && !now) throw new Error(t('comments.kayit_yok'));
    const content = now ? [now.content.trimEnd(), added].filter(Boolean).join('\n\n') : added;
    const due = kind === 'todo' ? val(form, 'due') : '';
    const note: NoteDoc = now
      ? { ...now, content, attachments: attachmentIds(content) }
      : { ...fresh, kind: kind as 'note' | 'todo', title: val(form, 'title'), content, attachments: attachmentIds(content), due_at: due ? new Date(due).toISOString() : null, _space: place };
    if (new TextEncoder().encode(JSON.stringify(note)).length > MAX_NOTE_BYTES) throw new Error(t('notes.not_cok_uzun'));
    if (currentUid() !== uid) throw new Error(t('attachments.oturum_degisti'));
    await save<NoteDoc>('notes', note);
    return note;
  };

  let saving = false;
  form.querySelector('[data-act=cancel]')!.addEventListener('click', () => dlg.close());
  // Not to be closed halfway through saving.
  dlg.addEventListener('cancel', (e) => saving && e.preventDefault());
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (saving || (!area.value.trim() && !media.length && !(val(form, 'title') && kind !== 'add'))) return;
    saving = true;
    const controls = [...form.querySelectorAll<HTMLButtonElement | HTMLInputElement>('button, input, select, textarea')];
    controls.forEach((c) => (c.disabled = true));
    status.textContent = t('files.kaydediliyor');
    try {
      const note = await store();
      dlg.close();
      toast(t('files.kaydedildi'), {
        label: t('planning.ac'),
        run: () => { if (note) void openNoteEditor(note); else location.hash = '#/shopping'; },
      });
    } catch (error) {
      console.error(error);
      status.textContent = error instanceof Error && error.message ? error.message : t('files.kaydedilemedi');
    } finally {
      saving = false;
      controls.forEach((c) => (c.disabled = false));
    }
  });
  await new Promise<void>((resolve) => dlg.addEventListener('close', () => resolve(), { once: true }));
  return currentUid() === uid;
}
