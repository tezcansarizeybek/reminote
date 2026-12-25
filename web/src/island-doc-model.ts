// What the File Island turns every document into on its way to another format. No DOM in the island-doc files, so that they can be tested.
import { unzipSync } from 'fflate';

export type Align = 'center' | 'right' | 'justify';
export type Image = { src: string; alt: string; width?: number; height?: number };
export type Format = { bold?: boolean; italic?: boolean; underline?: boolean; strike?: boolean; sub?: boolean; sup?: boolean; code?: boolean; link?: string };
/** A line break is a \n in the text. A picture has no text. */
export type Run = Format & { text: string; image?: Image };
export type Cell = { runs: Run[]; cols?: number; rows?: number; align?: Align };
export type Item = { blocks: Block[]; done?: boolean };
export type List = { type: 'list'; ordered: boolean; start: number; items: Item[] };
export type Table = { type: 'table'; rows: Cell[][]; head: boolean };
export type Block =
  | { type: 'paragraph'; runs: Run[]; align?: Align }
  | { type: 'heading'; level: number; runs: Run[]; align?: Align }
  | { type: 'code'; text: string }
  | { type: 'quote'; blocks: Block[] }
  | { type: 'rule' } | { type: 'break' }
  | List | Table;
/** A list item as Word and RTF keep it: a paragraph that knows its depth and number. With `more` it belongs to the item before. */
export type Flat = Item & { type: 'item'; depth: number; ordered: boolean; number: number; more?: boolean };

export class DocumentError extends Error {
  tr: string;
  constructor(tr: string, en: string) { super(en); this.tr = tr; }
}
export const damaged = () => new DocumentError('Dosya bozuk ya da uzantısının söylediği türden değil.', 'The file is damaged, or not of the type its name says.');

/** Text for XML and HTML, without the characters neither may hold. */
export const escape = (s: string) => s.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\ufffe\uffff]|\p{Cs}/gu, '')
  .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

const names: Record<string, string> = {
  lt: '<', gt: '>', quot: '"', apos: "'", amp: '&', Gbreve: 'Ğ', gbreve: 'ğ', Scedil: 'Ş', scedil: 'ş', Idot: 'İ', inodot: 'ı', imath: 'ı',
  OElig: 'Œ', oelig: 'œ', Scaron: 'Š', scaron: 'š', Yuml: 'Ÿ', fnof: 'ƒ', circ: 'ˆ', tilde: '˜', ensp: '\u2002', emsp: '\u2003', thinsp: '\u2009', zwnj: '\u200c', zwj: '\u200d', lrm: '\u200e', rlm: '\u200f',
  ndash: '–', mdash: '—', lsquo: '‘', rsquo: '’', sbquo: '‚', ldquo: '“', rdquo: '”', bdquo: '„', dagger: '†', Dagger: '‡', bull: '•', hellip: '…', permil: '‰', prime: '′', Prime: '″', lsaquo: '‹', rsaquo: '›', euro: '€', trade: '™',
  larr: '←', uarr: '↑', rarr: '→', darr: '↓', harr: '↔', rArr: '⇒', hArr: '⇔', minus: '−', infin: '∞', asymp: '≈', ne: '≠', le: '≤', ge: '≥', sum: '∑', radic: '√', check: '✓', hearts: '♥', star: '☆', starf: '★', alpha: 'α', beta: 'β', gamma: 'γ', delta: 'δ', Delta: 'Δ', lambda: 'λ', mu: 'μ', pi: 'π', sigma: 'σ', Sigma: 'Σ', omega: 'ω', Omega: 'Ω',
};
'nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml'
  .split(' ').forEach((n, i) => { names[n] = String.fromCharCode(160 + i); });
const windows = '€\x81‚ƒ„…†‡ˆ‰Š‹Œ\x8dŽ\x8f\x90‘’“”•–—˜™š›œ\x9džŸ';
/** Character references as HTML reads them: 0x80–0x9F are Windows characters, and nothing invalid gets through. */
export const plain = (s: string) => (s.includes('&') ? s.replace(/&(?:#x([\da-f]+)|#(\d+)|([a-z][a-z\d]*));/gi, (all, hex, dec, name) => {
  if (name) return Object.hasOwn(names, name) ? names[name] : all;
  const n = parseInt(hex ?? dec, hex ? 16 : 10);
  return n >= 128 && n < 160 ? windows[n - 128] : !n || n > 0x10ffff || (n >= 0xd800 && n < 0xe000) ? '\ufffd' : String.fromCodePoint(n);
}) : s);

// What Windows programs use for text without Unicode, by the language of the computer.
const ansi: Record<string, string> = { ru: 'windows-1251', uk: 'windows-1251', bg: 'windows-1251', ar: 'windows-1256', ur: 'windows-1256', fa: 'windows-1256', el: 'windows-1253', he: 'windows-1255', pl: 'windows-1250', cs: 'windows-1250', hu: 'windows-1250', ja: 'shift_jis', zh: 'gb18030', ko: 'euc-kr' };
const language = () => globalThis.navigator?.language ?? 'tr';

