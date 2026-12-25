// Text, Markdown and HTML to the document model and back.
import { Marked, type Token, type Tokens } from 'marked';
import { absolute, boldHead, escape, flat, grid, marked, nested, plain, plainText, safeLink, tidy, type Align, type Block, type Cell, type Flat, type Format, type Item, type List, type Run, type Table } from './island-doc-model.ts';
import { all, inner, isNode, nodes, parse, type Node } from './island-doc-xml.ts';

/** Paragraphs end at an empty line; other line ends stay line breaks. */
export const fromText = (text: string): Block[] => text.replace(/\r\n?/g, '\n').split(/\n[ \t]*(?:\n[ \t]*)+|\f/)
  .map((s) => s.replace(/^\n+|\s+$/g, '')).filter(Boolean).map((s) => ({ type: 'paragraph', runs: [{ text: s }] }));

/** Headings are bold anyway. */
const title = (runs: Run[]) => tidy(runs.map((r) => ({ ...r, bold: undefined })));
const markdown = new Marked({ gfm: true });
const tags: Record<string, Format> = { b: { bold: true }, strong: { bold: true }, i: { italic: true }, em: { italic: true }, cite: { italic: true }, u: { underline: true }, ins: { underline: true }, s: { strike: true }, strike: { strike: true }, del: { strike: true }, sub: { sub: true }, sup: { sup: true }, code: { code: true }, kbd: { code: true }, samp: { code: true }, tt: { code: true } };

