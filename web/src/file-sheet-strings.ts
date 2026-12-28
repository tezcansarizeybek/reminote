// The full editor's converter gives every text of a row the first one's value when texts stand in the cells
// themselves (t="inlineStr", as this app's own sheets and many exporters write them). It reads them well from
// the workbook's shared list, so that is where they go before it sees the file.
import { strFromU8, strToU8, unzipSync, zipSync } from 'fflate';

const TYPE = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings';
const MAIN = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main';

export function shareInlineStrings(bytes: Uint8Array): Uint8Array {
  const files = unzipSync(bytes);
  const names = Object.keys(files);
  const added: string[] = [];
  const listName = names.find((n) => /(^|\/)sharedStrings\.xml$/i.test(n));
  const list = listName ? strFromU8(files[listName]) : '';
  let next = list.match(/<(?:\w+:)?si[\s/>]/g)?.length ?? 0;

  for (const name of names) {
    if (!/(^|\/)worksheets\/[^/]+\.xml$/i.test(name)) continue;
    const xml = strFromU8(files[name]);
    if (!/inlineStr/.test(xml)) continue;
    files[name] = strToU8(xml
      .replace(/(<(?:\w+:)?c\b[^>]*?)\s+t=(["'])inlineStr\2([^>]*\/>)/g, '$1$3')
      .replace(/<((?:\w+:)?)c\b([^>]*?)\s+t=(["'])inlineStr\3([^>]*)>([\s\S]*?)<\/\1c>/g, (_, p: string, before: string, _q, after: string, inside: string) => {
        const text = new RegExp(`<${p}is(?:\\s[^>]*)?(?:/>|>([\\s\\S]*?)</${p}is>)`).exec(inside);
        if (!text) return `<${p}c${before}${after}>${inside}</${p}c>`;
        // Names in the list carry no prefix, whatever the sheet's own.
        added.push(`<si>${(text[1] ?? '').replace(/(<\/?)\w+:/g, '$1') || '<t/>'}</si>`);
        return `<${p}c${before} t="s"${after}>${inside.replace(text[0], () => `<${p}v>${next++}</${p}v>`)}</${p}c>`;
      }));
  }
  if (!added.length) return bytes;

  if (listName) {
    const prefix = /<((?:\w+:)?)sst\b/.exec(list)?.[1];
    if (prefix === undefined) throw new Error('sharedStrings');
    const items = prefix ? added.join('').replace(/(<\/?)(?=\w)/g, `$1${prefix}`) : added.join('');
    const open = list.replace(new RegExp(`(<${prefix}sst\\b[^>]*?)\\s*/>`), `$1></${prefix}sst>`)
      .replace(/(<(?:\w+:)?sst\b[^>]*>)/, (tag) => tag.replace(/\s(?:uniqueCount|count)=(["']).*?\1/g, ''));
    const end = open.lastIndexOf(`</${prefix}sst>`);
    if (end < 0) throw new Error('sharedStrings');
    files[listName] = strToU8(open.slice(0, end) + items + open.slice(end));
  } else {
    const rels = names.find((n) => /(^|\/)_rels\/workbook[^/]*\.xml\.rels$/i.test(n));
    if (!rels || !files['[Content_Types].xml']) throw new Error('workbook');
    const path = `${rels.replace(/_rels\/[^/]+$/, '')}sharedStrings.xml`;
    const append = (name: string, tag: string, item: string) => {
      const xml = strFromU8(files[name]);
      const end = xml.lastIndexOf(`</${tag}>`);
      if (end < 0) throw new Error(name);
      files[name] = strToU8(xml.slice(0, end) + item + xml.slice(end));
    };
    append(rels, 'Relationships', `<Relationship Id="rIdSharedStrings" Type="${TYPE}" Target="sharedStrings.xml"/>`);
    append('[Content_Types].xml', 'Types', `<Override PartName="/${path}" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>`);
    files[path] = strToU8(`<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<sst xmlns="${MAIN}">${added.join('')}</sst>`);
  }
  return zipSync(files, { level: 1 });
}
