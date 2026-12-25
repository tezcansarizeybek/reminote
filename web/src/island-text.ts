// Text, table and subtitle conversions of the File Island. No DOM here, so that they can be tested.
import { strFromU8, strToU8, unzipSync, zipSync } from 'fflate';

const xml = (s: string) => s.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const plain = (s: string) => s.replace(/&#x([\da-f]+);/gi, (_, n) => String.fromCodePoint(parseInt(n, 16))).replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(Number(n)))
  .replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&nbsp;/g, ' ').replace(/&amp;/g, '&');

/** Text files are UTF-8, or Windows-1254 in older Turkish ones. */
export function decode(bytes: Uint8Array): string {
  if (bytes[0] === 255 && bytes[1] === 254) return new TextDecoder('utf-16le').decode(bytes);
  try { return new TextDecoder('utf-8', { fatal: true }).decode(bytes); } catch { return new TextDecoder('windows-1254').decode(bytes); }
}

// Documents: a list of paragraphs, headings and list items on the way between formats.
export type Block = { text: string; level?: number; item?: boolean };
const inline = (s: string) => s.replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/\[([^\]]+)\]\([^)]*\)/g, '$1').replace(/(\*\*|__|~~)(.+?)\1/g, '$2').replace(/(^|[^\w*])[*_]([^*_\n]+)[*_](?!\w)/g, '$1$2').replace(/`([^`]+)`/g, '$1');

export function fromMarkdown(text: string): Block[] {
  const out: Block[] = [];
  for (const line of text.replace(/\r/g, '').split('\n')) {
    const head = /^(#{1,6})\s+(.*)$/.exec(line), item = /^\s*(?:[-*+]|\d+[.)])\s+(?:\[[ xX]\]\s+)?(.*)$/.exec(line);
    if (/^\s*(```.*|---+|\*\*\*+)\s*$/.test(line)) continue;
    if (head) out.push({ text: inline(head[2]), level: head[1].length });
    else if (item) out.push({ text: inline(item[1]), item: true });
    else if (line.trim()) out.push({ text: inline(line.trim()) });
  }
  return out;
}
export const fromText = (text: string): Block[] => text.replace(/\r/g, '').split('\n').map((s) => ({ text: s }));
export function fromHtml(html: string): Block[] {
  const body = html.replace(/<!--[\s\S]*?-->/g, '').replace(/<(script|style|head|title)\b[\s\S]*?<\/\1>/gi, '');
  return body.replace(/\s+/g, ' ').replace(/<h([1-6])\b[^>]*>/gi, '\n\u0001$1').replace(/<li\b[^>]*>/gi, '\n\u0002').replace(/<br\b[^>]*>|<\/?(p|div|h[1-6]|li|ul|ol|tr|table|section|article|header|footer|blockquote|pre)\b[^>]*>/gi, '\n')
    .replace(/<\/t[dh]>/gi, '\t').replace(/<[^>]+>/g, '').split('\n').map((s) => plain(s).trim()).filter(Boolean)
    .map((s) => (s[0] === '\u0001' ? { text: s.slice(2).trim(), level: Number(s[1]) } : s[0] === '\u0002' ? { text: s.slice(1).trim(), item: true } : { text: s })).filter((b) => b.text);
}
export function fromDocx(bytes: Uint8Array): Block[] {
  const file = unzipSync(bytes, { filter: (f) => f.name === 'word/document.xml' })['word/document.xml'];
  if (!file) throw Error('DOCX?');
  return [...strFromU8(file).matchAll(/<w:p[ >][\s\S]*?<\/w:p>/g)].map(([p]) => {
    const text = plain([...p.matchAll(/<w:t(?: [^>]*)?>([^<]*)<\/w:t>|<w:(tab|br)\b[^>]*\/>/g)].map((m) => m[1] ?? (m[2] === 'tab' ? '\t' : '\n')).join(''));
    const level = /<w:pStyle w:val="(?:Heading|Balk|heading )(\d)"/.exec(p)?.[1];
    return { text, ...(level ? { level: Number(level) } : {}), ...(/<w:numPr>/.test(p) ? { item: true } : {}) };
  });
}
export function toDocx(blocks: Block[]): Uint8Array {
  const paragraphs = blocks.map((b) => {
    const size = b.level ? [36, 30, 26, 24, 22, 22][b.level - 1] : 0;
    const style = b.level ? `<w:pPr><w:pStyle w:val="Heading${b.level}"/></w:pPr>` : b.item ? '<w:pPr><w:ind w:left="425" w:hanging="283"/></w:pPr>' : '';
    return `<w:p>${style}<w:r>${size ? `<w:rPr><w:b/><w:sz w:val="${size}"/></w:rPr>` : ''}<w:t xml:space="preserve">${b.item ? '• ' : ''}${xml(b.text)}</w:t></w:r></w:p>`;
  }).join('');
  const head = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';
  const styles = [1, 2, 3, 4, 5, 6].map((n) => `<w:style w:type="paragraph" w:styleId="Heading${n}"><w:name w:val="heading ${n}"/><w:pPr><w:outlineLvl w:val="${n - 1}"/></w:pPr></w:style>`).join('');
  const w = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"', rel = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships', type = 'application/vnd.openxmlformats-officedocument.wordprocessingml';
  return zipSync({
    '[Content_Types].xml': strToU8(`${head}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="${type}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="${type}.styles+xml"/></Types>`),
    '_rels/.rels': strToU8(`${head}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${rel}/officeDocument" Target="word/document.xml"/></Relationships>`),
    'word/_rels/document.xml.rels': strToU8(`${head}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${rel}/styles" Target="styles.xml"/></Relationships>`),
    'word/styles.xml': strToU8(`${head}<w:styles ${w}>${styles}</w:styles>`),
    'word/document.xml': strToU8(`${head}<w:document ${w}><w:body>${paragraphs}<w:sectPr/></w:body></w:document>`),
  });
}
const page = (title: string, body: string) => `<!doctype html>\n<html>\n<head><meta charset="utf-8"><title>${xml(title)}</title>\n<style>body{font:16px/1.6 system-ui,sans-serif;max-width:46rem;margin:2rem auto;padding:0 1rem}table{border-collapse:collapse}td,th{border:1px solid #ccc;padding:.3rem .6rem;text-align:left}</style></head>\n<body>\n${body}\n</body>\n</html>\n`;
export const toMarkdown = (blocks: Block[]) => blocks.map((b) => (b.level ? '#'.repeat(b.level) + ' ' : b.item ? '- ' : '') + b.text).join('\n\n').replace(/^(- .*)\n\n(?=- )/gm, '$1\n').trim() + '\n';
export const toText = (blocks: Block[]) => blocks.map((b) => (b.item ? '• ' : '') + b.text).join('\n').trim() + '\n';
export const toHtml = (title: string, blocks: Block[]) => page(title, blocks.map((b) => (b.level ? `<h${b.level}>${xml(b.text)}</h${b.level}>` : b.item ? `<li>${xml(b.text)}</li>` : b.text.trim() ? `<p>${xml(b.text)}</p>` : '')).filter(Boolean).join('\n').replace(/(?:<li>.*<\/li>\n?)+/g, (s) => `<ul>\n${s.trimEnd()}\n</ul>\n`));

