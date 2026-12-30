// The Markdown side of notes: how blank lines from the rich text editor are kept and shown.

/**
 * Markdown as it goes into a note. Blank lines inside are kept: the editor writes an empty
 * paragraph as four newlines (and `&nbsp;` for the ones after it), so squeezing newlines here
 * would drop them on the next save. Only the ends are trimmed.
 */
export const noteMarkdown = (markdown: string) => markdown.trim();

const FENCE = /^\s*(`{3,}|~{3,})/;

/**
 * Markdown for a reader that is not the editor: preview cards, shared notes, the Markdown export.
 * The editor writes one empty paragraph as four newlines (and the next ones as `&nbsp;`
 * paragraphs); a common Markdown renderer reads those four newlines as a single paragraph break
 * and the blank line would be gone. Give every empty paragraph an `&nbsp;` of its own, which
 * every Markdown renderer shows as an empty line. Lines inside fenced code blocks are left as
 * they are.
 */
export function readableNoteMarkdown(markdown: string): string {
  const lines = markdown.replace(/\r\n?/g, '\n').split('\n');
  const out: string[] = [];
  let fenceClose: RegExp | null = null;
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (fenceClose) {
      out.push(line);
      if (fenceClose.test(line)) fenceClose = null;
      i++;
      continue;
    }
    const opening = FENCE.exec(line);
    if (opening) {
      fenceClose = new RegExp(`^\\s*${opening[1][0]}{${opening[1].length},}\\s*$`);
      out.push(line);
      i++;
      continue;
    }
    if (line !== '') {
      out.push(line);
      i++;
      continue;
    }
    let end = i;
    while (end < lines.length && lines[end] === '') end++;
    const blanks = end - i;
    const atStart = out.length === 0;
    const atEnd = end === lines.length;
    if (atStart && atEnd) return Array<string>(Math.floor(blanks / 2)).fill('&nbsp;').join('\n\n');
    if (atStart) {
      const empties = Math.floor(blanks / 2);
      for (let n = 0; n < empties; n++) out.push('&nbsp;', '');
    } else if (atEnd) {
      const empties = Math.floor(blanks / 2);
      for (let n = 0; n < empties; n++) out.push('', '&nbsp;');
    } else {
      const empties = Math.max(0, Math.floor((blanks - 1) / 2));
      out.push('');
      for (let n = 0; n < empties; n++) out.push('&nbsp;', '');
    }
    i = end;
  }
  return out.join('\n');
}
