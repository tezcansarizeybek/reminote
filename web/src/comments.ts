// Comments on shared notes and cards. Each is a record of its own (collection 'comments', sealed
// like what it is about), so two people writing at once never touch the same record. "@name"
// mentions a member of the space: they get a notice, and the mention waits on #/mentions until seen.

import { handles, mentionedIn, parts, typedMention } from './comment-text';
import { t } from './i18n';
import { icons } from './icons';
import { notifyMentioned } from './push';
import { currentUid, draft, removeForever, save, snapshot, spacesFor, watch, type Doc } from './sync';
import { avatar, membersOf, type Member } from './tasks';
import { ask, background, esc, fmtDate } from './ui';
import './comments.css';

export type CommentDoc = Doc & {
  on: 'notes' | 'plans';
  record_id: string;
  text: string;
  author: string;
  author_email: string;
  mentions: string[];
  edited_at?: string | null;
};
/** Which mentions this account has seen, on any device. Private, in the same collection. */
type SeenDoc = Doc & { on: 'read'; ids: string[] };
const SEEN = 'read';

export const isComment = (d: Doc): d is CommentDoc => (d.on === 'notes' || d.on === 'plans') && typeof d.text === 'string';
const commentsOf = (id: string) => snapshot('comments').filter(isComment).filter((c) => c.record_id === id)
  .sort((a, b) => a.created_at.localeCompare(b.created_at));

/** A comment's text as HTML. */
export const commentHtml = (c: CommentDoc) => parts(c.text, membersOf(c._space)).map((p) =>
  p.kind === 'mention' ? `<span class="mention ${p.uid === currentUid() ? 'me' : ''}">${esc(p.text)}</span>`
  : p.kind === 'link' ? `<a href="${esc(p.text)}" target="_blank" rel="noopener noreferrer">${esc(p.text)}</a>`
  : esc(p.text)).join('');

/** What to call the writer. */
export const writerName = (c: CommentDoc) => handles(membersOf(c._space)).get(c.author) ?? (c.author_email.split('@')[0] || '?');

let counts: Map<string, number> | null = null;
/** "💬 3" for a card in a list; nothing without comments. */
export function commentChip(id: string) {
  if (!counts) {
    counts = new Map();
    for (const c of snapshot('comments').filter(isComment)) counts.set(c.record_id, (counts.get(c.record_id) ?? 0) + 1);
    // A list asks for each of its cards: counted once per drawing.
    queueMicrotask(() => { counts = null; });
  }
  const n = counts.get(id);
  const label = n ? esc(t('comments.yorum_sayisi', { p0: n })) : '';
  return n ? `<span class="pill comment-chip" title="${label}" aria-label="${label}">${icons.comment}${n}</span>` : '';
}

/** Comments that mention me, newest first; `seen` once I have looked. */
export function myMentions(): { comment: CommentDoc; seen: boolean }[] {
  const me = currentUid();
  const docs = snapshot('comments');
  const seen = new Set((docs.find((d) => d.id === SEEN) as SeenDoc | undefined)?.ids ?? []);
  return docs.filter(isComment)
    .filter((c) => c.author !== me && Array.isArray(c.mentions) && c.mentions.includes(me ?? ''))
    .sort((a, b) => b.created_at.localeCompare(a.created_at))
    .map((comment) => ({ comment, seen: seen.has(comment.id) }));
}

/** Marks my mentions as seen: those on one record, or all of them. */
export function markSeen(recordId?: string) {
  const fresh = myMentions().filter((m) => !m.seen && (!recordId || m.comment.record_id === recordId)).map((m) => m.comment.id);
  if (!fresh.length) return;
  const mark = snapshot<SeenDoc>('comments').find((d) => d.id === SEEN) ?? draft<SeenDoc>('comments', { id: SEEN, on: 'read', ids: [], _space: null });
  void save('comments', { ...mark, ids: [...mark.ids, ...fresh].slice(-1000) }).catch((e) => console.warn('Mentions', e));
}

/** What was being written when a note was closed. */
const unsent = new Map<string, string>();

