// Word documents.
import { strToU8, zipSync, type Zippable } from 'fflate';
import { absolute, boldHead, damaged, decode, escape, flat, grid, nested, picture, pictureUrl, plainText, safeLink, tidy, unpack, within, type Align, type Block, type Cell, type Flat, type Format, type Run, type Table } from './island-doc-model.ts';
import { all, child, inner, isNode, nodes, parse, type Node } from './island-doc-xml.ts';

const val = (n: Node | undefined, name: string) => child(n, name)?.attrs.val;
/** A property that is on when it is there, unless it says otherwise. */
const on = (n: Node | undefined, name: string) => { const p = child(n, name); return p && !['0', 'false', 'off', 'none'].includes(p.attrs.val ?? ''); };
type Look = Format & { hidden?: boolean };
function look(p: Node | undefined): Look {
  const out: Look = {}, put = (key: 'bold' | 'italic' | 'underline' | 'hidden', v?: boolean) => { if (v !== undefined) out[key] = v || undefined; };
  put('bold', on(p, 'b')); put('italic', on(p, 'i')); put('underline', on(p, 'u')); put('hidden', on(p, 'vanish'));
  const strike = on(p, 'strike') ?? on(p, 'dstrike'), side = val(p, 'vertAlign'), font = child(p, 'rFonts')?.attrs;
  if (strike !== undefined) out.strike = strike || undefined;
  if (side) { out.sup = side === 'superscript' || undefined; out.sub = side === 'subscript' || undefined; }
  if (font?.ascii) out.code = /consolas|courier|mono/i.test(font.ascii) || undefined;
  return out;
}
// Signs people take from Wingdings; the font is not there elsewhere.
const wingdings: Record<string, string> = { FC: '✓', FB: '✗', A8: '☐', FE: '☑', FD: '☒', E0: '→', B7: '•', A7: '▪', D8: '➢', '4A': '☺' };
/** The address of a HYPERLINK field (after Nashi, DocxModel). */
function fieldLink(code: string): string | undefined {
  const words = [...code.matchAll(/"([^"]*)"?|(\S+)/g)];
  if (words[0]?.[2]?.toUpperCase() !== 'HYPERLINK') return;
  for (let i = 1; i < words.length; i++) {
    if (/^\\[lot]$/i.test(words[i][2] ?? '')) i++; else if (!words[i][2]?.startsWith('\\')) return safeLink(words[i][1] ?? words[i][2]);
  }
}
type Style = { name: string; base?: string; node: Node };

