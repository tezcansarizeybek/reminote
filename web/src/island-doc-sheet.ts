// Tables: CSV, TSV, JSON and Excel workbooks.
import { strToU8, zipSync, type Zippable } from 'fflate';
import { DocumentError, damaged, decode, escape, grid, plain, plainText, unpack, within, type Block, type Cell, type Table } from './island-doc-model.ts';
import { child, nodes, parse } from './island-doc-xml.ts';

export type Value = string | number | boolean;
export type Rows = Value[][];
export type Join = { y: number; x: number; rows: number; cols: number };
/** `shown` is how the file writes its cells, for people to read. */
export type Sheet = { name: string; rows: Rows; shown?: string[][]; joins?: Join[] };

const widest = (rows: Value[][]) => rows.reduce((n, r) => Math.max(n, r.length), 0);

/** Languages that write 1,5 use semicolons between the cells, and so does Excel there. */
export const decimalComma = (locale?: string) => { try { return (1.5).toLocaleString(locale).includes(','); } catch { return false; } };

function split(text: string, sep: string, limit = Infinity): string[][] {
  const rows: string[][] = [];
  let row: string[] = [], cell = '', opened = -1, literal = false;
  for (let i = 0; i <= text.length; i++) {
    if (i === text.length) {
      if (opened < 0) break;
      // The quote never ends, so it was only a sign.
      i = opened; opened = -1; literal = true; cell = '"';
      continue;
    }
    const c = text[i];
    if (opened >= 0) {
      if (c === '\r') { if (text[i + 1] !== '\n') cell += '\n'; } else if (c !== '"') cell += c;
      else if (text[i + 1] === '"') { cell += '"'; i++; } else opened = -1;
    } else if (c === '"' && !cell && !literal) opened = i;
    else if (c === sep) { row.push(cell); cell = ''; }
    else if (c === '\n' || c === '\r') {
      if (c === '\r' && text[i + 1] === '\n') i++;
      rows.push([...row, cell]); row = []; cell = '';
      if (rows.length >= limit) return rows;
    } else cell += c;
  }
  if (cell || row.length) rows.push([...row, cell]);
  return rows;
}
/** The separator that cuts the first rows into the same number of cells. */
function separator(text: string): string {
  const score = (sep: string) => {
    const widths = split(text.slice(0, 200_000), sep, 60).filter((r) => r.length > 1 || r[0]).map((r) => r.length), counts = new Map<number, number>();
    for (const w of widths) if (w > 1) counts.set(w, (counts.get(w) ?? 0) + 1);
    return Math.max(0, ...counts.values()) / (widths.length || 1);
  };
  // As good as each other: 1,5;2,5 is two numbers, not three.
  const order = /\d,\d/.test(text.slice(0, 20_000)) ? [';', '\t', ',', '|'] : [',', ';', '\t', '|'];
  const scores = order.map(score), best = Math.max(...scores);
  return best ? order[scores.indexOf(best)] : ',';
}
export function fromCsv(text: string, sep?: string): { rows: string[][]; sep: string } {
  text = text.replace(/^\ufeff/, '');
  const named = /^sep=(.)\r?\n/i.exec(text);
  if (named) { text = text.slice(named[0].length); sep = named[1]; }
  sep ??= separator(text);
  const rows = split(text, sep);
  while (rows.length && rows.at(-1)!.every((c) => !c)) rows.pop();
  if (!rows.length) throw new DocumentError('Dosya boş.', 'The file is empty.');
  return { rows, sep };
}
const exact = (c: string) => /^-?(0|[1-9]\d*)(\.\d+)?$/.test(c) && c.replace(/\D/g, '').length <= 15;
/** Whether a table without semicolons still writes 1,5: some cell shows it and none says 1.5. */
export const commas = (rows: string[][]) => rows.some((r) => r.some((c) => /^-?[\d.]*\d,(\d{1,2}|\d{4,})$/.test(c))) && !rows.some((r) => r.some((c) => /^-?[\d,]*\d\.(\d{1,2}|\d{4,})$/.test(c)));
/** Text cells as numbers where no digit is lost. A column with codes such as 007 stays text. */
export function typed(rows: string[][], comma = false): Rows {
  const codes = new Set<number>();
  for (const r of rows) r.forEach((c, x) => { if (/^[+0]\d+$/.test(c) || (/^\d{16,}$/.test(c))) codes.add(x); });
  const point = comma && rows.some((r) => r.some((c) => /^-?\d+\.(\d{1,2}|\d{4,})$/.test(c)));
  return rows.map((r) => r.map((c, x) => {
    if (codes.has(x)) return c;
    if (comma && /^-?(\d{1,3}(\.\d{3})+|\d+),\d+$/.test(c)) return Number(c.replace(/\./g, '').replace(',', '.'));
    // 1.234 is a thousand to some and one and a bit to others.
    return exact(c) && !(comma && !point && /^-?\d{1,3}\.\d{3}$/.test(c)) ? Number(c) : c;
  }));
}
const show = (v: Value | undefined) => (v === undefined ? '' : typeof v === 'boolean' ? (v ? 'TRUE' : 'FALSE') : String(v));
export function toCsv(rows: Rows, sep: string, comma = false): string {
  const cell = (v: Value) => { const c = comma && typeof v === 'number' ? show(v).replace('.', ',') : show(v); return /["\r\n]/.test(c) || c.includes(sep) || /^\s|\s$/.test(c) ? `"${c.replace(/"/g, '""')}"` : c; };
  const width = widest(rows);
  return '\ufeff' + rows.map((r) => Array.from({ length: width }, (_, i) => cell(r[i] ?? '')).join(sep)).join('\r\n') + '\r\n';
}

function table(data: unknown): Rows {
  const list = Array.isArray(data) ? data : [data];
  const value = (v: unknown): Value => (v == null ? '' : typeof v === 'object' ? JSON.stringify(v) : typeof v === 'number' || typeof v === 'boolean' ? v : String(v));
  if (list.length && list.every((r) => Array.isArray(r))) return (list as unknown[][]).map((r) => r.map(value));
  const objects = list.map((r) => (r && typeof r === 'object' && !Array.isArray(r) ? r : { value: r }) as Record<string, unknown>), keys = [...new Set(objects.flatMap((o) => Object.keys(o)))];
  return [keys, ...objects.map((o) => keys.map((k) => value(o[k])))];
}
export function fromJson(text: string): Sheet[] {
  // Long ids would lose their last digits as numbers.
  const keep = ((_: string, v: unknown, c?: { source?: string }) => (typeof v === 'number' && Number.isInteger(v) && !Number.isSafeInteger(v) && c?.source ? c.source : v)) as (key: string, v: unknown) => unknown;
  const read = (s: string) => JSON.parse(s, keep) as unknown;
  text = text.replace(/^\ufeff/, '').trim();
  let data: unknown;
  try { data = read(text); } catch (e) {
    // One object on each line is common too.
    try { data = text.split(/\r?\n/).filter((l) => l.trim()).map(read); } catch { throw new DocumentError('JSON okunamadı: ' + (e as Error).message, 'The JSON cannot be read: ' + (e as Error).message); }
  }
  const parts = data && typeof data === 'object' && !Array.isArray(data) ? Object.entries(data) : [];
  if (parts.length && parts.every(([, v]) => Array.isArray(v) && v.length && v.every((r) => r && typeof r === 'object'))) return parts.map(([name, v]) => ({ name, rows: table(v) }));
  return [{ name: '', rows: table(data) }];
}
/** Written by hand, because an object would move a column named 2026 to the front. */
function objects([head = [], ...rows]: Rows, indent: string): string {
  const width = Math.max(head.length, widest(rows)), keys: string[] = [], used = new Set<string>();
  for (let i = 0; i < width; i++) {
    const name = show(head[i]).trim() || String(i + 1);
    let key = name;
    for (let n = 2; used.has(key); n++) key = `${name}_${n}`;
    used.add(key); keys.push(key);
  }
  const list = rows.filter((r) => r.some((c) => c !== '')).map((r) => `${indent}  {\n${keys.map((k, i) => `${indent}    ${JSON.stringify(k)}: ${JSON.stringify(r[i] ?? '')}`).join(',\n')}\n${indent}  }`);
  return list.length ? `[\n${list.join(',\n')}\n${indent}]` : '[]';
}
/** One table is a list, several are an object with the names of the sheets. */
export const toJson = (sheets: Sheet[]) => (sheets.length === 1 ? objects(sheets[0].rows, '') : `{\n${sheets.map((s) => `  ${JSON.stringify(s.name)}: ${objects(s.rows, '  ')}`).join(',\n')}\n}`) + '\n';

// Excel.
const HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n', MAIN = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main', OFFICE = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships', PACKAGE = 'http://schemas.openxmlformats.org/package/2006';
const letters = (n: number): string => (n < 0 ? '' : letters(Math.floor(n / 26) - 1) + String.fromCharCode(65 + (n % 26)));
const DAY = 86_400_000, EPOCH = Date.UTC(1899, 11, 30);
/** The day number of 2026-12-25 or 25.12.2026, with a time or without. */
function serial(s: string): { value: number; style: number } | undefined {
  const iso = /^(\d{4})-(\d\d)-(\d\d)(?:[T ](\d\d):(\d\d)(?::(\d\d))?)?$/.exec(s), local = iso ? null : /^(\d{1,2})\.(\d{1,2})\.(\d{4})$/.exec(s);
  const [y, m, d] = (iso ? [iso[1], iso[2], iso[3]] : local ? [local[3], local[2], local[1]] : []).map(Number);
  if (!y || y < 1901) return;
  const day = Date.UTC(y, m - 1, d), at = new Date(day);
  if (at.getUTCMonth() !== m - 1 || at.getUTCDate() !== d) return;
  const [h, min, sec] = [iso?.[4], iso?.[5], iso?.[6]].map((v) => Number(v ?? 0));
  if (h > 23 || min > 59 || sec > 59) return;
  return { value: (day - EPOCH) / DAY + (h * 3600 + min * 60 + sec) / 86400, style: iso ? (iso[4] ? 3 : 2) : 4 };
}
export function toXlsx(sheets: Sheet[]): Uint8Array {
  const used = new Set<string>(), type = 'application/vnd.openxmlformats-officedocument.spreadsheetml', files: Zippable = {};
  const names = sheets.map((s, i) => {
    // Excel refuses these signs, more than 31 letters and the same name twice.
    const base = s.name.replace(/[[\]:*?/\\\u0000-\u001f]/g, ' ').replace(/^'+|'+$/g, '').trim().slice(0, 31) || `Sheet${i + 1}`;
    let name = base;
    for (let n = 2; used.has(name.toLowerCase()); n++) name = base.slice(0, 27) + ` (${n})`;
    used.add(name.toLowerCase());
    return name;
  });
  sheets.forEach(({ rows }, i) => {
    const width = widest(rows);
    if (rows.length > 1_048_576 || width > 16_384) throw new DocumentError('Tablo Excel için çok büyük.', 'The table is too large for Excel.');
    const sizes = Array.from({ length: width }, (_, x) => Math.min(60, Math.max(8, ...rows.slice(0, 500).map((r) => show(r[x]).split('\n').reduce((n, l) => Math.max(n, l.length), 0) + 2))));
    const cell = (v: Value, x: number, y: number) => {
      const at = `r="${letters(x)}${y + 1}"`, bold = y ? '' : ' s="1"';
      if (v === '') return '';
      if (typeof v === 'number') return `<c ${at}${bold}><v>${v}</v></c>`;
      if (typeof v === 'boolean') return `<c ${at}${bold} t="b"><v>${v ? 1 : 0}</v></c>`;
      const date = y ? serial(v) : undefined;
      if (date) return `<c ${at} s="${date.style}"><v>${date.value}</v></c>`;
      if (v.length > 32_767) throw new DocumentError(`${letters(x)}${y + 1} hücresi Excel için çok uzun.`, `Cell ${letters(x)}${y + 1} is too long for Excel.`);
      const s = v.replace(/\r\n?/g, '\n');
      return `<c ${at}${bold || (s.includes('\n') ? ' s="5"' : '')} t="inlineStr"><is><t xml:space="preserve">${escape(s).replace(/_(?=x[\da-f]{4}_)/gi, '_x005F_')}</t></is></c>`;
    };
    files[`xl/worksheets/sheet${i + 1}.xml`] = strToU8(`${HEAD}<worksheet xmlns="${MAIN}"><sheetViews><sheetView workbookViewId="0"${i ? '' : ' tabSelected="1"'}>${rows.length > 1 ? '<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>' : ''}</sheetView></sheetViews>${width ? `<cols>${sizes.map((w, x) => `<col min="${x + 1}" max="${x + 1}" width="${w}" customWidth="1"/>`).join('')}</cols>` : ''}<sheetData>${rows.map((r, y) => `<row r="${y + 1}">${r.map((c, x) => cell(c, x, y)).join('')}</row>`).join('')}</sheetData></worksheet>`);
  });
  const each = (f: (name: string, n: number) => string) => names.map((n, i) => f(n, i + 1)).join('');
  return zipSync({
    '[Content_Types].xml': strToU8(`${HEAD}<Types xmlns="${PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="${type}.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="${type}.styles+xml"/>${each((_, n) => `<Override PartName="/xl/worksheets/sheet${n}.xml" ContentType="${type}.worksheet+xml"/>`)}</Types>`),
    '_rels/.rels': strToU8(`${HEAD}<Relationships xmlns="${PACKAGE}/relationships"><Relationship Id="rId1" Type="${OFFICE}/officeDocument" Target="xl/workbook.xml"/></Relationships>`),
    'xl/workbook.xml': strToU8(`${HEAD}<workbook xmlns="${MAIN}" xmlns:r="${OFFICE}"><bookViews><workbookView/></bookViews><sheets>${each((name, n) => `<sheet name="${escape(name)}" sheetId="${n}" r:id="rId${n}"/>`)}</sheets></workbook>`),
    'xl/_rels/workbook.xml.rels': strToU8(`${HEAD}<Relationships xmlns="${PACKAGE}/relationships">${each((_, n) => `<Relationship Id="rId${n}" Type="${OFFICE}/worksheet" Target="worksheets/sheet${n}.xml"/>`)}<Relationship Id="rId${names.length + 1}" Type="${OFFICE}/styles" Target="styles.xml"/></Relationships>`),
    'xl/styles.xml': strToU8(`${HEAD}<styleSheet xmlns="${MAIN}"><numFmts count="3"><numFmt numFmtId="164" formatCode="yyyy\\-mm\\-dd"/><numFmt numFmtId="165" formatCode="yyyy\\-mm\\-dd\\ hh:mm:ss"/><numFmt numFmtId="166" formatCode="dd\\.mm\\.yyyy"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/><family val="2"/></font><font><b/><sz val="11"/><name val="Calibri"/><family val="2"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="6"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/>${[164, 165, 166].map((id) => `<xf numFmtId="${id}" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>`).join('')}<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>`),
    ...files,
  });
}

/** Whether a number format shows a date, a time or both. */
function dated(id: number, code?: string): '' | 'date' | 'time' | 'both' {
  if (!code) return id >= 14 && id <= 17 || id >= 27 && id <= 31 || id >= 50 && id <= 58 ? 'date' : id >= 18 && id <= 21 || id >= 32 && id <= 35 || id >= 45 && id <= 47 ? 'time' : id === 22 ? 'both' : '';
  const s = code.split(';')[0].replace(/"[^"]*"|\\.|_.|\*.|\[(?!h+\]|m+\]|s+\])[^\]]*\]/gi, '').toLowerCase();
  if (/general|[#0?]/.test(s.replace(/s\.0+/g, 's'))) return '';
  const day = /[yd]|mmm/.test(s) || (/m/.test(s) && !/[hs]/.test(s)), time = /[hs]/.test(s);
  return day && time ? 'both' : day ? 'date' : time ? 'time' : '';
}
function moment(n: number, kind: string, base: number): string {
  const at = new Date(base + Math.round(n * 86400) * 1000);
  if (Number.isNaN(at.getTime()) || n < 0) return String(n);
  const iso = at.toISOString(), time = iso.slice(11, 19).replace(/:00$/, '');
  if (kind === 'time') return n < 1 ? time : `${Math.floor(n * 24 + 1e-9)}${iso.slice(13, 19)}`.replace(/(:\d\d):00$/, '$1');
  return kind === 'date' && n % 1 === 0 ? iso.slice(0, 10) : `${iso.slice(0, 10)} ${time}`;
}
const builtin: Record<number, string> = { 1: '0', 2: '0.00', 3: '#,##0', 4: '#,##0.00', 9: '0%', 10: '0.00%', 37: '#,##0', 38: '#,##0', 39: '#,##0.00', 40: '#,##0.00', 41: '#,##0', 42: '#,##0', 43: '#,##0.00', 44: '#,##0.00' };
const numbers = new Map<string, Intl.NumberFormat>();
function local(n: number, locale: string | undefined, options: Intl.NumberFormatOptions): string {
  const key = JSON.stringify([locale, options]);
  let format = numbers.get(key);
  if (!format) numbers.set(key, format = new Intl.NumberFormat(locale, options));
  return format.format(n);
}
/** A number the way its format shows it: decimals, thousands, percent and the text around it. */
function formatted(n: number, code = '', locale?: string): string {
  const s = code.split(';')[0].replace(/\[\$([^\]-]*)[^\]]*\]/g, '"$1"').replace(/\[[^\]]*\]|_.|\*./g, '');
  const m = /^((?:"[^"]*"|\\.|[^#0?"\\])*)([#0?][#0?,]*)(\.[#0?]+)?((?:"[^"]*"|\\.|[^#0?"\\])*)$/.exec(s);
  if (!m || /[e/@]/i.test((m[1] + m[4]).replace(/"[^"]*"/g, ''))) return local(n, locale, { useGrouping: false, maximumFractionDigits: 10 });
  const text = (t: string) => t.replace(/"([^"]*)"|\\(.)/g, '$1$2'), digits = (m[3] ?? '.').slice(1);
  const value = (/%/.test(m[4] + m[1]) ? n * 100 : n) / 1000 ** (/,+$/.exec(m[2])?.[0].length ?? 0);
  return text(m[1]) + local(value, locale, { useGrouping: /,[#0?]/.test(m[2]), minimumIntegerDigits: Math.max(1, Math.min(21, m[2].replace(/[^0]/g, '').length)), minimumFractionDigits: Math.min(20, digits.replace(/[^0]/g, '').length), maximumFractionDigits: Math.min(20, digits.length) }) + text(m[4]);
}
/** The visible sheets that hold something, in their order. Formulas give the value they had when the file was saved. */
export function fromXlsx(bytes: Uint8Array, locale?: string): Sheet[] {
  const files = unpack(bytes, (n) => /\.(xml|rels)$/i.test(n) && !/\/(drawings|charts|theme|media|pivot\w*)\//.test(n));
  // Some programs write every tag with a prefix.
  const text = (name: string) => { const s = files[name] ? decode(files[name]) : ''; return /<\w+:(workbook|worksheet|sst|styleSheet)\b/.test(s.slice(0, 2000)) ? s.replace(/<(\/?)\w+:/g, '<$1') : s; };
  const rels = (part: string) => { const at = part.lastIndexOf('/'), folder = part.slice(0, Math.max(0, at)), name = `${folder && folder + '/'}_rels/${part.slice(at + 1)}.rels`; return files[name] ? nodes(parse(text(name))).map((r) => ({ id: r.attrs.Id, type: r.attrs.Type ?? '', target: within(folder, r.attrs.Target ?? '') })) : []; };
  const main = rels('').find((r) => r.type.endsWith('/officeDocument'))?.target ?? 'xl/workbook.xml';
  if (!files[main]) throw damaged();
  const book = parse(text(main)), parts = rels(main), part = (type: string) => text(parts.find((r) => r.type.endsWith('/' + type))?.target ?? '');
  if (book.name !== 'workbook') throw damaged();
  const letter = (s: string) => plain(s).replace(/_x([\da-f]{4})_/gi, (_, h) => { const c = String.fromCharCode(parseInt(h, 16)); return c === '\r' ? '' : c; }).replace(/\r\n?/g, '\n');
  const words = (s: string) => letter([...s.replace(/<rPh\b[\s\S]*?<\/rPh>/g, '').matchAll(/<t(?:\s[^>]*)?>([^<]*)<\/t>/g)].map((m) => m[1]).join(''));
  const shared = [...part('sharedStrings').matchAll(/<si\s*\/>|<si>([\s\S]*?)<\/si>/g)].map((m) => words(m[1] ?? ''));
  const look = part('styles') ? parse(part('styles')) : undefined, codes = new Map(nodes(child(look, 'numFmts'), 'numFmt').map((n) => [n.attrs.numFmtId, n.attrs.formatCode]));
  const formats = nodes(child(look, 'cellXfs'), 'xf').map((x) => ({ date: dated(Number(x.attrs.numFmtId), codes.get(x.attrs.numFmtId)), code: codes.get(x.attrs.numFmtId) ?? builtin[Number(x.attrs.numFmtId)] }));
  const base = ['1', 'true'].includes(child(book, 'workbookPr')?.attrs.date1904 ?? '') ? Date.UTC(1904, 0, 1) : EPOCH;
  const column = (s: string) => [...s].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0) - 1;

  const days = locale ? new Intl.DateTimeFormat(locale, { year: 'numeric', month: '2-digit', day: '2-digit', timeZone: 'UTC' }) : undefined;
  function read(xml: string): Omit<Sheet, 'name'> {
    const rows: Rows = [], shown: string[][] = [];
    let y = -1;
    for (const [, attrs, body = ''] of xml.matchAll(/<row\b([^>]*?)(?:\/>|>([\s\S]*?)<\/row>)/g)) {
      y = Number(/\br="(\d+)"/.exec(attrs)?.[1] ?? y + 2) - 1;
      const row: Value[] = [], texts: string[] = [];
      let x = -1;
      for (const [, a, cell = ''] of body.matchAll(/<c\b([^>]*?)(?:\/>|>([\s\S]*?)<\/c>)/g)) {
        const at = /\br="([A-Z]+)\d*"/.exec(a)?.[1], kind = /\bt="(\w+)"/.exec(a)?.[1], raw = /<v(?:\s[^>]*)?>([^<]*)<\/v>/.exec(cell)?.[1] ?? '';
        x = at ? column(at) : x + 1;
        let v: Value = kind === 's' ? shared[Number(raw)] ?? '' : kind === 'inlineStr' ? words(cell) : kind === 'str' || kind === 'e' ? letter(raw) : kind === 'd' ? raw.replace('T', ' ').replace(/ 00:00:00(\.0+)?Z?$/, '') : kind === 'b' ? (raw ? raw === '1' : '') : raw;
        if (!kind || kind === 'n') {
          const n = Number(raw), format = formats[Number(/\bs="(\d+)"/.exec(a)?.[1] ?? 0)];
          // Excel keeps 0.1 + 0.2 as it is but shows 15 digits.
          if (raw && Number.isFinite(n)) {
            v = format?.date ? moment(n, format.date, base) : Number(n.toPrecision(15));
            if (days && x >= 0) texts[x] = typeof v === 'number' ? formatted(v, format?.code, locale) : v.replace(/^\d{4}-\d\d-\d\d/, (d) => days.format(new Date(d)));
          }
        }
        if (v === '' || x < 0 || x > 16_383) continue;
        while (row.length < x) row.push('');
        row[x] = v;
      }
      if (!row.length) continue;
      // A stray cell far below would otherwise bring a million empty rows.
      for (let gap = Math.min(y - rows.length, 1000); gap > 0; gap--) { rows.push([]); shown.push([]); }
      rows.push(row);
      shown.push(texts);
    }
    const joins = [...xml.matchAll(/<mergeCell\b[^>]*?ref="([A-Z]+)(\d+):([A-Z]+)(\d+)"/g)].map(([, a, b, c, d]) => ({ x: column(a), y: Number(b) - 1, cols: column(c) - column(a) + 1, rows: Number(d) - Number(b) + 1 }));
    return { rows, joins, shown };
  }
  const list = nodes(child(book, 'sheets'), 'sheet'), seen = list.filter((s) => !/hidden/i.test(s.attrs.state ?? ''));
  const sheets = (seen.length ? seen : list).flatMap((s): Sheet[] => {
    const target = parts.find((r) => r.id === s.attrs.id);
    return target?.type.endsWith('/worksheet') ? [{ name: s.attrs.name ?? '', ...read(text(target.target)) }] : [];
  });
  const filled = sheets.filter((s) => s.rows.length);
  if (!filled.length) throw sheets.length ? new DocumentError('Çalışma kitabı boş.', 'The workbook is empty.') : damaged();
  return filled;
}

/** Sheets as parts of a document. Numbers stand on the right. */
export const toBlocks = (sheets: Sheet[], pages = false): Block[] => sheets.flatMap((s, i): Block[] => {
  const width = Math.max(1, widest(s.rows)), joined = new Map((s.joins ?? []).filter((j) => j.rows * j.cols < 10_000).map((j) => [`${j.y} ${j.x}`, j])), hidden = new Set<string>();
  for (const j of joined.values()) for (let y = 0; y < j.rows; y++) for (let x = 0; x < j.cols; x++) if (x || y) hidden.add(`${j.y + y} ${j.x + x}`);
  const table: Table = {
    type: 'table', head: s.rows.length > 1,
    rows: s.rows.map((r, y) => Array.from({ length: width }, (_, x): Cell | undefined => {
      if (hidden.has(`${y} ${x}`)) return;
      const j = joined.get(`${y} ${x}`), v = r[x] ?? '', cols = j && Math.min(j.cols, width - x), rows = j && Math.min(j.rows, s.rows.length - y);
      return { runs: v === '' ? [] : [{ text: s.shown?.[y]?.[x] ?? show(v) }], align: typeof v === 'number' || (!y && typeof s.rows[1]?.[x] === 'number') ? 'right' : undefined, cols: cols && cols > 1 ? cols : undefined, rows: rows && rows > 1 ? rows : undefined };
    }).filter((c) => c !== undefined)),
  };
  const before: Block[] = i && pages ? [{ type: 'break' }] : [], title: Block[] = sheets.length > 1 ? [{ type: 'heading', level: 2, runs: [{ text: s.name }] }] : [];
  return [...before, ...title, table];
});
/** The tables of a document as sheets, named by the heading before them. */
export function fromBlocks(blocks: Block[]): Sheet[] {
  const out: Sheet[] = [];
  let name = '';
  for (const b of blocks) {
    if (b.type === 'heading') name = plainText(b.runs);
    else if (b.type === 'table') out.push({ name, rows: typed(grid(b).map((r) => r.map((c) => (c ? plainText(c.runs) : '')))) });
  }
  if (!out.length) throw new DocumentError('Belgede tablo yok.', 'The document has no table.');
  return out;
}
