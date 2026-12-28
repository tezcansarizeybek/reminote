import { strToU8, unzipSync, zipSync } from 'fflate';

const nodes = (root: Document | Element, tag: string) =>
  Array.from(root.getElementsByTagNameNS('*', tag));
/** Put around a text's number in the copy the page is drawn from, to find it again on the page. */
export const MARK = ['\ue000', '\ue001'];

export async function officeModel(blob: Blob, format: string) {
  let budget = 64 * 1024 * 1024;
  const entries = unzipSync(new Uint8Array(await blob.arrayBuffer()), {
    filter(file) {
      if ((budget -= file.originalSize) < 0) throw new Error('Office > 64 MiB');
      return true;
    },
  });
  function read(path: string) {
    const xml = new TextDecoder('utf-8', { fatal: true }).decode(entries[path]);
    if (/<!DOCTYPE/i.test(xml)) throw new Error('DOCTYPE');
    const doc = new DOMParser().parseFromString(xml, 'application/xml');
    if (nodes(doc, 'parsererror').length) throw new Error(path);
    return doc;
  }

  const fields: { label: string; original: string; value: string }[] = [];
  const pattern = format === 'docx' ? /^word\/(document|header\d+|footer\d+)\.xml$/
    : /^ppt\/slides\/slide\d+\.xml$/;
  const paths = Object.keys(entries).filter(p => pattern.test(p)).sort((a, b) => a.localeCompare(b, 'en', { numeric: true }));

  // Replay edits against fresh XML so a failed save can be retried or reverted.
  function visit(exporting: boolean, marked = false) {
    const output = { ...entries };
    let index = 0;
    for (const path of paths) {
      const doc = read(path);
      const part = path.split('/').pop()!.slice(0, -4);
      let changed = false;
      function field(el: Element, label: string) {
        const original = el.textContent ?? '';
        if (!exporting) {
          if (fields.length >= 30000) throw new Error('Office > 30000');
          fields.push({ label, original, value: original });
          return;
        }
        let { value } = fields[index++];
        if (marked) value = MARK[0] + (index - 1) + MARK[1] + value;
        if (value === original) return;
        if (/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/.test(value)) throw new Error(label);
        el.textContent = value;
        // Slides keep their spaces without being told, and do not allow the attribute.
        if (format === 'docx' && value.trim() !== value) el.setAttributeNS('http://www.w3.org/XML/1998/namespace', 'xml:space', 'preserve');
        changed = true;
      }
      let run = 0;
      for (const text of nodes(doc, 't')) {
        if (text.parentElement?.localName === 'r' && /\/(wordprocessingml|drawingml)\/(?:2006\/)?main$/.test(text.namespaceURI ?? '')) {
          field(text, part + ' · ' + ++run);
        }
      }
      if (changed) output[path] = strToU8(new XMLSerializer().serializeToString(doc));
    }
    return output;
  }
  visit(false);
  return {
    fields,
    exportBlob(marked = false) {
      return new Blob([new Uint8Array(zipSync(visit(true, marked), { level: marked ? 0 : 6 }))], { type: blob.type });
    },
  };
}