// Tables: rows of text cells.
type Rows = string[][];
export function fromCsv(text: string, separator?: string): Rows {
  text = text.replace(/^\ufeff/, '');
  const first = text.slice(0, text.search(/\r|\n|$/));
  // Turkish and other European Excel versions write semicolons.
  const sep = separator ?? [';', '\t', ','].reduce((a, b) => (first.split(b).length > first.split(a).length ? b : a), ',');
  const rows: Rows = [];
  let row: string[] = [], cell = '', quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c !== '"') cell += c;
      else if (text[i + 1] === '"') { cell += '"'; i++; } else quoted = false;
    } else if (c === '"' && !cell) quoted = true;
    else if (c === sep) { row.push(cell); cell = ''; }
    else if (c === '\n') { rows.push([...row, cell]); row = []; cell = ''; }
    else if (c !== '\r') cell += c;
  }
  if (cell || row.length) rows.push([...row, cell]);
  return rows;
}
export const toCsv = (rows: Rows, sep: string) => '\ufeff' + rows.map((r) => r.map((c) => (/["\r\n]/.test(c) || c.includes(sep) ? `"${c.replace(/"/g, '""')}"` : c)).join(sep)).join('\r\n') + '\r\n';
export function fromJson(text: string): Rows {
  const data: unknown = JSON.parse(text.replace(/^\ufeff/, ''));
  const list = Array.isArray(data) ? data : [data];
  const show = (v: unknown) => (v == null ? '' : typeof v === 'object' ? JSON.stringify(v) : String(v));
  if (list.every((r) => Array.isArray(r))) return (list as unknown[][]).map((r) => r.map(show));
  const objects = list.map((r) => (r && typeof r === 'object' ? r : { value: r }) as Record<string, unknown>);
  const keys = [...new Set(objects.flatMap((o) => Object.keys(o)))];
  return [keys, ...objects.map((o) => keys.map((k) => show(o[k])))];
}
export const toJson = ([head = [], ...rows]: Rows) => JSON.stringify(rows.map((r) => Object.fromEntries(head.map((h, i) => [h || `${i + 1}`, r[i] ?? '']))), null, 2) + '\n';
const letters = (n: number): string => (n < 0 ? '' : letters(Math.floor(n / 26) - 1) + String.fromCharCode(65 + (n % 26)));
export function toXlsx(rows: Rows): Uint8Array {
  const head = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>', main = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main', rel = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships', type = 'application/vnd.openxmlformats-officedocument.spreadsheetml';
  // Only what survives the trip becomes a number: not 007, a phone number or a long id.
  const number = (c: string) => /^-?(0|[1-9]\d{0,14})(\.\d+)?$/.test(c) && String(Number(c)) === c;
  const sheet = rows.map((r, y) => `<row r="${y + 1}">${r.map((c, x) => (c === '' ? '' : number(c) ? `<c r="${letters(x)}${y + 1}"><v>${c}</v></c>` : `<c r="${letters(x)}${y + 1}" t="inlineStr"><is><t xml:space="preserve">${xml(c)}</t></is></c>`)).join('')}</row>`).join('');
  return zipSync({
    '[Content_Types].xml': strToU8(`${head}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="${type}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="${type}.worksheet+xml"/></Types>`),
    '_rels/.rels': strToU8(`${head}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>`),
    'xl/_rels/workbook.xml.rels': strToU8(`${head}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${rel}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>`),
    'xl/workbook.xml': strToU8(`${head}<workbook xmlns="${main}" xmlns:r="${rel}"><sheets><sheet name="1" sheetId="1" r:id="rId1"/></sheets></workbook>`),
    'xl/worksheets/sheet1.xml': strToU8(`${head}<worksheet xmlns="${main}"><sheetData>${sheet}</sheetData></worksheet>`),
  });
}
/** The first sheet. Dates stay the day numbers Excel keeps. */
export function fromXlsx(bytes: Uint8Array): Rows {
  const files = unzipSync(bytes, { filter: (f) => /^xl\/(sharedStrings|worksheets\/sheet\d+)\.xml$/.test(f.name) });
  const name = Object.keys(files).filter((n) => n.includes('sheet') && n.includes('worksheets')).sort((a, b) => parseInt(a.replace(/\D/g, '')) - parseInt(b.replace(/\D/g, '')))[0];
  if (!name) throw Error('XLSX?');
  const texts = (s: string) => plain([...s.matchAll(/<t(?: [^>]*)?>([^<]*)<\/t>/g)].map((m) => m[1]).join(''));
  const shared = files['xl/sharedStrings.xml'] ? [...strFromU8(files['xl/sharedStrings.xml']).matchAll(/<si>([\s\S]*?)<\/si>/g)].map((m) => texts(m[1])) : [];
  const rows: Rows = [];
  for (const [, y, body] of strFromU8(files[name]).matchAll(/<row\b[^>]*?r="(\d+)"[^>]*>([\s\S]*?)<\/row>/g)) {
    const row: string[] = [];
    for (const [, attrs, cell] of body.matchAll(/<c\b([^>]*?)(?:\/>|>([\s\S]*?)<\/c>)/g)) {
      const at = [...(/r="([A-Z]+)/.exec(attrs)?.[1] ?? 'A')].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0) - 1;
      const value = plain(/<v>([^<]*)<\/v>/.exec(cell ?? '')?.[1] ?? '');
      while (row.length < at) row.push('');
      row[at] = /t="s"/.test(attrs) ? shared[Number(value)] ?? '' : /t="inlineStr"/.test(attrs) ? texts(cell ?? '') : value;
    }
    while (rows.length < Number(y) - 1 && rows.length < 100_000) rows.push([]);
    rows.push(row);
  }
  return rows;
}
export const tableHtml = (title: string, rows: Rows) => page(title, `<table>\n${rows.map((r, i) => `<tr>${r.map((c) => (i ? `<td>${xml(c)}</td>` : `<th>${xml(c)}</th>`)).join('')}</tr>`).join('\n')}\n</table>`);
export const tableMarkdown = (rows: Rows) => {
  const width = Math.max(1, ...rows.map((r) => r.length));
  const line = (r: string[]) => `| ${Array.from({ length: width }, (_, i) => (r[i] ?? '').replace(/\|/g, '\\|').replace(/\s*\n\s*/g, ' ')).join(' | ')} |`;
  return [line(rows[0] ?? []), `|${' --- |'.repeat(width)}`, ...rows.slice(1).map(line)].join('\n') + '\n';
};

export function convertText(name: string, bytes: Uint8Array, from: string, to: string): Uint8Array {
  const title = name.replace(/\.[^.]+$/, '');
  const text = () => decode(bytes);
  if (['csv', 'tsv', 'json', 'xlsx'].includes(from)) {
    const rows = from === 'xlsx' ? fromXlsx(bytes) : from === 'json' ? fromJson(text()) : fromCsv(text(), from === 'tsv' ? '\t' : undefined);
    if (to === 'xlsx') return toXlsx(rows);
    return strToU8(to === 'csv' ? toCsv(rows, ',') : to === 'tsv' ? toCsv(rows, '\t') : to === 'json' ? toJson(rows) : to === 'html' ? tableHtml(title, rows) : tableMarkdown(rows));
  }
  if (from === 'srt' || from === 'vtt') {
    const body = text().replace(/^\ufeff/, '').replace(/\r/g, '').trim();
    if (to === 'vtt') return strToU8('WEBVTT\n\n' + body.replace(/(\d\d:\d\d:\d\d),(\d{3})/g, '$1.$2') + '\n');
    const cues = body.split(/\n{2,}/).map((s) => s.split('\n')).flatMap((lines) => {
      const at = lines.findIndex((l) => l.includes('-->'));
      return at < 0 ? [] : [{ time: lines[at], text: lines.slice(at + 1).join('\n') }];
    });
    if (to === 'txt') return strToU8(cues.map((c) => c.text.replace(/<[^>]+>/g, '')).join('\n') + '\n');
    const long = (t: string) => (t.split(':').length < 3 ? '00:' + t : t).replace('.', ',');
    return strToU8(cues.map((c, i) => `${i + 1}\n${c.time.split('-->').map((t) => long(t.trim().split(/\s/)[0])).join(' --> ')}\n${c.text}\n`).join('\n'));
  }
  const blocks = from === 'docx' ? fromDocx(bytes) : from === 'md' ? fromMarkdown(text()) : from === 'html' ? fromHtml(text()) : fromText(text());
  if (to === 'docx') return toDocx(blocks);
  return strToU8(to === 'html' ? toHtml(title, blocks) : to === 'md' ? toMarkdown(blocks.filter((b) => b.text.trim())) : toText(blocks));
}
