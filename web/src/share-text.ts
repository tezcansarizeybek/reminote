// How text shared from another app becomes a note or shopping items.

/** Title and text for a note: a page's name goes to the title, unless the text says it already. */
export function sharedNote(text: string, subject: string): { title: string; text: string } {
  const body = text.replace(/\r\n?/g, '\n').trim();
  const name = subject.replace(/\s+/g, ' ').trim().slice(0, 200);
  return { title: name && !body.startsWith(name) ? name : '', text: body };
}

/** Note text (Markdown) that keeps the line breaks of plain text, with the attachments after it. */
export function noteContent(text: string, attachments: { id: string; name: string; audio: boolean }[] = []): string {
  const body = text.trim().replace(/([^\s])[ \t]*\n(?=[^\n])/g, '$1  \n');
  const files = attachments.map(({ id, name, audio }) => `![${name.replace(/[[\]\\\s]+/g, ' ').trim()}](att:${id}${audio ? ' "audio"' : ''})`);
  return [body, ...files].filter(Boolean).join('\n\n');
}

/** The things to buy in a shared list: a line each, without bullets, ticked ones and links. */
export function shoppingLines(text: string): string[] {
  return text
    .split(/[\n;]|(?<!\d),|,(?!\d)/)
    .map((line) => line.trim())
    .filter((line) => !/^(?:[-*•]\s*)?(?:\[x\]|[✓✔☑✅])/i.test(line) && !/https?:\/\//i.test(line))
    .map((line) => line.replace(/^(?:[-*•·▪◦–]\s*|\d+[.)]\s+)?(?:\[ ?\]\s*|[☐⬜]\s*)?/, '').trim())
    .filter(Boolean)
    .slice(0, 100);
}
