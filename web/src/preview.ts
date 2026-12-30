// Read-only rendering of a note's Markdown for cards and lists.

import { renderAttachment } from './attachments';
import { renderMarkdown } from './markdown';
import { readableNoteMarkdown } from './note-markdown';

export { toggleTask } from './checklist';

/** Markdown to HTML with raw HTML disabled; attachments become placeholders filled by hydrate(). */
export function markdownHtml(source: string): string {
  let task = 0;
  return renderMarkdown(readableNoteMarkdown(source))
    .replace(/<input (checked="" )?disabled="" type="checkbox">/g, (_m, checked) =>
      `<input type="checkbox" data-task="${task++}" ${checked ? 'checked' : ''}>`,
    )
    .replace(
      /<img src="(att:[0-9a-f]{24})" alt="([^"]*)"(?: title="([^"]*)")?>/g,
      (_m, src, alt, title) => `<figure class="att" data-src="${src}" data-alt="${alt}" data-title="${title ?? ''}"></figure>`,
    );
}

/** Loads the attachments of rendered Markdown inside `root`. */
export function hydrate(root: HTMLElement) {
  root.querySelectorAll<HTMLElement>('figure.att[data-src]').forEach((el) => {
    const src = el.dataset.src!;
    delete el.dataset.src;
    renderAttachment(el, src, el.dataset.alt ?? '', el.dataset.title || null);
  });
}

/** Plain text of the Markdown, for search and auto titles. */
export const plainText = (source: string) =>
  source
    .replace(/&nbsp;|\u00a0/g, ' ')
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/^\s*(?:[-*+]|\d+[.)])\s+(\[[ xX]\]\s+)?/gm, '')
    .replace(/^[#>|\s-]+/gm, '')
    .replace(/[*_`~|]/g, '');
