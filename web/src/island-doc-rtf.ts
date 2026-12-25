// RTF as Word, WordPad, TextEdit and LibreOffice write it.
import { base64, boldHead, damaged, nested, plainText, safeLink, tidy, type Align, type Block, type Cell, type Flat, type Format, type Run } from './island-doc-model.ts';

const skip = new Set('colortbl info pict generator themedata colorschememapping datastore latentstyles listtable listoverridetable rsidtbl xmlnstbl filetbl revtbl header headerl headerr headerf footer footerl footerr footerf nonshppict objdata objclass sn sv sp template author operator title bkmkstart bkmkend pgdsctbl passwordhash mmathPr do shpinst'.split(' '));
const signs: Record<string, string> = { tab: '\t', line: '\n', emdash: '—', endash: '–', bullet: '•', lquote: '‘', rquote: '’', ldblquote: '“', rdblquote: '”', emspace: '\u2003', enspace: '\u2002', '~': '\u00a0', _: '\u2011', nestcell: '\t', nestrow: '\n' };
const charsets: Record<number, string> = { 77: 'macintosh', 128: 'shift_jis', 129: 'euc-kr', 134: 'gbk', 136: 'big5', 161: 'windows-1253', 162: 'windows-1254', 163: 'windows-1258', 177: 'windows-1255', 178: 'windows-1256', 186: 'windows-1257', 204: 'windows-1251', 222: 'windows-874', 238: 'windows-1250' };
const pages: Record<number, string> = { 874: 'windows-874', 932: 'shift_jis', 936: 'gbk', 949: 'euc-kr', 950: 'big5', 10000: 'macintosh', 65001: 'utf-8' };

type State = { format: Format; hidden?: boolean; where: 'body' | 'skip' | 'fonts' | 'styles' | 'mark' | 'code' | 'picture' | 'note'; font: number; after: number; field?: { code: string } };

/** The right side of a cell, and whether it goes on from the one above. */
type Edge = { x: number; up: boolean };