const known = /^<[!?/]*(a|abbr|address|area|article|aside|audio|b|big|blockquote|body|br|button|center|cite|code|col|colgroup|dd|del|details|dfn|div|dl|dt|em|embed|fieldset|figcaption|figure|font|footer|form|h[1-6]|head|header|hr|html|i|iframe|img|input|ins|kbd|label|li|link|main|mark|meta|nav|object|ol|option|p|picture|pre|q|s|samp|script|section|select|small|source|span|strike|strong|style|sub|summary|sup|svg|table|tbody|td|textarea|tfoot|th|thead|time|title|tr|tt|u|ul|var|video|wbr|\[CDATA|DOCTYPE)\b|^<!--/i;

function inlines(tokens: Token[], format: Format = {}): Run[] {
  const out: Run[] = [], open: [string, Format][] = [];
  for (const token of tokens) {
    const t = token as Tokens.Generic, now = open.at(-1)?.[1] ?? format;
    const more = (f: Format) => out.push(...inlines(t.tokens ?? [], { ...now, ...f }));
    if (t.type === 'strong') more({ bold: true });
    else if (t.type === 'em') more({ italic: true });
    else if (t.type === 'del') more({ strike: true });
    else if (t.type === 'link') more({ link: safeLink(plain(t.href)) });
    else if (t.type === 'br') out.push({ ...now, text: '\n' });
    else if (t.type === 'codespan') out.push({ ...now, text: t.text, code: true });
    else if (t.type === 'image') out.push({ ...now, text: '', image: { src: t.href, alt: plain(t.text) } });
    else if (t.type === 'escape') out.push({ ...now, text: t.text });
    else if (t.type === 'html') {
      const [, end, name = ''] = /^<(\/?)([a-z\d]+)/i.exec(t.raw) ?? [], tag = name.toLowerCase();
      if (tag === 'br') out.push({ ...now, text: '\n' });
      else if (tag === 'img') out.push(...flat(fromHtml(t.raw)).map((r) => ({ ...now, ...r })));
      else if (end) { const at = open.map(([n]) => n).lastIndexOf(tag); if (at >= 0) open.length = at; }
      else if (tags[tag]) open.push([tag, { ...now, ...tags[tag] }]);
      // <name> in a text is no tag.
      else if (!known.test(t.raw)) out.push({ ...now, text: t.raw });
    } else if (t.tokens) more({});
    else out.push({ ...now, text: plain(t.text ?? t.raw).replace(/\n/g, ' ') });
  }
  return out;
}
function blocks(tokens: Token[]): Block[] {
  return tokens.flatMap((token): Block[] => {
    const t = token as Tokens.Generic;
    const cell = (c: Tokens.TableCell): Cell => ({ runs: tidy(inlines(c.tokens)), align: c.align === 'left' || !c.align ? undefined : c.align });
    switch (t.type) {
      case 'heading': return [{ type: 'heading', level: t.depth, runs: title(inlines(t.tokens!)) }];
      case 'paragraph': case 'text': return [{ type: 'paragraph', runs: tidy(inlines(t.tokens ?? [t])) }];
      case 'code': return [{ type: 'code', text: t.text }];
      case 'blockquote': return [{ type: 'quote', blocks: blocks(t.tokens!) }];
      case 'hr': return [{ type: 'rule' }];
      case 'html': return known.test(t.text) ? fromHtml(t.text) : fromText(t.text);
      case 'table': return [{ type: 'table', head: true, rows: [t.header, ...t.rows].map((r: Tokens.TableCell[]) => r.map(cell)) }];
      case 'list': return [{ type: 'list', ordered: t.ordered, start: Number(t.start) || (t.ordered && t.start === 0 ? 0 : 1), items: t.items.map((i: Tokens.ListItem) => ({ blocks: blocks(i.tokens), done: i.task ? !!i.checked : undefined })) }];
    }
    return [];
  }).filter((b) => !('runs' in b) || b.runs.length);
}
export const fromMarkdown = (text: string): Block[] => blocks(markdown.lexer(text.replace(/^---\r?\n(?:[\w-]+:.*\r?\n|[ \t-].*\r?\n)+---\r?\n/, '')));

const skip = new Set('head script style title template noscript svg math iframe object embed select textarea audio video canvas'.split(' '));
const boxes = new Set('html body address article aside center details summary div dl dt dd fieldset figure figcaption footer form header main nav p section caption tr td th tbody thead tfoot hgroup legend'.split(' '));
/** `image` finds the pictures a page keeps beside itself. */
export function fromHtml(html: string, image = (src: string): string | undefined => src, mode: 'html' | 'xhtml' = 'html'): Block[] {
  const css = (n: Node, name: string) => new RegExp(`(?:^|;)\\s*${name}\\s*:\\s*([^;]+)`, 'i').exec(n.attrs.style ?? '')?.[1].trim().toLowerCase();
  const aligned = (n: Node): Align | undefined => {
    const a = css(n, 'text-align') ?? (n.name === 'center' ? 'center' : n.attrs.align?.toLowerCase());
    return a === 'center' || a === 'right' || a === 'justify' ? a : a === 'end' ? 'right' : undefined;
  };
  const styled = (n: Node, format: Format): Format => {
    const f = { ...format, ...tags[n.name] }, weight = css(n, 'font-weight'), slant = css(n, 'font-style'), line = css(n, 'text-decoration') ?? css(n, 'text-decoration-line') ?? '';
    if (weight) f.bold = /^(bold|bolder|[6-9]00)/.test(weight) || undefined;
    if (slant) f.italic = /^(italic|oblique)/.test(slant) || undefined;
    if (line.includes('underline') && n.name !== 'a') f.underline = true;
    if (line.includes('line-through')) f.strike = true;
    if (/^["']?(consolas|courier|menlo|monaco|monospace)/.test(css(n, 'font-family') ?? '')) f.code = true;
    if (n.name === 'a' && n.attrs.href) f.link = safeLink(n.attrs.href);
    return f;
  };
  function table(n: Node, format: Format): Block[] {
    const rows: { cells: Node[]; head: boolean }[] = [];
    const collect = (p: Node, head: boolean) => {
      for (const c of nodes(p)) {
        if (c.name === 'tr') rows.push({ cells: nodes(c).filter((d) => d.name === 'td' || d.name === 'th'), head });
        else if (['thead', 'tbody', 'tfoot', 'form'].includes(c.name)) collect(c, c.name === 'thead');
      }
    };
    collect(n, false);
    const filled = rows.filter((r) => r.cells.length), cells = filled.flatMap((r) => r.cells), caption = nodes(n, 'caption').flatMap((c) => walk(c, format));
    // A table around whole parts of a page is there for the layout only.
    if (cells.length === 1 || cells.some((c) => !all(c, 'table').next().done)) return [...caption, ...cells.flatMap((c) => walk(c, format))];
    const span = (s?: string) => { const v = Math.min(1000, Number(s) || 1); return v > 1 ? v : undefined; };
    if (!filled.length) return caption;
    const out = filled.map((r) => r.cells.map((c): Cell => ({ runs: tidy(flat(walk(c, format))), cols: span(c.attrs.colspan), rows: span(c.attrs.rowspan), align: aligned(c) })));
    return [...caption, { type: 'table', rows: out, head: boldHead(out) || filled[0].head || filled[0].cells.every((c) => c.name === 'th') }];
  }
  function walk(root: Node, base: Format, align?: Align): Block[] {
    const out: (Block | Flat)[] = [];
    let runs: Run[] = [];
    const flush = (a = align) => { const r = tidy(runs); if (r.some((x) => x.image || x.text.trim())) out.push({ type: 'paragraph', runs: r, align: a }); runs = []; };
    const add = (text: string, format: Format) => {
      const before = runs.at(-1);
      let s = text.replace(/[ \t\n\r\f]+/g, ' ');
      if (!before || (!before.image && /[ \n]$/.test(before.text))) s = s.replace(/^ /, '');
      if (s) runs.push({ ...format, text: s });
    };
    const visit = (n: Node, format: Format, a: Align | undefined): void => {
      for (const c of n.children) {
        if (!isNode(c)) { add(c, format); continue; }
        if (skip.has(c.name) || css(c, 'display') === 'none' || 'hidden' in c.attrs || /mso-list:\s*ignore/i.test(c.attrs.style ?? '')) continue;
        const own = aligned(c) ?? a, f = styled(c, format);
        const list = /mso-list:\s*l\d+ level(\d)/i.exec(c.attrs.style ?? ''), simple = !list && /^MsoListParagraph/.test(c.attrs.class ?? '') && /^\s*(\(?\w{1,4}[.)]|[^\w\s]|o)[\s\u00a0]*\u00a0{2}[\s\u00a0]*/.exec(inner(c));
        if (simple) {
          // Its web page without Word's own marks.
          flush(a);
          const inside = walk(c, f), start = inside[0], text = start?.type === 'paragraph' ? start.runs[0] : undefined;
          if (text) text.text = text.text.trimStart().slice(simple[1].length).replace(/^[\s\u00a0]+/, '');
          out.push({ type: 'item', depth: Math.max(0, Math.round(parseFloat(css(c, 'margin-left') ?? '36') / 36) - 1), ordered: /\w./.test(simple[1]), number: parseInt(simple[1]) || 1, blocks: inside });
        } else if (list) {
          // Word saves a list as paragraphs with a written out number.
          flush(a);
          const mark = [...all(c, 'span')].filter((s) => /mso-list:\s*ignore/i.test(s.attrs.style ?? '')).map(inner).join('').trim();
          out.push({ type: 'item', depth: Number(list[1]) - 1, ordered: /^\(?\w{1,4}[.)]/.test(mark), number: parseInt(mark) || 1, blocks: walk(c, f) });
        } else if (/^h[1-6]$/.test(c.name)) {
          flush(a);
          const r = title(flat(walk(c, format)));
          if (r.length) out.push({ type: 'heading', level: Number(c.name[1]), runs: r, align: own });
        } else if (c.name === 'br') runs.push({ ...format, text: '\n' });
        else if (c.name === 'hr') { flush(a); out.push({ type: 'rule' }); }
        else if (c.name === 'img') {
          const src = c.attrs.src && image(c.attrs.src), alt = (c.attrs.alt ?? '').trim(), size = (k: string) => parseInt(css(c, k)?.endsWith('px') ? css(c, k)! : c.attrs[k]?.endsWith('%') ? '' : c.attrs[k]) || undefined;
          if (src && (/^data:image\//i.test(src) || safeLink(src))) runs.push({ link: format.link, text: '', image: { src, alt, width: size('width'), height: size('height') } }); else add(alt, format);
        } else if (c.name === 'pre' || c.name === 'xmp') { flush(a); const text = lines(c).replace(/\r\n?/g, '\n').replace(/^\n|\s+$/g, ''); if (text) out.push({ type: 'code', text }); }
        else if (c.name === 'blockquote') { flush(a); const inside = walk(c, f, own); if (inside.length) out.push({ type: 'quote', blocks: inside }); }
        else if (c.name === 'table') { flush(a); out.push(...table(c, f)); }
        else if (c.name === 'ul' || c.name === 'ol' || c.name === 'menu' || c.name === 'dir') {
          flush(a);
          const items: Item[] = [];
          for (const li of nodes(c)) {
            // Older pages put a nested list beside the item it belongs to.
            if (li.name !== 'li') { const inside = walk({ ...c, name: 'div', children: [li] }, f); if (items.length) items.at(-1)!.blocks.push(...inside); else if (inside.length) items.push({ blocks: inside }); continue; }
            const box = [...all(li, 'input')].find((x) => x.attrs.type === 'checkbox');
            items.push({ blocks: walk(li, styled(li, f)), done: box ? 'checked' in box.attrs : undefined });
          }
          if (items.length) out.push({ type: 'list', ordered: c.name === 'ol', start: parseInt(c.attrs.start) || 1, items: items.filter((i) => i.blocks.length) });
        } else if (boxes.has(c.name)) { flush(a); visit(c, c.name === 'dt' ? { ...f, bold: true } : f, own); flush(own); }
        else visit(c, f, a);
      }
    };
    visit(root, base, align);
    flush();
    return nested(out);
  }
  const lines = (n: Node | string): string => (!isNode(n) ? n : n.name === 'br' ? '\n' : n.children.map(lines).join(''));
  return walk(parse(html, mode), {});
}

// To text.
const cells = (t: Table) => grid(t).map((r) => r.map((c) => (c ? plainText(c.runs) : '')));
export const toText = (list: Block[]): string => list.map((b): string => {
  if (b.type === 'paragraph' || b.type === 'heading') return marked(b.runs, (r) => r.text || r.image?.alt || '', (mark, s, r) => (mark === 'link' && absolute(r[0].link) && r[0].link!.replace(/^mailto:/, '') !== plainText(r) ? `${s} (${r[0].link})` : s));
  if (b.type === 'code') return b.text;
  if (b.type === 'quote') return toText(b.blocks).trimEnd().replace(/^/gm, '  ');
  if (b.type === 'rule') return '—'.repeat(10);
  if (b.type === 'table') return cells(b).map((r) => r.map((c) => c.replace(/\s*\n\s*/g, ' ')).join('\t').trimEnd()).join('\n');
  if (b.type === 'list') return b.items.map((item, i) => {
    const mark = item.done !== undefined ? (item.done ? '☑ ' : '☐ ') : b.ordered ? `${b.start + i}. ` : '• ';
    return mark + toText(item.blocks).trimEnd().replace(/\n{2,}/g, '\n').replace(/\n(?=.)/g, '\n' + ' '.repeat(mark.length));
  }).join('\n');
  return '';
}).filter(Boolean).join('\n\n') + '\n';

// To Markdown. While the text is put together these stand for the marks, which depend on what ends up around them.
const OPEN = '\ufdd0', CLOSE = '\ufdd1';
const signs = [['i', '*', 'em'], ['b', '**', 'strong'], ['s', '~~', 'del']];
function mdRuns(runs: Run[], inCell: boolean, pictures: string[]): string {
  const url = (s: string) => (/[\s()<>]/.test(s) ? `<${s.replace(/[<>]/g, encodeURIComponent)}>` : s);
  const leaf = (r: Run) => {
    if (r.image) {
      const alt = r.image.alt.replace(/[[\]\\]/g, '\\$&').replace(/\s+/g, ' ');
      return /^data:/.test(r.image.src) ? `![${alt}][image${pictures.indexOf(r.image.src) + 1 || pictures.push(r.image.src)}]` : `![${alt}](${url(r.image.src)})`;
    }
    if (r.code && r.text.trim() && !r.text.includes('\n')) {
      const ticks = '`'.repeat(Math.max(0, ...(r.text.match(/`+/g) ?? []).map((s) => s.length)) + 1), gap = /^`|`$/.test(r.text) ? ' ' : '';
      const s = ticks + gap + r.text + gap + ticks;
      return inCell ? s.replace(/\|/g, '\\|') : s;
    }
    let s = r.text.replace(/[\ufdd0\ufdd1]/g, '').replace(/[\\`*]|~~|_|<(?=[a-z/!?])|&(?=#?\w+;)|\[(?=[^\]\n]*\]\s?[([:])/gi, (c, i: number, whole: string) => (c === '_' && /\w/.test(whole[i - 1] ?? '') && /\w/.test(whole[i + 1] ?? '') ? c : '\\' + c));
    if (inCell) s = s.replace(/\|/g, '\\|');
    return s.replace(/[ \t]*\n/g, inCell ? '<br>' : '  \n');
  };
  let s = marked(runs, leaf, (mark, text, part) => {
    const [, before, core, after] = /^(\s*)([\s\S]*?)(\s*)$/.exec(text)!;
    if (!core) return text;
    const link = part[0].link!;
    if (mark === 'link') return before + (plainText(part) === link && /^https?:/.test(link) ? `<${link}>` : `[${core}](${url(link)})`) + after;
    if (mark === 'underline' || mark === 'sub' || mark === 'sup') { const tag = { underline: 'u', sub: 'sub', sup: 'sup' }[mark]; return `${before}<${tag}>${core}</${tag}>${after}`; }
    return before + OPEN + mark[0] + core + CLOSE + mark[0] + after;
  });
  // Next to punctuation inside a word a star is only a star.
  const space = (c?: string) => !c || /\s/.test(c), sign = (c?: string) => !!c && /[^\p{L}\p{N}\s]/u.test(c);
  for (const [id, star, tag] of signs) {
    s = s.replace(new RegExp(`${OPEN}${id}([\\s\\S]*?)${CLOSE}${id}`, 'g'), (all, core: string, at: number, whole: string) => {
      const before = whole[at - 1], after = whole[at + all.length], first = core[0], last = core.at(-1);
      // The character before an opening mark that is still open is its letter.
      const start = space(before) || sign(before) || whole[at - 2] === OPEN || whole[at - 2] === CLOSE;
      const clear = (!sign(first) || start) && (!sign(last) || space(after) || sign(after));
      return clear ? star + core + star : `<${tag}>${core}</${tag}>`;
    });
  }
  return s;
}
const starts = (s: string) => s.split('\n').map((l) => l.trimStart().replace(/^(#{1,6}(?=\s|$)|[-+](?=\s|$)|>|={3,}\s*$|-{3,}\s*$|\[[ x]\](?=\s))/i, '\\$1').replace(/^(\d{1,9})([.)])(?=\s|$)/, '$1\\$2')).join('\n');
function md(list: Block[], pictures: string[]): string {
  return list.map((b, i): string => {
    if (b.type === 'paragraph') return starts(mdRuns(b.runs, false, pictures));
    if (b.type === 'heading') return `${'#'.repeat(b.level)} ${mdRuns(b.runs.map((r) => ({ ...r, text: r.text.replace(/\n/g, ' ') })), false, pictures)}`;
    if (b.type === 'code') { const fence = '`'.repeat(Math.max(2, ...(b.text.match(/`{3,}/g) ?? []).map((s) => s.length)) + 1); return `${fence}\n${b.text}\n${fence}`; }
    if (b.type === 'quote') return md(b.blocks, pictures).replace(/^/gm, '> ').replace(/ +$/gm, (s) => (s.length > 1 ? s : ''));
    if (b.type === 'rule') return '---';
    if (b.type === 'table') {
      const line = (r: string[]) => `| ${r.join(' | ')} |`, rows = grid(b), sides = rows[0].map((_, x) => rows.map((r) => r[x]?.align).find(Boolean));
      const [head, ...rest] = rows.map((r) => line(r.map((c) => (c ? mdRuns(c.runs, true, pictures) : ''))));
      return [head, `|${sides.map((a) => (a === 'center' ? ' :-: |' : a === 'right' ? ' ---: |' : ' --- |')).join('')}`, ...rest].join('\n');
    }
    if (b.type !== 'list') return '';
    const tight = b.items.every((item) => item.blocks.every((x, n) => (n ? x.type === 'list' : x.type === 'paragraph' || x.type === 'heading')));
    const items = b.items.map((item, n) => {
      const mark = b.ordered ? `${b.start + n}. ` : '- ', text = md(item.blocks, pictures);
      return mark + (item.done === undefined ? '' : item.done ? '[x] ' : '[ ] ') + (tight ? text.replace(/\n\n/g, '\n') : text).replace(/\n(?=[^\n])/g, '\n' + ' '.repeat(mark.length));
    }).join(tight ? '\n' : '\n\n');
    // Two lists in a row would become one.
    const before = list[i - 1] as List | undefined;
    return before?.type === 'list' && before.ordered === b.ordered ? '<!-- -->\n\n' + items : items;
  }).filter(Boolean).join('\n\n');
}
export function toMarkdown(list: Block[]): string {
  const pictures: string[] = [], text = md(list, pictures);
  return text + '\n' + pictures.map((src, i) => `\n[image${i + 1}]: <${src}>\n`).join('');
}

// To HTML.
const elements = { link: 'a', bold: 'strong', italic: 'em', underline: 'u', strike: 's', sub: 'sub', sup: 'sup' };
function htmlRuns(runs: Run[], print: boolean): string {
  return marked(runs, (r) => {
    if (r.image) {
      if (print && !/^data:image\//i.test(r.image.src)) return escape(r.image.alt);
      const size = (['width', 'height'] as const).map((k) => (r.image![k] ? ` ${k}="${Math.round(r.image![k]!)}"` : '')).join('');
      return `<img src="${escape(r.image.src)}" alt="${escape(r.image.alt)}"${size}>`;
    }
    const s = escape(r.text).replace(/\n/g, '<br>');
    return r.code ? `<code>${s}</code>` : s;
  }, (mark, s, [{ link }]) => {
    if (mark !== 'link') return `<${elements[mark]}>${s}</${elements[mark]}>`;
    const href = print ? absolute(link) : link;
    return href ? `<a href="${escape(href)}">${s}</a>` : s;
  });
}
const side = (a?: Align) => (a ? ` style="text-align:${a}"` : '');
/** For print: nothing that lies outside the file. */
export const htmlBlocks = (list: Block[], print = false): string => list.map((b): string => {
  switch (b.type) {
    case 'paragraph': return `<p${side(b.align)}>${htmlRuns(b.runs, print)}</p>`;
    case 'heading': return `<h${b.level}${side(b.align)}>${htmlRuns(b.runs, print)}</h${b.level}>`;
    case 'code': return `<pre><code>${escape(b.text)}</code></pre>`;
    case 'quote': return `<blockquote>\n${htmlBlocks(b.blocks, print)}\n</blockquote>`;
    case 'rule': return '<hr>';
    case 'break': return '<div class="break"></div>';
    case 'table': return htmlTable(b, print);
    case 'list': {
      const items = b.items.map((item) => {
        const [first, ...rest] = item.blocks, box = item.done === undefined ? '' : `<input type="checkbox" disabled${item.done ? ' checked' : ''}> `;
        return `<li${box && ' class="task"'}>${box}${first?.type === 'paragraph' ? htmlRuns(first.runs, print) + (rest.length ? '\n' + htmlBlocks(rest, print) + '\n' : '') : '\n' + htmlBlocks(item.blocks, print) + '\n'}</li>`;
      });
      return `<${b.ordered ? `ol${b.start === 1 ? '' : ` start="${b.start}"`}` : 'ul'}>\n${items.join('\n')}\n</${b.ordered ? 'ol' : 'ul'}>`;
    }
  }
}).join('\n');
const PART = 400;
function htmlTable(t: Table, print: boolean): string {
  const rows = t.rows.map((r, y) => `<tr>${r.map((c) => {
    const tag = t.head && !y ? 'th' : 'td';
    return `<${tag}${c.cols ? ` colspan="${c.cols}"` : ''}${c.rows ? ` rowspan="${c.rows}"` : ''}${side(c.align)}>${htmlRuns(c.runs, print)}</${tag}>`;
  }).join('')}</tr>`);
  const head = t.head ? `<thead>\n${rows.shift()}\n</thead>\n` : '', whole = (list: string[], attrs = '', columns = '') => `<table${attrs}>\n${columns}${head}<tbody>\n${list.join('\n')}\n</tbody>\n</table>`;
  if (!print || rows.length <= PART || t.rows.some((r) => r.some((c) => c.rows))) return whole(rows);
  // Browsers take minutes for the pages of a very long table, so it goes in parts that look like one.
  const widths: number[] = [];
  for (const r of t.rows.slice(0, 2000)) { let x = 0; for (const c of r) { if (!c.cols) widths[x] = Math.min(50, Math.max(widths[x] ?? 4, plainText(c.runs).length + 2)); x += c.cols ?? 1; } }
  const sum = Array.from(widths, (w) => w ?? 4).reduce((a, b) => a + b, 0), columns = `<colgroup>${Array.from(widths, (w) => `<col style="width:${(((w ?? 4) * 100) / sum).toFixed(2)}%">`).join('')}</colgroup>\n`;
  return Array.from({ length: Math.ceil(rows.length / PART) }, (_, i) => whole(rows.slice(i * PART, (i + 1) * PART), ' class="part"', columns)).join('\n');
}
const css = `body{font:16px/1.6 system-ui,sans-serif;max-width:46rem;margin:2rem auto;padding:0 1rem;overflow-wrap:break-word}
p,td,th{white-space:pre-wrap}p,h1,h2,h3,h4,h5,h6,li,td,th{unicode-bidi:plaintext;text-align:start}
table{border-collapse:collapse;margin:1rem 0}td,th{border:1px solid #ccc;padding:.3rem .6rem;vertical-align:top}th{background:#f4f4f4}
img{max-width:100%;height:auto}pre{white-space:pre-wrap;background:#f6f6f6;padding:.7rem .9rem;border-radius:.3rem}code{font-family:ui-monospace,Consolas,monospace;font-size:.92em}
blockquote{margin:1rem 0;padding-left:1rem;border-left:3px solid #ccc}hr{border:0;border-top:1px solid #ccc}.task{list-style:none;margin-left:-1.3rem}`;
export const htmlPage = (title: string, body: string, style = css, head = '') => `<!doctype html>\n<html>\n<head>\n<meta charset="utf-8">${head}\n<title>${escape(title)}</title>\n<style>\n${style}\n</style>\n</head>\n<body>\n${body}\n</body>\n</html>\n`;
export const toHtml = (title: string, list: Block[]) => htmlPage(title, htmlBlocks(list));
