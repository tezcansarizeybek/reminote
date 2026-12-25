// A small reader for XML and for HTML as it is found in the wild.
import { damaged, plain } from './island-doc-model.ts';

export type Node = { name: string; attrs: Record<string, string>; children: (Node | string)[] };

const set = (s: string) => new Set(s.split(' '));
const empty = set('area base br col embed hr img input link meta param source track wbr');
const raw = set('script style textarea title xmp');
const block = set('address article aside blockquote center details div dl fieldset figure footer form h1 h2 h3 h4 h5 h6 header hr main nav ol p pre section table ul');
// What a tag closes when it opens, and what keeps it from looking further up.
const closes: Record<string, [Set<string>, Set<string>]> = {
  li: [set('li'), set('ul ol')], dt: [set('dt dd'), set('dl')], dd: [set('dt dd'), set('dl')], option: [set('option'), set('select')],
  td: [set('td th'), set('tr table')], th: [set('td th'), set('tr table')], tr: [set('tr'), set('table')],
  tbody: [set('tbody thead tfoot'), set('table')], thead: [set('tbody thead tfoot'), set('table')], tfoot: [set('tbody thead tfoot'), set('table')],
};
const scope = set('table td th li button caption');
const tables = set('table tbody thead tfoot tr td th');
const DEPTH = 250;

export const isNode = (n: Node | string | undefined): n is Node => typeof n === 'object';
export const child = (n: Node | undefined, name: string) => n?.children.find((c): c is Node => isNode(c) && c.name === name);
export const nodes = (n: Node | undefined, name?: string) => (n?.children ?? []).filter((c): c is Node => isNode(c) && (!name || c.name === name));
export function* all(n: Node | undefined, name: string): Generator<Node> {
  for (const c of nodes(n)) { if (c.name === name) yield c; yield* all(c, name); }
}
export const inner = (n: Node | string): string => (typeof n === 'string' ? n : n.children.map(inner).join(''));

/** Names lose their prefix in XML. In 'xhtml' a tag may close itself, which HTML ignores. */
export function parse(text: string, mode: 'xml' | 'html' | 'xhtml' = 'xml'): Node {
  const html = mode !== 'xml', root: Node = { name: '', attrs: {}, children: [] }, open = [root];
  const local = (s: string) => (html ? s.toLowerCase() : s.slice(s.indexOf(':') + 1));
  const add = (s: string) => { if (s) open.at(-1)!.children.push(s); };
  /** Closes the innermost of these, unless something that holds it in comes first. */
  const close = (wanted: Set<string>, stop?: Set<string>) => {
    for (let i = open.length - 1; i > 0; i--) {
      if (wanted.has(open[i].name)) { open.length = i; return; }
      if (stop?.has(open[i].name)) return;
    }
  };
  const after = (mark: string, from: number) => { const at = text.indexOf(mark, from); return at < 0 ? text.length : at + mark.length; };
  const attribute = /[\s/]*([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]*)))?/y;
  for (let i = 0; i < text.length;) {
    const lt = text.indexOf('<', i);
    if (lt < 0) { add(plain(text.slice(i))); break; }
    if (lt > i) add(plain(text.slice(i, lt)));
    if (text.startsWith('<!--', lt)) { i = after('-->', lt + 4); continue; }
    if (text.startsWith('<![CDATA[', lt)) { i = after(']]>', lt); add(text.slice(lt + 9, i - 3)); continue; }
    if (text[lt + 1] === '!' || text[lt + 1] === '?') { i = after('>', lt); continue; }
    if (text[lt + 1] === '/') {
      i = after('>', lt);
      const name = local(text.slice(lt + 2, i - 1).trim());
      if (html) name === 'br' ? open.at(-1)!.children.push({ name, attrs: {}, children: [] }) : close(new Set([name]), tables.has(name) ? undefined : new Set(['td', 'th'].filter((n) => n !== name)));
      else if (open.length < 2 || open.pop()!.name !== name) throw damaged();
      continue;
    }
    if (!/[a-z_]/i.test(text[lt + 1] ?? '')) { if (!html) throw damaged(); add('<'); i = lt + 1; continue; }
    const end = /[\s/>]/g;
    end.lastIndex = lt + 1;
    let at = end.exec(text)?.index ?? text.length;
    const node: Node = { name: local(text.slice(lt + 1, at)), attrs: {}, children: [] };
    for (;;) {
      attribute.lastIndex = at;
      const m = attribute.exec(text);
      if (!m) break;
      node.attrs[local(m[1])] ??= plain(m[2] ?? m[3] ?? m[4] ?? '');
      at = attribute.lastIndex;
    }
    i = after('>', at);
    const closed = mode !== 'html' && text[i - 2] === '/';
    if (html) {
      if (block.has(node.name)) close(set('p'), scope);
      const rule = closes[node.name];
      if (rule) close(...rule);
    }
    open.at(-1)!.children.push(node);
    if (closed || (html && empty.has(node.name))) continue;
    if (html && raw.has(node.name)) {
      const stop = new RegExp(`</${node.name}\\s*>`, 'gi');
      stop.lastIndex = i;
      const found = stop.exec(text), body = text.slice(i, found?.index);
      node.children.push(node.name === 'title' || node.name === 'textarea' ? plain(body) : body);
      i = found ? stop.lastIndex : text.length;
    } else if (open.length < DEPTH) open.push(node); else if (!html) throw damaged();
  }
  if (!html && (open.length > 1 || !nodes(root).length)) throw damaged();
  return html ? root : nodes(root)[0];
}
