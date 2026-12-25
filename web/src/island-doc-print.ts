// One self-contained page of HTML for the browser that prints a document to PDF.
import { absolute, damaged, escape, type Block } from './island-doc-model.ts';
import { htmlBlocks, htmlPage } from './island-doc-markup.ts';
import { isNode, parse, type Node } from './island-doc-xml.ts';

// Nothing runs and nothing is loaded, whatever got through.
const POLICY = '\n<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; img-src data:; font-src data:; style-src \'unsafe-inline\'">';
const css = (wide: boolean, size: number) => `@page{size:A4${wide ? ' landscape' : ''};margin:${wide ? '14mm 12mm' : '20mm 18mm'}}
*{box-sizing:border-box}html{-webkit-print-color-adjust:exact;print-color-adjust:exact}
body{margin:0;font:11pt/1.5 "Segoe UI","Helvetica Neue","Noto Sans",Arial,sans-serif;color:#1a1a1a;overflow-wrap:break-word}
p,h1,h2,h3,h4,h5,h6,li,td,th{unicode-bidi:plaintext;text-align:start}p,td,th{white-space:pre-wrap}p{margin:0 0 .7em;orphans:2;widows:2}
h1,h2,h3,h4,h5,h6{margin:1.1em 0 .45em;line-height:1.25;break-after:avoid;break-inside:avoid}h1{font-size:20pt}h2{font-size:16pt}h3{font-size:13.5pt}h4,h5,h6{font-size:11.5pt}
body>:first-child,.break+*{margin-top:0}ul,ol{margin:0 0 .7em;padding-left:1.7em}li{margin:.15em 0}li>ul,li>ol{margin-bottom:0}.task{list-style:none;margin-left:-1.4em}
table{border-collapse:collapse;margin:.6em 0 1em;max-width:100%;font-size:${size}pt;line-height:1.35}thead{display:table-header-group}tr{break-inside:avoid}
table.part{table-layout:fixed;width:100%;margin:0 0 -.5pt}td:empty::after{content:"\\a0"}td,th{border:.5pt solid #bbb;padding:.28em .55em;vertical-align:top}th{background:#f0f0f0;font-weight:600}
img{max-width:100%;max-height:240mm;height:auto;break-inside:avoid}pre{white-space:pre-wrap;background:#f5f5f5;padding:.6em .8em;font-size:9.5pt;line-height:1.4}
code,.mono{font-family:Consolas,Menlo,"DejaVu Sans Mono",monospace;font-size:.93em}pre code{font-size:1em}
blockquote{margin:0 0 .7em;padding-left:.9em;border-left:2pt solid #ccc;color:#444}hr{border:0;border-top:.5pt solid #bbb;margin:1em 0}a{color:#0b57d0}.break{break-after:page}`;

export function printable(title: string, blocks: Block[], mono = false): string {
  let columns = 0, longest = 0;
  const measure = (list: Block[]) => {
    for (const b of list) {
      if (b.type === 'table') for (const r of b.rows.slice(0, 300)) {
        columns = Math.max(columns, r.reduce((n, c) => n + (c.cols ?? 1), 0));
        longest = Math.max(longest, r.reduce((n, c) => n + Math.min(40, c.runs.reduce((m, x) => m + x.text.length, 0)) + 2, 0));
      }
    }
  };
  measure(blocks);
  // A wide table gets the long side of the page, and smaller letters when that is not enough.
  const wide = columns > 10 || longest > 100, size = columns > 24 ? 5 : columns > 16 ? 6 : columns > 11 || longest > 200 ? 7.5 : 9.5, body = htmlBlocks(blocks, true);
  return htmlPage(title, mono ? `<div class="mono">\n${body}\n</div>` : body, css(wide, size), POLICY);
}

const gone = new Set('script noscript iframe frame frameset object embed applet link base meta template audio video source track portal'.split(' '));
const empty = new Set('area br col hr img input wbr'.split(' '));
const local = (s: string) => s.replace(/@import[^;]*;?/gi, '').replace(/url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*))\s*\)/gi, (all, a, b, c) => (/^\s*data:(image|font|application\/(x-)?font)/i.test(a ?? b ?? c) ? all : 'none'));
/** A web page keeps its own look, without scripts and without anything outside the file. */
export function printableWeb(title: string, html: string): string {
  let named = '', styles = '';
  const write = (n: Node | string): string => {
    if (!isNode(n)) return escape(n);
    if (gone.has(n.name) || !/^[a-z][\w:-]*$/.test(n.name)) return '';
    if (n.name === 'style') { styles += local(n.children.join('')).replace(/<\//g, '<\\/') + '\n'; return ''; }
    if (n.name === 'title') { named ||= n.children.join('').trim(); return ''; }
    const attrs = Object.entries(n.attrs).map(([k, v]) => {
      if (!/^[a-z][\w:-]*$/.test(k) || /^(on|srcset$|ping$|action$|formaction$|background$|poster$|http-equiv$)/.test(k)) return '';
      if (k === 'style') v = local(v);
      else if (/(^|:)href$/.test(k)) { if (n.name === 'a' ? !absolute(v) : !v.startsWith('#')) return ''; }
      else if (k === 'src' && !/^data:image\//i.test(v)) return '';
      return ` ${k}="${escape(v)}"`;
    }).join('');
    const inside = n.children.map(write).join('');
    if (n.name === '' || n.name === 'head') return inside;
    // The classes of the page's own body and root may carry its look.
    if (n.name === 'html' || n.name === 'body') return `<div${attrs}>${inside}</div>`;
    return empty.has(n.name) ? `<${n.name}${attrs}>` : `<${n.name}${attrs}>${inside}</${n.name}>`;
  };
  const root = parse(html, 'html'), body = root.children.map(write).join('');
  if (!body.replace(/<(?!img)[^>]*>|\s/g, '')) throw damaged();
  return htmlPage(named || title, body, '@page{size:A4;margin:16mm 14mm}html{-webkit-print-color-adjust:exact;print-color-adjust:exact}body{font-family:"Segoe UI","Helvetica Neue",Arial,sans-serif;overflow-wrap:break-word}img{max-width:100%}thead{display:table-header-group}tr,img{break-inside:avoid}h1,h2,h3{break-after:avoid}\n' + styles, POLICY);
}