export function fromRtf(bytes: Uint8Array): Block[] {
  let text = '';
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  text = text.replace(/^\s+/, '');
  if (!text.startsWith('{\\rtf')) throw damaged();
  const out: (Block | Flat)[] = [], fonts = new Map<number, string>(), headings = new Map<number, number>(), kinds = new Map<number, 'code' | 'quote'>(), mono = new Set<number>();
  let page = 'windows-1252', state: State = { format: {}, where: 'body', font: 0, after: 1 };
  const saved: State[] = [];
  let runs: Run[] = [], mark = '', style = 0, outline = -1, depth = 0, listed = false, align: Align | undefined, left = 0, first = 0;
  let row: Cell[] | undefined, rows: { cells: Cell[]; edges: Edge[] }[] = [], edges: Edge[] = [], up = false, inTable = false;
  const notes: string[] = [];
  let pending: number[] = [], hex = '', image: { type: string; width?: number; height?: number; data?: string } | undefined, omit = 0;
  let styleName = '', styleId = 0, styleOutline = -1;

  const write = (s: string) => {
    if (state.where === 'mark') mark += s;
    else if (state.where === 'note') notes[notes.length - 1] += s;
    else if (state.where === 'code') state.field!.code += s;
    else if (state.where === 'styles') styleName += s;
    else if (state.where === 'fonts') { if (/consolas|courier|mono/i.test(s)) mono.add(state.font); }
    else if (state.where === 'body' && !state.hidden) runs.push(mono.has(state.font) ? { ...state.format, text: s, code: true } : { ...state.format, text: s });
  };
  // Bytes are gathered first: in some code pages two make a letter.
  const settle = () => {
    if (!pending.length) return;
    let label = fonts.get(state.font) ?? page;
    try { new TextDecoder(label); } catch { label = 'windows-1252'; }
    write(new TextDecoder(label).decode(Uint8Array.from(pending)));
    pending = [];
  };
  const endTable = () => {
    if (!rows.length) return;
    // Cells that are joined sideways only show in where the others end.
    const all = [...new Set(rows.flatMap((r) => r.edges.map((e) => e.x)))].sort((a, b) => a - b).filter((x, i, list) => !i || x - list[i - 1] > 20);
    const at = (x: number) => all.reduce((best, e, i) => (Math.abs(e - x) < Math.abs(all[best] - x) ? i : best), 0), above = new Map<number, Cell>();
    const list = rows.map((r) => {
      if (r.edges.length !== r.cells.length) return r.cells;
      let from = 0;
      return r.cells.filter((c, i) => {
        const start = from, cols = Math.max(1, at(r.edges[i].x) + 1 - from), over = above.get(start);
        from += cols;
        if (r.edges[i].up && over) { over.rows = (over.rows ?? 1) + 1; return false; }
        if (cols > 1) c.cols = cols;
        above.set(start, c);
        return true;
      });
    });
    out.push({ type: 'table', rows: list, head: boldHead(list) });
    rows = [];
  };
  function endParagraph() {
    settle();
    const r = tidy(runs), level = headings.get(style) ?? (outline >= 0 && outline < 9 ? outline + 1 : 0), label = mark.trim();
    runs = []; mark = '';
    if (!inTable) endTable();
    if (!r.length) return;
    const kind = kinds.get(style), last = out.at(-1);
    if (kind === 'code') { if (last?.type === 'code') last.text += '\n' + plainText(r); else out.push({ type: 'code', text: plainText(r) }); return; }
    if (kind === 'quote') { const b: Block = { type: 'paragraph', runs: r }; if (last?.type === 'quote') last.blocks.push(b); else out.push({ type: 'quote', blocks: [b] }); return; }
    if (level) out.push({ type: 'heading', level: Math.min(6, level), runs: r.map((x) => ({ ...x, bold: undefined })), align });
    // Word marks the depth; WordPad only moves the text in.
    else if (label && (listed || label.length < 9)) out.push({ type: 'item', depth: listed ? depth : Math.max(0, Math.floor((left + first) / 720)), ordered: /^\(?[\da-z]{1,4}[.)]?$/i.test(label) && label !== 'o', number: parseInt(label.replace(/\D/g, '')) || 1, blocks: [{ type: 'paragraph', runs: r }] });
    else out.push({ type: 'paragraph', runs: r, align });
  }
  const formats: Record<string, keyof Format> = { b: 'bold', i: 'italic', strike: 'strike', striked: 'strike', ul: 'underline', uld: 'underline', uldb: 'underline', ulw: 'underline', super: 'sup', sub: 'sub' };
  function word(name: string, n: number | undefined) {
    if (state.where === 'picture') {
      if (name === 'pngblip') image!.type = 'png'; else if (name === 'jpegblip') image!.type = 'jpeg';
      else if (name === 'picwgoal') image!.width = n! / 15; else if (name === 'pichgoal') image!.height = n! / 15;
      return;
    }
    if (formats[name]) { state.format = { ...state.format, [formats[name]]: n !== 0 || undefined }; return; }
    if (signs[name] !== undefined) { write(signs[name]); return; }
    // The written out number of a list has a paragraph format of its own.
    if (state.where === 'mark' && /^(pard|li|fi|ls|ilvl|s|outlinelevel|q[lcrj])$/.test(name)) return;
    switch (name) {
      case 'par': case 'sect': if (state.where === 'body') { if (inTable) runs.push({ text: '\n' }); else endParagraph(); } break;
      case 'page': if (state.where === 'body') { endParagraph(); out.push({ type: 'break' }); } break;
      case 'pard': if (state.where !== 'styles') { depth = left = first = style = 0; outline = -1; listed = inTable = false; align = undefined; } break;
      case 'plain': state.format = state.format.link ? { link: state.format.link } : {}; state.hidden = false; break;
      case 'ulnone': state.format = { ...state.format, underline: undefined }; break;
      case 'nosupersub': state.format = { ...state.format, sup: undefined, sub: undefined }; break;
      case 'deleted': case 'v': state.hidden = n !== 0; break;
      case 'qc': align = 'center'; break;
      case 'qr': align = 'right'; break;
      case 'qj': align = 'justify'; break;
      case 'ql': align = undefined; break;
      case 'li': left = n ?? 0; break;
      case 'fi': first = n ?? 0; break;
      case 'ls': listed = true; break;
      case 'ilvl': depth = n ?? 0; break;
      case 's': if (state.where === 'styles') styleId = n ?? 0; else style = n ?? 0; break;
      case 'outlinelevel': if (state.where === 'styles') styleOutline = n ?? -1; else outline = n ?? -1; break;
      case 'intbl': if (state.where === 'body') inTable = true; break;
      case 'trowd': if (!inTable && runs.length) endParagraph(); inTable = true; row ??= []; edges = []; up = false; break;
      case 'clvmrg': up = true; break;
      case 'cellx': edges.push({ x: n ?? 0, up }); up = false; break;
      case 'cell': (row ??= []).push({ runs: tidy(runs), align }); runs = []; mark = ''; break;
      case 'row': if (row?.length) rows.push({ cells: row, edges }); row = undefined; runs = []; break;
      case 'ansicpg': page = pages[n ?? 0] ?? `windows-${n}`; break;
      case 'mac': page = 'macintosh'; break;
      case 'f': state.font = n ?? 0; break;
      case 'fcharset': if (state.where === 'fonts' && charsets[n ?? 0]) fonts.set(state.font, charsets[n!]); break;
      case 'uc': state.after = n ?? 1; break;
      case 'u': write(String.fromCharCode((n ?? 0) & 0xffff)); omit = state.after; break;
    }
  }
  const token = /\\(?:([a-z]+)(-?\d+)? ?|'([\da-f]{2})|([^a-z]))|([{}])|([\r\n]+)|([^\\{}\r\n]+)/giy;
  let star = false, start = false;
  for (let m = token.exec(text); m; m = token.exec(text)) {
    const [, name, number, code, sign, brace, , chars] = m;
    if (code) { if (omit) omit--; else if (state.where !== 'skip') pending.push(parseInt(code, 16)); start = false; continue; }
    if (chars !== undefined) {
      if (state.where === 'picture') { hex += chars; continue; }
      const s = omit ? chars.slice(omit) : chars;
      omit = Math.max(0, omit - chars.length);
      // Letters above ASCII should not be here, but some programs write them.
      if (state.where !== 'skip') for (let i = 0; i < s.length; i++) pending.push(s.charCodeAt(i));
      start = false;
      continue;
    }
    if (m[6]) continue;
    settle();
    if (brace === '{') { saved.push(state); state = { ...state }; start = true; star = false; omit = 0; continue; }
    if (brace === '}') {
      const from = state;
      state = saved.pop() ?? state;
      omit = 0;
      if (from.where === 'styles' && state.where === 'styles') {
        const level = Number(/^(?:heading|başlık) (\d)/i.exec(styleName.trim())?.[1]) || (/^title;/i.test(styleName.trim()) ? 1 : styleOutline >= 0 && styleOutline < 9 ? styleOutline + 1 : 0);
        if (level && styleId) headings.set(styleId, level);
        const kind = /^(?:(code|html preformatted)|(?:intense )?quot(?:e|ations));/i.exec(styleName.trim());
        if (kind && styleId) kinds.set(styleId, kind[1] ? 'code' : 'quote');
        styleName = ''; styleId = 0; styleOutline = -1;
      }
      if (from.where === 'picture' && state.where !== 'picture' && image) {
        const data = image.data ?? base64(Uint8Array.from(hex.replace(/[^\da-f]/gi, '').match(/../g) ?? [], (h) => parseInt(h, 16)));
        if (image.type && data) runs.push({ text: '', image: { src: `data:image/${image.type};base64,${data}`, alt: '', width: image.width, height: image.height } });
        image = undefined;
      }
      // The numbers a list shows are written out for programs that know no lists.
      if (from.where === 'mark' && state.where !== 'mark') mark = mark.replace(/\t/g, ' ');
      if (!saved.length) break;
      continue;
    }
    if (sign === '*') { star = true; continue; }
    if (sign) { if (signs[sign]) write(signs[sign]); else if ('\\{}'.includes(sign)) write(sign); else if (sign === '\n' || sign === '\r') word('par', undefined); start = false; continue; }
    const n = number === undefined ? undefined : Number(number);
    if (name === 'bin') { const from = token.lastIndex; token.lastIndex += n ?? 0; if (state.where === 'picture' && image) image.data = base64(bytes.subarray(bytes.length - text.length + from, bytes.length - text.length + from + (n ?? 0))); continue; }
    if (start || star) {
      start = false;
      if (state.where === 'skip') continue;
      if (name === 'fonttbl') { state.where = 'fonts'; continue; }
      if (name === 'stylesheet') { state.where = 'styles'; continue; }
      if (name === 'pict') { state.where = 'picture'; image = { type: '' }; hex = ''; continue; }
      if (name === 'listtext' || name === 'pntext') { state.where = 'mark'; mark = ''; star = false; continue; }
      if (name === 'footnote' && state.where === 'body') { notes.push(''); runs.push({ text: `[${notes.length}]`, sup: true }); state.where = 'note'; continue; }
      if (name === 'field') { state.field = { code: '' }; continue; }
      if (name === 'fldinst' && state.field) { state.where = 'code'; star = false; continue; }
      if (name === 'fldrslt') {
        const link = /HYPERLINK\s+(?:"([^"]+)"|([^\s\\]\S*))/i.exec(state.field?.code ?? '');
        if (link) state.format = { ...state.format, link: safeLink(link[1] ?? link[2]), underline: undefined };
        continue;
      }
      if (skip.has(name) || (star && name !== 'shppict' && state.where !== 'styles' && state.where !== 'code')) { state.where = 'skip'; star = false; continue; }
      star = false;
    }
    if (state.where !== 'skip') word(name, n);
  }
  endParagraph();
  inTable = false;
  endTable();
  if (notes.length) out.push({ type: 'rule' }, ...notes.map((n, i): Block => ({ type: 'paragraph', runs: [{ text: `[${i + 1}] ${n.trim()}` }] })));
  // A link has its own underline.
  for (const b of out) if (b.type === 'paragraph') for (const r of b.runs) if (r.link) r.underline = undefined;
  return nested(out);
}