export function fromDocx(bytes: Uint8Array): Block[] {
  const files = unpack(bytes, (n) => /\.(xml|rels)$/i.test(n) || /(^|\/)media\//.test(n));
  const xml = (name: string) => (files[name] ? parse(decode(files[name])) : undefined);
  const rels = (part: string) => {
    const at = part.lastIndexOf('/'), folder = part.slice(0, Math.max(at, 0));
    return new Map(nodes(xml(`${folder && folder + '/'}_rels/${part.slice(at + 1)}.rels`)).map((r) => [r.attrs.Id, { type: r.attrs.Type ?? '', target: r.attrs.TargetMode === 'External' ? r.attrs.Target : within(folder, r.attrs.Target ?? '') }]));
  };
  const main = [...rels('').values()].find((r) => r.type.endsWith('/officeDocument'))?.target ?? 'word/document.xml';
  const body = child(xml(main), 'body');
  if (!body) throw damaged();
  const links = rels(main), part = (type: string) => xml([...links.values()].find((r) => r.type.endsWith('/' + type))?.target ?? '');
  const styles = new Map<string, Style>();
  let normal: string | undefined;
  for (const s of nodes(part('styles'), 'style')) {
    styles.set(s.attrs.styleId, { name: (val(s, 'name') ?? '').toLowerCase(), base: val(s, 'basedOn'), node: s });
    if (s.attrs.type === 'paragraph' && ['1', 'true'].includes(s.attrs.default)) normal = s.attrs.styleId;
  }
  /** The style and what it is based on, the nearest first. */
  const chain = (id?: string) => { const out: Style[] = []; for (let s = styles.get(id ?? ''); s && out.length < 16 && !out.includes(s); s = styles.get(s.base ?? '')) out.push(s); return out; };
  const styleLook = (list: Style[]) => list.reduceRight((f, s) => ({ ...f, ...look(child(s.node, 'rPr')) }), {} as Look);

  const numbering = part('numbering'), counts = new Map<string, number[]>();
  const abstract = new Map(nodes(numbering, 'abstractNum').map((n) => [n.attrs.abstractNumId, n]));
  const nums = new Map(nodes(numbering, 'num').map((n) => [n.attrs.numId, n]));
  function numbered(id: string, depth: number): Pick<Flat, 'ordered' | 'number'> | undefined {
    const num = nums.get(id), key = val(num, 'abstractNumId') ?? '';
    const at = (n?: Node, name = 'lvl') => nodes(n, name).find((l) => Number(l.attrs.ilvl) === depth);
    const over = at(num, 'lvlOverride'), level = child(over, 'lvl') ?? at(abstract.get(key));
    const kind = val(level, 'numFmt') ?? 'bullet', restart = val(over, 'startOverride');
    if (kind === 'none' && !val(level, 'lvlText')) return;
    // Lists that share a definition count on, unless one starts over.
    const count = restart === undefined ? key : `${key}/${id}`, list = counts.get(count) ?? [];
    counts.set(count, list);
    list.length = Math.min(list.length, depth + 1);
    list[depth] = list[depth] === undefined ? Number(restart ?? val(level, 'start') ?? 1) : list[depth] + 1;
    return { ordered: kind !== 'bullet' && kind !== 'none', number: list[depth] };
  }

  const notes: Block[] = [];
  function note(kind: 'footnote' | 'endnote', id: string): string {
    const found = nodes(part(kind + 's'), kind).find((n) => n.attrs.id === id);
    if (!found) return '';
    const label = `[${notes.length + 1}]`, own: Block = { type: 'paragraph', runs: [] };
    notes.push(own);
    own.runs = tidy([{ text: label + ' ' }, ...flat(blocks(found))]);
    return label;
  }
  function paragraph(p: Node): (Block | Flat)[] {
    const props = child(p, 'pPr'), list = chain(val(props, 'pStyle') ?? normal), base = styleLook(list);
    const name = list.find((s) => s.name)?.name ?? '';
    const outline = val(props, 'outlineLvl') ?? list.map((s) => val(child(s.node, 'pPr'), 'outlineLvl')).find((v) => v !== undefined);
    const named = list.map((s) => /^(?:heading|balk|başlık) ?(\d)$/.exec(s.name)?.[1] ?? (s.name === 'title' ? '1' : undefined)).find(Boolean) ?? /^(?:Heading|Balk)(\d)$/.exec(val(props, 'pStyle') ?? '')?.[1];
    const level = named ? Number(named) : outline !== undefined && Number(outline) < 9 ? Number(outline) + 1 : 0;
    const parts: Run[][] = [[]], boxes: Block[] = [], fields: { code: string; link?: string; result: boolean }[] = [];
    const add = (f: Look, text: string, image?: Run['image']) => { const { hidden, ...format } = f; if (!hidden) parts.at(-1)!.push({ ...format, text, image }); };
    function drawing(n: Node, f: Look) {
      for (const box of all(n, 'txbxContent')) boxes.push(...blocks(box));
      const blip = all(n, 'blip').next().value ?? all(n, 'imagedata').next().value;
      const target = links.get(blip?.attrs.embed ?? blip?.attrs.id ?? '')?.target ?? '', src = pictureUrl(target, files[target]);
      const alt = all(n, 'docPr').next().value?.attrs.descr ?? '', size = all(n, 'extent').next().value?.attrs;
      if (src) add({ link: f.link }, '', { src, alt, width: Number(size?.cx) / 9525 || undefined, height: Number(size?.cy) / 9525 || undefined }); else if (blip && alt) add(f, alt);
    }
    function run(r: Node, link?: string) {
      const rp = child(r, 'rPr'), f: Look = { ...base, ...styleLook(chain(val(rp, 'rStyle'))), ...look(rp) };
      for (const c of r.children) {
        if (!isNode(c)) continue;
        const field = fields.at(-1);
        f.link = link ?? field?.link;
        if (f.link) f.underline = undefined;
        if (c.name === 'fldChar') {
          if (c.attrs.fldCharType === 'begin') fields.push({ code: '', link: field?.link, result: false });
          else if (c.attrs.fldCharType === 'end') fields.pop();
          else if (field) { field.result = true; field.link = fieldLink(field.code) ?? field.link; }
        } else if (c.name === 'instrText') { if (field && !field.result) field.code += inner(c); }
        else if (field && !field.result) continue;
        else if (c.name === 't') add(f, inner(c));
        else if (c.name === 'tab' || c.name === 'ptab') add(f, '\t');
        else if (c.name === 'br' && c.attrs.type === 'page') parts.push([]);
        else if (c.name === 'br' || c.name === 'cr') add(f, '\n');
        else if (c.name === 'noBreakHyphen') add(f, '\u2011');
        else if (c.name === 'sym') add({ ...f, code: undefined }, /wingdings/i.test(c.attrs.font ?? '') ? wingdings[(c.attrs.char ?? '').slice(-2).toUpperCase()] ?? '' : String.fromCharCode(parseInt(c.attrs.char, 16) || 32));
        else if (c.name === 'footnoteReference' || c.name === 'endnoteReference') add({ sup: true }, note(c.name.slice(0, -9) as 'footnote' | 'endnote', c.attrs.id));
        else if (c.name === 'drawing' || c.name === 'pict' || c.name === 'object') drawing(c, f);
        else if (c.name === 'AlternateContent') for (const d of nodes(child(c, 'Choice') ?? child(c, 'Fallback'))) drawing({ name: '', attrs: {}, children: [d] }, f);
      }
    }
    function visit(n: Node, link?: string) {
      for (const c of nodes(n)) {
        if (c.name === 'r') { if (nodes(c, 't').length && n.name === 'oMath') add({ italic: true }, nodes(c, 't').map(inner).join('')); else run(c, link); }
        else if (c.name === 'hyperlink') {
          const target = links.get(c.attrs.id ?? '')?.target;
          visit(c, target ? safeLink(target + (c.attrs.anchor && !target.includes('#') ? '#' + encodeURIComponent(c.attrs.anchor) : '')) : link);
        // Text taken out of the document while changes were tracked stays out.
        } else if (!['pPr', 'rPr', 'del', 'moveFrom', 'sdtPr', 'sdtEndPr'].includes(c.name)) visit(c, link);
      }
    }
    visit(p);
    const jc = val(props, 'jc') ?? list.map((s) => val(child(s.node, 'pPr'), 'jc')).find(Boolean);
    const align: Align | undefined = jc === 'center' ? 'center' : jc === 'right' || jc === 'end' ? 'right' : jc === 'both' ? 'justify' : undefined;
    const numPr = child(props, 'numPr') ?? list.map((s) => child(child(s.node, 'pPr'), 'numPr')).find(Boolean);
    const id = val(numPr, 'numId') ?? '0', depth = Math.min(8, Number(val(numPr, 'ilvl')) || 0), item = id !== '0' && !level ? numbered(id, depth) : undefined;
    const out: (Block | Flat)[] = on(props, 'pageBreakBefore') ? [{ type: 'break' }] : [];
    parts.forEach((runs, i) => {
      if (i) out.push({ type: 'break' });
      if (/^(code|source code|html preformatted|preformatted text|plain text)$/.test(name)) { out.push({ type: 'code', text: plainText(runs) }); return; }
      const r = tidy(runs);
      if (!r.length) return;
      if (level) out.push({ type: 'heading', level: Math.min(6, level), runs: r.map((x) => ({ ...x, bold: undefined })), align });
      else if (item && !i) out.push({ type: 'item', depth, ...item, blocks: [{ type: 'paragraph', runs: r }] });
      else if (/^(intense )?quot(e|ations)$/.test(name)) out.push({ type: 'quote', blocks: [{ type: 'paragraph', runs: r.map((x) => ({ ...x, italic: undefined })) }] });
      else if (name === 'list paragraph') out.push({ type: 'item', more: true, depth: 0, ordered: false, number: 0, blocks: [{ type: 'paragraph', runs: r, align }] });
      else out.push({ type: 'paragraph', runs: r, align });
    });
    if (!plainText(parts.flat()) && child(child(props, 'pBdr'), 'bottom') && !parts.flat().some((r) => r.image)) out.push({ type: 'rule' });
    const section = child(props, 'sectPr');
    if (section && val(section, 'type') !== 'continuous') boxes.push({ type: 'break' });
    return [...out, ...boxes];
  }
  function table(t: Node): Block[] {
    const rows: Cell[][] = [], above = new Map<number, Cell>();
    const wrapped = (n: Node, name: string): Node[] => nodes(n).flatMap((c) => (c.name === name ? [c] : ['sdt', 'sdtContent', 'customXml', 'ins'].includes(c.name) ? wrapped(c, name) : []));
    const list = wrapped(t, 'tr').filter((r) => !child(child(r, 'trPr'), 'del'));
    if (list.length === 1 && wrapped(list[0], 'tc').length === 1) return blocks(wrapped(list[0], 'tc')[0]);
    for (const r of list) {
      const row: Cell[] = [], before = Math.min(100, Number(val(child(r, 'trPr'), 'gridBefore')) || 0);
      let x = before;
      if (before) row.push({ runs: [], cols: before > 1 ? before : undefined });
      for (const c of wrapped(r, 'tc')) {
        const p = child(c, 'tcPr'), cols = Math.min(100, Math.max(1, Number(val(p, 'gridSpan')) || 1)), merge = child(p, 'vMerge'), up = above.get(x);
        if (merge && merge.attrs.val !== 'restart' && up && (up.cols ?? 1) === cols) up.rows = (up.rows ?? 1) + 1;
        else {
          const inside = blocks(c), cell: Cell = { runs: tidy(flat(inside)), cols: cols > 1 ? cols : undefined };
          const sides = inside.map((b) => ('align' in b ? b.align : undefined));
          if (sides[0] && sides.every((s) => s === sides[0])) cell.align = sides[0];
          row.push(cell);
          if (merge) above.set(x, cell); else above.delete(x);
        }
        x += cols;
      }
      rows.push(row);
    }
    if (!rows.length) return [];
    const tblPr = child(t, 'tblPr'), style = styles.get(val(tblPr, 'tblStyle') ?? '')?.name ?? '', shown = child(tblPr, 'tblLook')?.attrs;
    const styled = !!style && !/^(table grid|normal table|tablo kılavuzu)$/.test(style) && (shown?.firstRow === '1' || !!(parseInt(shown?.val ?? '0', 16) & 32));
    const head = boldHead(rows) || !!on(child(list[0], 'trPr'), 'tblHeader') || styled;
    return [{ type: 'table', rows, head }];
  }
  function sequence(n: Node): (Block | Flat)[] {
    return nodes(n).flatMap((c) => c.name === 'p' ? paragraph(c) : c.name === 'tbl' ? table(c)
      : ['sdt', 'sdtContent', 'customXml', 'ins', 'moveTo'].includes(c.name) ? sequence(c) : c.name === 'AlternateContent' ? sequence(child(c, 'Choice') ?? c) : []);
  }
  function blocks(n: Node): Block[] {
    const out: Block[] = [];
    for (const b of nested(sequence(n))) {
      const last = out.at(-1);
      if (b.type === 'code' && last?.type === 'code') last.text += '\n' + b.text;
      else if (b.type === 'quote' && last?.type === 'quote') last.blocks.push(...b.blocks);
      else out.push(b);
    }
    return out.filter((b) => b.type !== 'code' || b.text.trim());
  }
  const out = blocks(body);
  while (out.at(-1)?.type === 'break') out.pop();
  return notes.length ? [...out, { type: 'rule' }, ...notes] : out;
}

const HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n', OFFICE = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships', PACKAGE = 'http://schemas.openxmlformats.org/package/2006';
const W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"';
/** The text area of an A4 page, in twentieths of a point and in pixels. */
const WIDTH = 9070, PIXELS = [604, 880];
const STYLES = `${HEAD}<w:styles ${W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Arial"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="140" w:line="264" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>`
  + '<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>'
  + '<w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/><w:uiPriority w:val="1"/><w:semiHidden/></w:style>'
  + '<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:uiPriority w:val="99"/><w:semiHidden/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>'
  + [36, 30, 26, 24, 22, 22].map((size, i) => `<w:style w:type="paragraph" w:styleId="Heading${i + 1}"><w:name w:val="heading ${i + 1}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="9"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="${i ? 240 : 320}" w:after="100"/><w:outlineLvl w:val="${i}"/></w:pPr><w:rPr><w:b/><w:bCs/>${i === 5 ? '<w:i/>' : ''}<w:sz w:val="${size}"/><w:szCs w:val="${size}"/></w:rPr></w:style>`).join('')
  + '<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:uiPriority w:val="34"/><w:qFormat/><w:pPr><w:spacing w:after="60"/><w:ind w:left="720"/></w:pPr></w:style>'
  + '<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:uiPriority w:val="29"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="10" w:color="BFBFBF"/></w:pBdr><w:ind w:left="360"/></w:pPr><w:rPr><w:color w:val="404040"/></w:rPr></w:style>'
  + '<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="F2F2F2"/><w:spacing w:after="140" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="19"/><w:szCs w:val="19"/></w:rPr></w:style>'
  + '<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:uiPriority w:val="99"/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>'
  + `<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:basedOn w:val="TableNormal"/><w:uiPriority w:val="39"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:tblPr><w:tblBorders>${['top', 'left', 'bottom', 'right', 'insideH', 'insideV'].map((s) => `<w:${s} w:val="single" w:sz="4" w:space="0" w:color="A6A6A6"/>`).join('')}</w:tblBorders></w:tblPr></w:style></w:styles>`;

export function toDocx(blocks: Block[], title = ''): Uint8Array {
  const rels = [`<Relationship Id="rId1" Type="${OFFICE}/styles" Target="styles.xml"/>`, `<Relationship Id="rId2" Type="${OFFICE}/numbering" Target="numbering.xml"/>`];
  const media: Zippable = {}, known = new Map<string, string>(), lists: string[] = [];
  let pictures = 0;
  const rel = (key: string, type: string, target: string, mode = '') => {
    if (!known.has(key)) { known.set(key, `rId${rels.length + 1}`); rels.push(`<Relationship Id="rId${rels.length + 1}" Type="${OFFICE}/${type}" Target="${escape(target)}"${mode}/>`); }
    return known.get(key)!;
  };
  const rtl = (runs: Run[]) => /^[^\p{L}]*[\u0590-\u08ff\ufb1d-\ufdcf\ufdf0-\ufefc]/u.test(plainText(runs));
  function image({ src, alt, width, height }: NonNullable<Run['image']>, width0: number): string {
    const p = picture(src);
    if (!p || !p.width || !p.height) return '';
    // A document may name one side only.
    const w0 = width ?? (height ? (height * p.width) / p.height : p.width), h0 = height && width ? height : (w0 * p.height) / p.width;
    const scale = Math.min(1, width0 / w0, PIXELS[1] / h0), [cx, cy] = [w0, h0].map((n) => Math.max(1, Math.round(n * scale * 9525)));
    const n = ++pictures, name = `image${n}.${p.type}`;
    if (!known.has(src)) media['word/media/' + name] = [p.bytes, { level: 0 }];
    const id = rel(src, 'image', 'media/' + name);
    return `<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="${cx}" cy="${cy}"/><wp:docPr id="${n}" name="Picture ${n}" descr="${escape(alt)}"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="${n}" name="Picture ${n}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="${id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${cx}" cy="${cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>`;
  }
  function runsXml(runs: Run[], bold = false, width = PIXELS[0]): string {
    const right = rtl(runs);
    let out = '';
    for (let i = 0, j; i < runs.length; i = j) {
      for (j = i + 1; j < runs.length && runs[j].link === runs[i].link;) j++;
      // Word refuses a file with an address it cannot read.
      let href = absolute(runs[i].link);
      try { href &&= new URL(href).href; } catch { href = undefined; }
      const inside = runs.slice(i, j).map((r) => {
        if (r.image) { const x = image(r.image, width); if (x || !r.image.alt) return x; }
        const props = [href ? '<w:rStyle w:val="Hyperlink"/>' : '', r.code ? '<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/>' : '', r.bold || bold ? '<w:b/><w:bCs/>' : '', r.italic ? '<w:i/><w:iCs/>' : '', r.strike ? '<w:strike/>' : '',
          r.underline ? '<w:u w:val="single"/>' : '', r.sup || r.sub ? `<w:vertAlign w:val="${r.sup ? 'super' : 'sub'}script"/>` : '', right ? '<w:rtl/>' : ''].join('');
        const text = (r.image ? r.image.alt : r.text).split(/(\n|\t)/).map((s) => (s === '\n' ? '<w:br/>' : s === '\t' ? '<w:tab/>' : s && `<w:t xml:space="preserve">${escape(s)}</w:t>`)).join('');
        return `<w:r>${props && `<w:rPr>${props}</w:rPr>`}${text}</w:r>`;
      }).join('');
      out += href ? `<w:hyperlink r:id="${rel('link ' + href, 'hyperlink', href, ' TargetMode="External"')}" w:history="1">${inside}</w:hyperlink>` : inside;
    }
    return out;
  }
  type Place = { style?: string; left?: number; list?: { id: number; depth: number } };
  const paragraph = (runs: Run[], { style, left, list }: Place, align?: Align, bold = false, width?: number) => {
    const props = [style ? `<w:pStyle w:val="${style}"/>` : '', list ? `<w:numPr><w:ilvl w:val="${list.depth}"/><w:numId w:val="${list.id}"/></w:numPr>` : '', rtl(runs) ? '<w:bidi/>' : '', left ? `<w:ind w:left="${left}"/>` : '', align ? `<w:jc w:val="${align === 'justify' ? 'both' : align}"/>` : ''].join('');
    return `<w:p>${props && `<w:pPr>${props}</w:pPr>`}${runsXml(runs, bold, width)}</w:p>`;
  };
  function table(t: Table, left = 0): string {
    const rows = grid(t), count = rows[0].length;
    // Room by the longest text, but none so narrow that it cannot be read.
    const weight = rows[0].map((_, x) => Math.min(60, Math.max(6, ...rows.slice(0, 200).map((r) => { const c = r[x]; return c && !c.cols ? Math.max(...plainText(c.runs).split('\n').map((s) => s.length)) : 0; }))));
    const sum = weight.reduce((a, b) => a + b, 0), widths = weight.map((w) => Math.max(200, Math.floor(((WIDTH - left) * w) / sum)));
    const body = t.rows.map((_, y) => {
      let out = '';
      for (let x = 0; x < count;) {
        let cell = rows[y][x], begin = true, up = y;
        // An empty place below a cell belongs to it when that cell is joined downwards.
        if (!cell) for (up = y - 1; up >= 0; up--) if (rows[up][x]) { if (up + (rows[up][x]!.rows ?? 1) > y) { cell = rows[up][x]; begin = false; } break; }
        const cols = Math.min(count - x, cell?.cols ?? 1), w = widths.slice(x, x + cols).reduce((a, b) => a + b, 0), head = t.head && !y;
        out += `<w:tc><w:tcPr><w:tcW w:w="${w}" w:type="dxa"/>${cols > 1 ? `<w:gridSpan w:val="${cols}"/>` : ''}${cell?.rows ? `<w:vMerge${begin ? ' w:val="restart"' : ''}/>` : ''}${head ? '<w:shd w:val="clear" w:color="auto" w:fill="F2F2F2"/>' : ''}</w:tcPr>${paragraph(begin && cell ? cell.runs : [], {}, cell?.align, head, Math.max(20, w / 15 - 14))}</w:tc>`;
        x += cols;
      }
      return `<w:tr><w:trPr><w:cantSplit/>${t.head && !y ? '<w:tblHeader/>' : ''}</w:trPr>${out}</w:tr>`;
    }).join('');
    return `<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="${widths.reduce((a, b) => a + b, 0)}" w:type="dxa"/>${left ? `<w:tblInd w:w="${left}" w:type="dxa"/>` : ''}<w:tblLayout w:type="fixed"/><w:tblLook w:val="06${t.head ? 2 : 0}0" w:firstRow="${t.head ? 1 : 0}" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="1" w:noVBand="1"/></w:tblPr><w:tblGrid>${widths.map((w) => `<w:gridCol w:w="${w}"/>`).join('')}</w:tblGrid>${body}</w:tbl><w:p><w:pPr><w:spacing w:after="0"/></w:pPr></w:p>`;
  }
  const write = (list: Block[], depth = 0, style?: string): string => list.map((b): string => {
    const left = depth * 720 + (style === 'Quote' ? 360 : 0);
    switch (b.type) {
      case 'paragraph': return paragraph(b.runs, { style: style ?? (depth ? 'ListParagraph' : undefined), left: depth ? left : 0 }, b.align);
      case 'heading': return paragraph(b.runs, { style: 'Heading' + b.level }, b.align);
      case 'code': return paragraph([{ text: b.text }], { style: 'Code', left });
      case 'quote': return write(b.blocks, depth, 'Quote');
      case 'rule': return '<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="A6A6A6"/></w:pBdr></w:pPr></w:p>';
      case 'break': return '<w:p><w:r><w:br w:type="page"/></w:r></w:p>';
      case 'table': return table(b, left);
      case 'list': {
        const level = Math.min(depth, 8);
        // Every numbered list counts on its own.
        const id = b.ordered ? lists.push(`<w:num w:numId="${lists.length + 2}"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="${level}"><w:startOverride w:val="${b.start}"/></w:lvlOverride></w:num>`) + 1 : 1;
        return b.items.map((item) => {
          const [first, ...rest] = item.blocks, box: Run[] = item.done === undefined ? [] : [{ text: item.done ? '☑ ' : '☐ ' }], text = first?.type === 'paragraph' || first?.type === 'heading';
          return paragraph([...box, ...(text ? first.runs : [])], { style: 'ListParagraph', list: { id, depth: level } }) + write(text ? rest : item.blocks, depth + 1);
        }).join('');
      }
    }
  }).join('');
  const body = write(blocks) || '<w:p/>';
  const level = (i: number, format: string, text: string) => `<w:lvl w:ilvl="${i}"><w:start w:val="1"/><w:numFmt w:val="${format}"/><w:lvlText w:val="${text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="${720 * (i + 1)}" w:hanging="360"/></w:pPr></w:lvl>`;
  const levels = (f: (i: number) => string) => Array.from({ length: 9 }, (_, i) => f(i)).join('');
  const type = 'application/vnd.openxmlformats-officedocument.wordprocessingml';
  return zipSync({
    '[Content_Types].xml': strToU8(`${HEAD}<Types xmlns="${PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>${['png', 'jpeg', 'gif'].map((e) => `<Default Extension="${e}" ContentType="image/${e}"/>`).join('')}<Override PartName="/word/document.xml" ContentType="${type}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="${type}.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="${type}.numbering+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>`),
    '_rels/.rels': strToU8(`${HEAD}<Relationships xmlns="${PACKAGE}/relationships"><Relationship Id="rId1" Type="${OFFICE}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="${PACKAGE}/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>`),
    'docProps/core.xml': strToU8(`${HEAD}<cp:coreProperties xmlns:cp="${PACKAGE}/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>${escape(title)}</dc:title></cp:coreProperties>`),
    'word/document.xml': strToU8(`${HEAD}<w:document ${W} xmlns:r="${OFFICE}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><w:body>${body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418" w:header="709" w:footer="709" w:gutter="0"/></w:sectPr></w:body></w:document>`),
    'word/_rels/document.xml.rels': strToU8(`${HEAD}<Relationships xmlns="${PACKAGE}/relationships">${rels.join('')}</Relationships>`),
    'word/styles.xml': strToU8(STYLES),
    'word/numbering.xml': strToU8(`${HEAD}<w:numbering ${W}><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/>${levels((i) => level(i, 'bullet', '•◦▪'[i % 3]))}</w:abstractNum><w:abstractNum w:abstractNumId="1"><w:multiLevelType w:val="multilevel"/>${levels((i) => level(i, ['decimal', 'lowerLetter', 'lowerRoman'][i % 3], `%${i + 1}.`))}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>${lists.join('')}</w:numbering>`),
    ...media,
  });
}