/** Text files are UTF-8, UTF-16 or, when older, in the Windows code page of the language. */
export function decode(bytes: Uint8Array, legacy = ansi[language().slice(0, 2)] ?? 'windows-1254'): string {
  if (bytes[0] === 255 && bytes[1] === 254) return new TextDecoder('utf-16le').decode(bytes);
  if (bytes[0] === 254 && bytes[1] === 255) return new TextDecoder('utf-16be').decode(bytes);
  // Without a byte order mark the zero bytes tell (after Nashi, LegacyTextCodec).
  if (bytes.length >= 4 && bytes.length % 2 === 0) {
    const count = Math.min(bytes.length, 65536);
    let even = 0, odd = 0;
    for (let i = 0; i < count; i += 2) { if (!bytes[i]) even++; if (!bytes[i + 1]) odd++; }
    if (odd * 6 >= count && odd > even * 2) return new TextDecoder('utf-16le').decode(bytes);
    if (even * 6 >= count && even > odd * 2) return new TextDecoder('utf-16be').decode(bytes);
  }
  try { return new TextDecoder('utf-8', { fatal: true }).decode(bytes); } catch { return new TextDecoder(legacy).decode(bytes); }
}
/** The text of a file that has to be text. */
export function textOf(bytes: Uint8Array): string {
  const text = decode(bytes);
  if (text.includes('\0')) throw damaged();
  return text;
}

const MAX_UNPACKED = 400 * 1024 * 1024;
/** The wanted parts of a zip based document. */
export function unpack(bytes: Uint8Array, wanted: (name: string) => boolean): Record<string, Uint8Array> {
  if (bytes[0] === 0xd0 && bytes[1] === 0xcf) throw new DocumentError('Belge parolayla korunuyor ya da eski bir Office biçiminde.', 'The document has a password, or is in an older Office format.');
  let size = 0;
  try {
    return unzipSync(bytes, { filter: (f) => wanted(f.name) && (size += f.originalSize) < MAX_UNPACKED });
  } catch { throw damaged(); }
}
/** Resolves a target inside a package against the folder of the part that names it. */
export function within(folder: string, target: string): string {
  const out: string[] = [];
  for (const p of (target.startsWith('/') ? target : folder + '/' + target).split('/')) if (p === '..') out.pop(); else if (p && p !== '.') out.push(p);
  return out.join('/');
}

export function base64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
const types: Record<string, string> = { png: 'png', jpg: 'jpeg', jpeg: 'jpeg', jfif: 'jpeg', gif: 'gif', bmp: 'bmp', webp: 'webp', svg: 'svg+xml' };
/** A picture as a data URL, if every browser can show its type. */
export function pictureUrl(name: string, bytes?: Uint8Array): string | undefined {
  const type = types[/\.(\w+)$/.exec(name)?.[1].toLowerCase() ?? ''];
  return type && bytes ? `data:image/${type};base64,${base64(bytes)}` : undefined;
}
/** The bytes, type and size in pixels of a PNG, JPEG or GIF data URL. */
export function picture(src: string): { bytes: Uint8Array; type: 'png' | 'jpeg' | 'gif'; width: number; height: number } | undefined {
  const data = /^data:image\/[\w+.-]+;base64,([\s\S]+)$/i.exec(src)?.[1];
  if (!data) return;
  let b: Uint8Array;
  try { b = Uint8Array.from(atob(data), (c) => c.charCodeAt(0)); } catch { return; }
  const at = (i: number) => (b[i] << 8) | b[i + 1];
  if (b.length > 24 && at(0) === 0x8950) return { bytes: b, type: 'png', width: at(16) * 65536 + at(18), height: at(20) * 65536 + at(22) };
  if (b.length > 10 && at(0) === 0x4749) return { bytes: b, type: 'gif', width: b[6] | (b[7] << 8), height: b[8] | (b[9] << 8) };
  if (at(0) === 0xffd8) for (let i = 2; i + 9 < b.length && b[i] === 255; i += 2 + at(i + 2)) {
    if (b[i + 1] >= 0xc0 && b[i + 1] <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(b[i + 1])) return { bytes: b, type: 'jpeg', width: at(i + 7), height: at(i + 5) };
  }
}

