// Markdown to HTML for text that may come from someone else (shared notes): no raw HTML, and
// links lead only to web pages, mail, phone numbers and the app's own attachments.

import { Marked } from 'marked';

const SAFE = /^(?:https?:\/\/|mailto:|tel:|att:|#)/i;

const marked = new Marked({
  gfm: true,
  breaks: true,
  // Without these rules marked treats tags as text and escapes them.
  tokenizer: { html: () => undefined, tag: () => undefined },
  walkTokens(token) {
    if ((token.type !== 'link' && token.type !== 'image') || SAFE.test(token.href)) return;
    // Shown as written, without anywhere to go.
    Object.assign(token, { type: 'text', tokens: undefined, escaped: false });
  },
});

export const renderMarkdown = (source: string) => marked.parse(source, { async: false }) as string;
