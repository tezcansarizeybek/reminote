// E-books: the chapters in reading order.
import { damaged, decode, pictureUrl, unpack, within, type Block } from './island-doc-model.ts';
import { fromHtml } from './island-doc-markup.ts';
import { all, child, nodes, parse } from './island-doc-xml.ts';

export function fromEpub(bytes: Uint8Array): Block[] {
  const files = unpack(bytes, (n) => /\.(x?html?|xml|opf|png|jpe?g|gif|svg|webp)$/i.test(n));
  const folder = (name: string) => name.slice(0, Math.max(0, name.lastIndexOf('/')));
  const path = (from: string, href: string) => { try { return within(folder(from), decodeURIComponent(href.replace(/[?#].*/, ''))); } catch { return href; } };
  const container = files['META-INF/container.xml'], opf = container && all(parse(decode(container)), 'rootfile').next().value?.attrs['full-path'];
  if (!opf || !files[opf]) throw damaged();
  const book = parse(decode(files[opf])), parts = new Map(nodes(child(book, 'manifest'), 'item').map((i) => [i.attrs.id, path(opf, i.attrs.href ?? '')]));
  const chapters = nodes(child(book, 'spine'), 'itemref').filter((i) => i.attrs.linear !== 'no').flatMap(({ attrs }) => {
    const name = parts.get(attrs.idref) ?? '';
    const blocks = files[name] ? fromHtml(decode(files[name]), (src) => { const at = path(name, src); return /^data:/.test(src) ? src : pictureUrl(at, files[at]); }, 'xhtml') : [];
    return blocks.length ? [blocks] : [];
  });
  if (!chapters.length) throw damaged();
  return chapters.flatMap((c, i): Block[] => (i ? [{ type: 'break' }, ...c] : c));
}