/** A link that is safe to write into a document. */
export const safeLink = (href = '') => {
  const url = href.replace(/[\u0000-\u0020]+/g, (s, at) => (at && s === ' ' ? '%20' : ''));
  const scheme = /^([^/?#:]*):/.exec(url)?.[1].toLowerCase();
  return url && (!scheme || ['http', 'https', 'mailto', 'tel', 'ftp'].includes(scheme)) ? url : undefined;
};
export const absolute = (href?: string) => (href && /^(https?|mailto|tel|ftp):/i.test(href) ? href : undefined);

export const plainText = (runs: Run[]) => runs.map((r) => r.text).join('');
/** Without white space around it, and with runs of the same format joined. */
export function tidy(runs: Run[]): Run[] {
  const out: Run[] = [];
  const key = (r: Run) => JSON.stringify([r.bold, r.italic, r.underline, r.strike, r.sub, r.sup, r.code, r.link]);
  for (const r of runs) {
    const last = out.at(-1);
    if (!r.image && last && !last.image && key(last) === key(r)) last.text += r.text; else if (r.text || r.image) out.push({ ...r });
  }
  while (out.length && !out[0].image && !(out[0].text = out[0].text.trimStart())) out.shift();
  for (let last = out.at(-1); last && !last.image && !(last.text = last.text.trimEnd()); last = out.at(-1)) out.pop();
  return out;
}
/** Everything in the blocks as one paragraph, for table cells and headings. */
export function flat(blocks: Block[]): Run[] {
  const lines = blocks.flatMap((b): Run[][] => b.type === 'paragraph' || b.type === 'heading' ? [b.runs] : b.type === 'code' ? [[{ text: b.text, code: true }]] : b.type === 'quote' ? [flat(b.blocks)]
    : b.type === 'list' ? b.items.map((item, i) => [{ text: b.ordered ? `${b.start + i}. ` : '• ' }, ...flat(item.blocks)])
    : b.type === 'table' ? grid(b).map((row) => row.flatMap((c, i): Run[] => [...(i ? [{ text: '\t' }] : []), ...(c?.runs ?? [])])) : []);
  return lines.filter((l) => l.length).flatMap((l, i): Run[] => (i ? [{ text: '\n' }, ...l] : l));
}
/** Groups list items that follow each other into lists. */
export function nested(blocks: (Block | Flat)[]): Block[] {
  const out: Block[] = [], open: { depth: number; list: List }[] = [];
  for (const b of blocks) {
    if (b.type !== 'item') { open.length = 0; out.push(b); continue; }
    if (b.more) { (open.at(-1)?.list.items.at(-1)?.blocks ?? out).push(...b.blocks); continue; }
    // A box in front of an item is all these formats have for a task.
    const first = b.blocks[0], box = first?.type === 'paragraph' && first.runs[0] && /^([☐☑☒])\s+/.exec(first.runs[0].text);
    if (box) { b.done = box[1] !== '☐'; first.runs[0].text = first.runs[0].text.slice(box[0].length); }
    for (let top = open.at(-1); top && (top.depth > b.depth || (top.depth === b.depth && top.list.ordered !== b.ordered)); top = open.at(-1)) open.pop();
    if (!open.length || open.at(-1)!.depth < b.depth) {
      const list: List = { type: 'list', ordered: b.ordered, start: b.number, items: [] };
      (open.at(-1)?.list.items.at(-1)?.blocks ?? out).push(list);
      open.push({ depth: b.depth, list });
    }
    open.at(-1)!.list.items.push({ blocks: b.blocks, done: b.done });
  }
  return out;
}
/** Whether the first row is a head that is only marked by its bold letters, which it then loses. */
export function boldHead(rows: Cell[][]): boolean {
  const first = rows.length > 1 && rows[0].some((c) => c.runs.length) && rows[0].every((c) => c.runs.every((r) => r.bold || !r.text.trim()));
  if (first) for (const c of rows[0]) c.runs = c.runs.map((r) => ({ ...r, bold: undefined }));
  return first;
}
/** The cells by row and column. A joined cell stands in its first place, null in the others. */
export function grid(table: Table): (Cell | null)[][] {
  const out: (Cell | null)[][] = table.rows.map(() => []);
  table.rows.forEach((row, y) => {
    let x = 0;
    for (const cell of row) {
      while (out[y][x] !== undefined) x++;
      for (let dy = 0; dy < (cell.rows ?? 1) && out[y + dy]; dy++) for (let dx = 0; dx < (cell.cols ?? 1); dx++) out[y + dy][x + dx] = dy || dx ? null : cell;
    }
  });
  const width = out.reduce((n, r) => Math.max(n, r.length), 1);
  return out.map((r) => Array.from({ length: width }, (_, i) => r[i] ?? null));
}
/** Runs written with marks around the longest stretch that shares each of them. */
export type Mark = 'link' | 'bold' | 'italic' | 'underline' | 'strike' | 'sub' | 'sup';
export const marks: Mark[] = ['link', 'bold', 'italic', 'underline', 'strike', 'sub', 'sup'];
export function marked(runs: Run[], leaf: (r: Run) => string, around: (mark: Mark, inner: string, runs: Run[]) => string, order = marks): string {
  if (!order.length) return runs.map(leaf).join('');
  const [mark, ...rest] = order;
  let out = '';
  for (let i = 0, j; i < runs.length; i = j) {
    for (j = i + 1; j < runs.length && runs[j][mark] === runs[i][mark];) j++;
    const part = runs.slice(i, j), inner = marked(part, leaf, around, rest);
    out += part[0][mark] ? around(mark, inner, part) : inner;
  }
  return out;
}
