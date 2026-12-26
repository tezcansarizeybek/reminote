// "Mentions" (#/mentions): the comments that mention me, unseen ones marked. A phone notice opens
// this screen, as the server does not know which note a comment is on.

import { commentHtml, isComment, markSeen, myMentions, writerName, type CommentDoc } from './comments';
import { t } from './i18n';
import { icons } from './icons';
import { routes } from './routes';
import { snapshot, watch, type Doc, type NoteDoc } from './sync';
import { avatar } from './tasks';
import { emptyState, esc, fmtDate, toast } from './ui';

const recordOf = (c: CommentDoc) => snapshot<Doc & { title?: string }>(c.on).find((d) => d.id === c.record_id);

/** Opens the note or card a comment is on, at its comments. */
async function openComment(c: CommentDoc) {
  const record = recordOf(c);
  if (!record) return toast(t('comments.kayit_yok'));
  if (c.on === 'notes') await import('./notes').then((m) => m.openNoteEditor(record as NoteDoc));
  else await import('./planning').then((m) => m.editCard(record as never));
  // The editor puts the caret at the end of the text first.
  requestAnimationFrame(() => document.querySelector(`dialog[open] [data-comment="${CSS.escape(c.id)}"]`)?.scrollIntoView({ block: 'center' }));
}

routes.mentions = (host, ctx) => {
  host.innerHTML = `<div class="page-head"><h2 class="module-heading">${icons.at}<span>${esc(t('comments.bahsetmeler'))}</span></h2>
      <button type="button" class="btn" data-all-seen>${icons.check} <span>${esc(t('comments.tumunu_okundu'))}</span></button></div>
    <div class="mention-items"></div>`;
  const list = host.querySelector<HTMLElement>('.mention-items')!;
  const all = host.querySelector<HTMLButtonElement>('[data-all-seen]')!;
  const render = () => {
    const mentions = myMentions();
    all.hidden = !mentions.some((m) => !m.seen);
    const q = ctx.query().trim().toLocaleLowerCase();
    const shown = mentions.filter(({ comment: c }) => !q || `${c.text} ${c.author_email} ${recordOf(c)?.title ?? ''}`.toLocaleLowerCase().includes(q));
    list.innerHTML = shown.map(({ comment: c, seen }) => `<div role="button" tabindex="0" class="mention-item ${seen ? '' : 'fresh'}" data-id="${esc(c.id)}">
        ${avatar(c.author_email || '?')}
        <div class="comment-main"><div class="comment-head"><b>${esc(writerName(c))}</b><span>${esc(recordOf(c)?.title?.trim() || t('trash.basliksiz'))}</span>
            <span>${esc(fmtDate(c.created_at))}</span>${seen ? '' : `<span class="mention-new">${esc(t('comments.okunmadi'))}</span>`}</div>
          <div class="comment-text">${commentHtml(c)}</div></div></div>`).join('')
      || emptyState(icons.at, esc(t('comments.bahseden_yok')));
  };
  const open = (target: Element) => {
    const row = target.closest<HTMLElement>('[data-id]');
    const c = row && snapshot('comments').filter(isComment).find((one) => one.id === row.dataset.id);
    if (c && !target.closest('a')) void openComment(c);
  };
  list.addEventListener('click', (e) => open(e.target as Element));
  list.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target === (e.target as Element).closest('[data-id]')) open(e.target as Element);
  });
  all.addEventListener('click', () => markSeen());
  const stops = [watch('notes', render), watch('plans', render), watch('comments', render)];
  render();
  return { stop: () => stops.forEach((s) => s()), refresh: render };
};
