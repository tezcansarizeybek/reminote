// Text-level helpers for the Files editor that need no browser: guessing a language from content,
// telling notepad-like files apart, CSV parsing for the table preview, JSON error positions.

/** Files edited like a notepad: word wrap, no line numbers, no lint. */
export const isPlainName = (name: string) => /\.(txt|text|log|csv|tsv|md|markdown|mdx|rst|adoc|nfo)$/i.test(name);
export const isMarkdownName = (name: string) => /\.(md|markdown|mdx)$/i.test(name);
export const isCsvName = (name: string) => /\.(csv|tsv)$/i.test(name);
/** A name with no extension (or a dotfile without one) says nothing about its language. */
export const hasExtension = (name: string) => /[^.]\.[^.]+$/.test(name);

const SQL = /^\s*(select\s+[\s\S]+\s+from|insert\s+into|update\s+\w+\s+set|delete\s+from|create\s+(table|view|index|database|or\s+replace)|alter\s+table|drop\s+(table|view|index)|with\s+\w+\s+as\s*\()\b/im;

/**
 * The language a text most likely is, by CodeMirror language-data name, or null for plain text.
 * Only looks at the start of the text: cheap enough to run while typing.
 */
export function sniffLanguage(text: string): string | null {
  const head = text.slice(0, 4000);
  const start = head.trimStart();
  if (!start) return null;
  const shebang = /^#!\s*(?:\S*\/)?([\w.-]+)(?:[ \t]+([\w.-]+))?/.exec(start);
  if (shebang) {
    const prog = shebang[1] === 'env' ? shebang[2] ?? '' : shebang[1];
    if (/^(ba|z|k|da|fi)?sh$/.test(prog)) return 'Shell';
    if (/^python[\d.]*$/.test(prog)) return 'Python';
    if (/^(node|deno|bun)$/.test(prog)) return 'JavaScript';
    if (/^ruby/.test(prog)) return 'Ruby';
    if (/^perl/.test(prog)) return 'Perl';
    if (/^(pwsh|powershell)/.test(prog)) return 'PowerShell';
    if (/^php/.test(prog)) return 'PHP';
  }
  if (start.startsWith('<?php')) return 'PHP';
  if (/^<!doctype\s+html|^<html[\s>]/i.test(start)) return 'HTML';
  if (start.startsWith('<?xml') || /^<svg[\s>]/i.test(start)) return 'XML';
  if (/^[[{]/.test(start)) {
    try { JSON.parse(text); return 'JSON'; } catch { /* Not JSON after all; keep looking. */ }
    if (/^\{\s*"[^"]*"\s*:/.test(start) || /^\[\s*[[{"\d-]/.test(start)) return 'JSON';
  }
  if (start.startsWith('---\n') || start.startsWith('---\r\n') || start.startsWith('%YAML')) {
    // Front matter followed by prose is Markdown, otherwise a YAML document.
    const end = start.indexOf('\n---', 3);
    return end > 0 && start.slice(end + 4).trim() ? 'Markdown' : 'YAML';
  }
  if (/^\s*(def|class)\s+\w+.*:\s*$/m.test(head) || /^(from\s+[\w.]+\s+import\s|import\s+[\w.]+(\s+as\s+\w+)?\s*$)/m.test(head) || /^if __name__ == ['"]__main__['"]:/m.test(head)) return 'Python';
  if (/^\s*(import\s.+\sfrom\s+['"]|export\s+(default\s+)?(function|const|class|interface|type)\b|const\s+\w+\s*=\s*require\()/m.test(head)) {
    return /:\s*(string|number|boolean|void)\b|^\s*(interface|type)\s+\w+/m.test(head) ? 'TypeScript' : 'JavaScript';
  }
  if (/^\s*(function\s+\w+\s*\(|(const|let|var)\s+\w+\s*=\s*(\(|function|async))/m.test(head)) return 'JavaScript';
  if (/^package\s+\w+\s*$/m.test(head) && /^func\s/m.test(head)) return 'Go';
  if (/^\s*(fn\s+main\s*\(|use\s+std::)/m.test(head)) return 'Rust';
  if (/^#include\s*[<"]/m.test(head)) return /\b(std::|class\s|namespace\s)/.test(head) ? 'C++' : 'C';
  if (/^\s*(public\s+)?(class|interface)\s+\w+.*\{/m.test(head) && /\b(public|private)\s+static\b|System\.out\./.test(head)) return 'Java';
  if (SQL.test(head)) return 'SQL';
  if (/^[\w.-]+\s*\{[^}]*[\w-]+\s*:\s*[^;]+;/m.test(head) || /^@(media|import|font-face|keyframes)\b/m.test(start)) return 'CSS';
  if (/^<([a-z][\w-]*)(\s[^>]*)?>[\s\S]*<\/\1>/i.test(start)) return 'HTML';
  if (/^#{1,6}\s+\S/m.test(head) || /^\s*[-*]\s+\[[ xX]\]\s/m.test(head) || /^```/m.test(head)) return 'Markdown';
  if (/^[\w.-]+:(\s+\S.*)?$/m.test(start.split('\n')[0]) && start.split('\n').slice(0, 20).filter((l) => /^\s*[\w.-]+:(\s|$)|^\s*-\s/.test(l)).length >= 3) return 'YAML';
  if (/^\[[\w. -]+\]\s*$/m.test(start.split('\n')[0]) && /^\s*[\w.-]+\s*=\s*\S/m.test(head)) return 'TOML';
  return null;
}

/** Where JSON.parse says the error is, as an offset into `text` (V8 and Firefox messages). */
export function jsonErrorOffset(text: string, message: string): number {
  const pos = /at position (\d+)/.exec(message);
  if (pos) return Math.min(Number(pos[1]), text.length);
  const lc = /line (\d+) column (\d+)/.exec(message);
  if (lc) {
    const lines = text.split('\n');
    const line = Math.min(Number(lc[1]), lines.length);
    let offset = 0;
    for (let i = 0; i < line - 1; i++) offset += lines[i].length + 1;
    return Math.min(offset + Number(lc[2]) - 1, text.length);
  }
  return /end of (JSON )?(input|data)/i.test(message) ? text.length : 0;
}

/** Pretty-printed JSON with the given indent, or null when the text is not JSON. */
export function formatJson(text: string, indent: string | number = 2): string | null {
  try {
    return `${JSON.stringify(JSON.parse(text), null, indent)}\n`;
  } catch {
    return null;
  }
}

/** Rows of a CSV (or TSV) text; quoted fields may hold separators, quotes ("") and new lines. */
export function parseCsv(text: string, limit = 2000): string[][] {
  const firstLine = text.slice(0, text.indexOf('\n') >>> 0);
  const sep = (firstLine.match(/\t/g)?.length ?? 0) > (firstLine.match(/,/g)?.length ?? 0) ? '\t'
    : (firstLine.match(/;/g)?.length ?? 0) > (firstLine.match(/,/g)?.length ?? 0) ? ';' : ',';
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"' && text[i + 1] === '"') { field += '"'; i++; }
      else if (c === '"') quoted = false;
      else field += c;
    } else if (c === '"' && field === '') quoted = true;
    else if (c === sep) { row.push(field); field = ''; }
    else if (c === '\n' || c === '\r') {
      if (c === '\r' && text[i + 1] === '\n') i++;
      row.push(field); field = '';
      rows.push(row); row = [];
      if (rows.length >= limit) return rows;
    } else field += c;
  }
  if (field !== '' || row.length) { row.push(field); rows.push(row); }
  return rows;
}

/** Lines with trailing spaces or tabs, as [line index, column where the spaces start]. */
export function trailingWhitespace(text: string, max = 200): [number, number][] {
  const out: [number, number][] = [];
  const lines = text.split('\n');
  for (let i = 0; i < lines.length && out.length < max; i++) {
    const line = lines[i].replace(/\r$/, '');
    const m = /[ \t]+$/.exec(line);
    // A line of only whitespace inside an indented block is common and harmless.
    if (m && m.index > 0) out.push([i, m.index]);
  }
  return out;
}

/**
 * Lines whose indentation goes against the file's habit: tabs in a space-indented file or the
 * other way round, or both mixed on one line. Returns line indexes.
 */
export function mixedIndentation(text: string, max = 200): number[] {
  const lines = text.split('\n');
  let tabs = 0;
  let spaces = 0;
  for (const l of lines) {
    if (l.startsWith('\t')) tabs++;
    else if (/^ {2,}\S/.test(l)) spaces++;
  }
  const out: number[] = [];
  const prefer = tabs >= spaces ? '\t' : ' ';
  for (let i = 0; i < lines.length && out.length < max; i++) {
    const indent = /^[ \t]*/.exec(lines[i])![0];
    if (!indent || !lines[i].trim()) continue;
    const mixed = indent.includes('\t') && indent.includes(' ') && !/^\t+ {1,3}$/.test(indent);
    const against = tabs && spaces && (prefer === '\t' ? /^ {2,}/.test(indent) : indent.startsWith('\t'));
    if (mixed || against) out.push(i);
  }
  return out;
}