type Place = {
  on: CommentDoc['on'];
  id: string;
  /** Where the record is now: null when private, undefined while it is not saved yet. */
  space: () => string | null | undefined;
  /** Shows the number, and brings the comments into view. */
  button?: HTMLButtonElement;
};

/** The comments under a note or card. */
export function mountComments(host: HTMLElement, { on, id, space, button }: Place) {
  host.className = 'comments';
  host.innerHTML = `<h3>${icons.comment} ${esc(t('comments.yorumlar'))} <span class="comment-n"></span></h3>
    <ul class="comment-list"></ul>
    <p class="hint" data-private>${esc(t('comments.paylasinca'))}</p>
    <div class="comment-write">
      <div class="mention-list" role="listbox" aria-label="${esc(t('tasks.atanan_kisiler'))}" hidden></div>
      <textarea rows="2" maxlength="4000" aria-label="${esc(t('comments.yorum_yaz'))}" placeholder="${esc(t('comments.yorum_yaz'))}"></textarea>
      <div class="comment-send"><button type="button" class="btn small" data-cancel hidden>${esc(t('ai.vazgec'))}</button>
        <button type="button" class="btn small primary" data-send disabled title="Ctrl+Enter"></button></div>
    </div>`;
  const $ = <T extends HTMLElement>(s: string) => host.querySelector<T>(s)!;
  const list = $('.comment-list');
  const area = $<HTMLTextAreaElement>('textarea');
  const send = $<HTMLButtonElement>('[data-send]');
  const cancel = $<HTMLButtonElement>('[data-cancel]');
  const picker = $('.mention-list');
  let shown: CommentDoc[] = [];
  let editing: CommentDoc | null = null;

  const refresh = () => {
    const place = space();
    const me = currentUid();
    shown = place === undefined ? [] : commentsOf(id);
    const open = !!place && spacesFor(on).some((s) => s.id === place);
    host.hidden = !open && !shown.length;
    $('.comment-write').hidden = !open;
    $('[data-private]').hidden = open;
    $('.comment-n').textContent = shown.length ? String(shown.length) : '';
    if (button) {
      button.hidden = host.hidden;
      button.querySelector('.n')!.textContent = shown.length ? String(shown.length) : '';
    }
    list.innerHTML = shown.map((c) => `<li data-comment="${esc(c.id)}">
        ${avatar(c.author_email || '?', c.author === me)}
        <div class="comment-main"><div class="comment-head"><b title="${esc(c.author_email)}">${esc(c.author === me ? t('sharing.sen') : writerName(c))}</b>
            <span>${esc(fmtDate(c.created_at))}${c.edited_at ? ` · ${esc(t('comments.duzenlendi'))}` : ''}</span>
            ${c.author === me ? `<span class="comment-acts">
              ${open ? `<button type="button" class="icon-btn" data-edit title="${esc(t('expense-import.duzenle'))}" aria-label="${esc(t('expense-import.duzenle'))}">${icons.edit}</button>` : ''}
              <button type="button" class="icon-btn" data-remove title="${esc(t('notes.sil'))}" aria-label="${esc(t('notes.sil'))}">${icons.trash}</button></span>` : ''}</div>
          <div class="comment-text">${commentHtml(c)}</div></div></li>`).join('');
    // Being looked at right now.
    if (!host.hidden && document.visibilityState === 'visible') markSeen(id);
  };

  const paintWrite = () => {
    send.innerHTML = editing ? esc(t('ai.kaydet')) : `${icons.send} ${esc(t('comments.gonder'))}`;
    send.disabled = !area.value.trim();
    cancel.hidden = !editing;
  };
  const setEditing = (c: CommentDoc | null) => {
    editing = c;
    area.value = c ? c.text : unsent.get(id) ?? '';
    closePicker();
    paintWrite();
    area.focus();
  };

  const submit = () => {
    const text = area.value.trim();
    const place = space();
    const me = currentUid();
    if (!text || !place || !me) return;
    const people = membersOf(place);
    const mentions = mentionedIn(text, people).filter((uid) => uid !== me);
    const before = editing;
    // Deleted meanwhile on another device: it is not brought back.
    if (before && !shown.some((c) => c.id === before.id)) return setEditing(null);
    const comment = before
      ? { ...shown.find((c) => c.id === before.id)!, text, mentions, edited_at: text === before.text ? before.edited_at ?? null : new Date().toISOString() }
      : draft<CommentDoc>('comments', {
        on, record_id: id, text, mentions, author: me, author_email: people.find((p) => p.uid === me)?.email ?? '', _space: place,
      });
    if (!before) unsent.delete(id);
    background(save('comments', comment).then(() =>
      notifyMentioned(place, mentions.filter((uid) => !before?.mentions?.includes(uid)))));
    setEditing(null);
    list.lastElementChild?.scrollIntoView({ block: 'nearest' });
  };

  // "@": pick a member
  let options: Member[] = [];
  let at = 0;
  let from = 0;
  function closePicker() {
    options = [];
    picker.hidden = true;
  }
  const drawPicker = () => {
    const names = handles(membersOf(space()));
    picker.hidden = !options.length;
    picker.innerHTML = options.map((m, i) => `<button type="button" role="option" tabindex="-1" aria-selected="${i === at}" data-pick="${i}">
      ${avatar(m.email || '?')}<b>${esc(names.get(m.uid) ?? '')}</b><small>${esc(m.email)}</small></button>`).join('');
  };
  const suggest = () => {
    const typed = area.selectionStart === area.selectionEnd ? typedMention(area.value, area.selectionStart) : null;
    if (!typed) return closePicker();
    const q = typed.query.toLocaleLowerCase();
    options = membersOf(space()).filter((m) => m.email && m.uid !== currentUid() && m.email.toLocaleLowerCase().includes(q)).slice(0, 6);
    at = 0;
    from = typed.from;
    drawPicker();
  };
  const pick = (i: number) => {
    const name = options[i] && handles(membersOf(space())).get(options[i].uid);
    closePicker();
    if (!name) return;
    area.setRangeText(`@${name} `, from, area.selectionStart, 'end');
    area.focus();
    area.dispatchEvent(new Event('input', { bubbles: true }));
  };
  // Not the click: it would take the focus out of the text first.
  picker.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    const row = (e.target as Element).closest<HTMLElement>('[data-pick]');
    if (row) pick(Number(row.dataset.pick));
  });
  area.addEventListener('input', () => {
    if (!editing) unsent.set(id, area.value);
    paintWrite();
    suggest();
  });
  area.addEventListener('blur', closePicker);
  area.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    if (options.length && ['ArrowDown', 'ArrowUp', 'Enter', 'Tab', 'Escape'].includes(e.key)) {
      if (e.key === 'Escape') closePicker();
      else if (e.key === 'Enter' || e.key === 'Tab') pick(at);
      else {
        at = (at + (e.key === 'ArrowDown' ? 1 : -1) + options.length) % options.length;
        drawPicker();
      }
    } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) submit();
    else if (e.key === 'Escape' && editing) setEditing(null);
    else return;
    e.preventDefault();
    e.stopPropagation();
  });
  send.addEventListener('click', submit);
  cancel.addEventListener('click', () => setEditing(null));
  list.addEventListener('click', (e) => {
    const target = e.target as Element;
    const c = shown.find((one) => one.id === target.closest<HTMLElement>('[data-comment]')?.dataset.comment);
    if (!c) return;
    if (target.closest('[data-edit]')) setEditing(c);
    else if (target.closest('[data-remove]')) {
      void ask(t('comments.silinsin_mi'), { danger: true }).then((ok) => {
        if (!ok) return;
        if (editing?.id === c.id) setEditing(null);
        background(removeForever('comments', c.id, c), t('expenses.silinemedi'));
      });
    }
  });
  button?.addEventListener('click', () => {
    host.scrollIntoView({ block: 'start', behavior: 'smooth' });
    if (!$('.comment-write').hidden) area.focus({ preventScroll: true });
  });

  area.value = unsent.get(id) ?? '';
  paintWrite();
  refresh();
  const stopWatch = watch('comments', refresh);
  document.addEventListener('visibilitychange', refresh);
  return {
    refresh,
    stop: () => {
      stopWatch();
      document.removeEventListener('visibilitychange', refresh);
      if (!unsent.get(id)?.trim()) unsent.delete(id);
    },
  };
}
