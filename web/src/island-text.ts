// Text, table and subtitle conversions of the File Island. No DOM here, so that they can be tested.
import { strToU8 } from 'fflate';
import { DocumentError, damaged, decode, plainText, textOf, type Block } from './island-doc-model.ts';
import { fromEpub } from './island-doc-epub.ts';
import { fromHtml, fromMarkdown, fromText, toHtml, toMarkdown, toText } from './island-doc-markup.ts';
import { printable, printableWeb } from './island-doc-print.ts';
import { fromRtf } from './island-doc-rtf.ts';
import { commas, decimalComma, fromBlocks, fromCsv, fromJson, fromXlsx, toBlocks, toCsv, toJson, toXlsx, typed, type Sheet } from './island-doc-sheet.ts';
import { convertSubtitle } from './island-doc-subtitle.ts';
import { fromDocx, toDocx } from './island-doc-word.ts';

export { DocumentError, decode };

const TABLES = ['csv', 'tsv', 'json', 'xlsx'];
const here = () => globalThis.navigator?.language;
const stem = (name: string) => name.replace(/\.[^.]+$/, '');
/** A web page may name its code page. */
function webText(bytes: Uint8Array): string {
  const named = /<meta[^>]+charset\s*=\s*["']?\s*([\w-]+)/i.exec(new TextDecoder('windows-1252').decode(bytes.subarray(0, 4096)))?.[1];
  try { return decode(bytes, named && !/^utf/i.test(named) ? new TextDecoder(named).encoding : undefined); } catch { return textOf(bytes); }
}
function document(bytes: Uint8Array, from: string): Block[] {
  // Word also saves RTF and HTML under other names.
  if (from !== 'txt' && from !== 'md' && decode(bytes.subarray(0, 5)) === '{\\rtf') from = 'rtf';
  switch (from) {
    case 'docx': return fromDocx(bytes);
    case 'rtf': return fromRtf(bytes);
    case 'epub': return fromEpub(bytes);
    case 'html': return fromHtml(webText(bytes));
    case 'md': return fromMarkdown(textOf(bytes));
    case 'txt': return fromText(textOf(bytes));
  }
  throw new DocumentError('Bu biçim bu dosyadan oluşturulamıyor.', 'This format cannot be made from the file.');
}
function sheets(bytes: Uint8Array, from: string, locale?: string): Sheet[] {
  if (from === 'xlsx') return fromXlsx(bytes, locale);
  if (from === 'json') return fromJson(textOf(bytes));
  const { rows, sep } = fromCsv(textOf(bytes), from === 'tsv' ? '\t' : undefined);
  return [{ name: '', shown: rows, rows: typed(rows, sep === ';' || (sep !== ',' && commas(rows))) }];
}
const delimited = (sheet: Sheet, to: string, locale?: string) => { const comma = to === 'csv' && decimalComma(locale); return strToU8(toCsv(sheet.rows, to === 'tsv' ? '\t' : comma ? ';' : ',', comma)); };

/** `locale` decides how a CSV file is written, because Excel reads 1,5;2,5 in Turkish and 1.5,2.5 in English, and how the numbers of a workbook look in a document. */
export function convertText(name: string, bytes: Uint8Array, from: string, to: string, locale = here()): Uint8Array {
  const title = stem(name);
  if (from === 'srt' || from === 'vtt') return strToU8(convertSubtitle(textOf(bytes), to));
  if (from === to && from === 'txt') return strToU8(textOf(bytes).replace(/\r\n?/g, '\n').trimEnd() + '\n');
  const table = TABLES.includes(from) ? sheets(bytes, from, TABLES.includes(to) ? undefined : locale) : undefined;
  if (TABLES.includes(to)) {
    const list = table ?? fromBlocks(document(bytes, from));
    // These hold one table, so it is the first sheet with something in it. `sheetFiles` gives them all.
    return to === 'xlsx' ? toXlsx(list) : to === 'json' ? strToU8(toJson(list)) : delimited(list[0], to, locale);
  }
  const blocks = table ? toBlocks(table) : document(bytes, from);
  if (!blocks.length) throw new DocumentError('Belgede metin yok.', 'The document has no text.');
  switch (to) {
    case 'docx': return toDocx(blocks, title);
    case 'html': return strToU8(toHtml(title, blocks));
    case 'md': return strToU8(toMarkdown(blocks));
    case 'txt': return strToU8(toText(blocks));
  }
  throw damaged();
}
/** Every sheet of a workbook as a CSV or TSV file of its own. */
export function sheetFiles(name: string, bytes: Uint8Array, to: 'csv' | 'tsv', locale = here()): { name: string; data: Uint8Array }[] {
  const list = fromXlsx(bytes), used = new Set<string>();
  return list.map((s) => {
    const base = stem(name) + (list.length > 1 ? '-' + s.name.replace(/[<>:"/\\|?*\u0000-\u001f]/g, ' ').trim() : '');
    let own = base;
    for (let n = 2; used.has(own.toLowerCase()); n++) own = `${base}-${n}`;
    used.add(own.toLowerCase());
    return { name: `${own}.${to}`, data: delimited(s, to, locale) };
  });
}
/** A page of HTML that needs nothing else, ready for print. */
export function printableHtml(name: string, bytes: Uint8Array, ext: string, locale = here()): string {
  const title = stem(name);
  if (ext === 'html') return printableWeb(title, webText(bytes));
  const blocks = TABLES.includes(ext) ? toBlocks(sheets(bytes, ext, locale), true) : document(bytes, ext);
  if (!blocks.length) throw new DocumentError('Belgede metin yok.', 'The document has no text.');
  // Text that lines up its columns with spaces needs letters of one width.
  const aligned = ext === 'txt' && blocks.flatMap((b) => ('runs' in b ? plainText(b.runs).split('\n') : [])).filter((l) => /\S(?: {3,}|\t)\S|[─│┌└+]--/.test(l)).length > 2;
  return printable(title, blocks, aligned);
}
