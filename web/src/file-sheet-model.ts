// An XLSX workbook as cells: reads values, formulas and formats, works formulas out again after an edit
// and writes only what changed back into the original file.
import { strToU8, unzipSync, zipSync } from 'fflate';
import {
  CellError, colName, colNumber, evaluate, formatCode, formulaAreas, shiftFormula, type Area, type Value,
} from './sheet';

const MAIN = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main';
const nodes = (root: Document | Element, tag: string) => Array.from(root.getElementsByTagNameNS('*', tag));
const child = (root: Element, tag: string) => Array.from(root.children).find((el) => el.localName === tag);
const keyOf = (row: number, col: number) => row * 16384 + col - 1;
export const rowOf = (key: number) => Math.floor(key / 16384);
export const colOf = (key: number) => (key % 16384) + 1;

export type Cell = {
  value: Value;
  formula: string | null;
  style: number;
  /** Array formulas, data tables and table headings: changing them alone would break the file. */
  fixed: boolean;
  shared: boolean;
  /** Its inputs changed and the formula cannot be worked out here. */
  stale: boolean;
};
export type Sheet = {
  name: string; path: string; hidden: boolean;
  cells: Map<number, Cell>;
  rows: number; cols: number;
  widths: Map<number, number>;
  merges: { top: number; left: number; bottom: number; right: number }[];
};
export type Edit = { value: Value } | { formula: string };

const MAX_CELLS = 400_000;

export async function sheetModel(blob: Blob) {
  let budget = 64 * 1024 * 1024;
  const entries = unzipSync(new Uint8Array(await blob.arrayBuffer()), {
    filter(file) {
      if ((budget -= file.originalSize) < 0) throw new Error('Office > 64 MiB');
      return true;
    },
  });
  function read(path: string) {
    if (!entries[path]) throw new Error(path);
    const xml = new TextDecoder('utf-8', { fatal: true }).decode(entries[path]);
    if (/<!DOCTYPE/i.test(xml)) throw new Error('DOCTYPE');
    const doc = new DOMParser().parseFromString(xml, 'application/xml');
    if (nodes(doc, 'parsererror').length) throw new Error(path);
    return doc;
  }
  const resolve = (from: string, target: string) =>
    (target.startsWith('/') ? target.slice(1) : new URL(target, `http://x/${from}`).pathname.slice(1));
  const relsPath = (path: string) => path.replace(/([^/]+)$/, '_rels/$1.rels');
  const relations = (path: string) => (entries[relsPath(path)] ? nodes(read(relsPath(path)), 'Relationship') : [])
    .filter((r) => r.getAttribute('TargetMode') !== 'External')
    .map((r) => ({ id: r.getAttribute('Id')!, type: r.getAttribute('Type')!.split('/').pop()!, path: resolve(path, r.getAttribute('Target')!) }));

  const bookPath = relations('').find((r) => r.type === 'officeDocument')?.path ?? 'xl/workbook.xml';
  const book = read(bookPath);
  const bookRels = relations(bookPath);
  if (/^(1|true)$/.test(nodes(book, 'workbookPr')[0]?.getAttribute('date1904') ?? '')) throw new Error('Excel 1904');
  const part = (type: string) => bookRels.find((r) => r.type === type && entries[r.path])?.path;

  const plainText = (el: Element) => nodes(el, 't').filter((t) => t.parentElement?.localName !== 'rPh').map((t) => t.textContent ?? '').join('');
  const strings = part('sharedStrings') ? nodes(read(part('sharedStrings')!), 'si').map(plainText) : [];
  const formats: string[] = [];
  if (part('styles')) {
    const styles = read(part('styles')!);
    const custom = new Map(nodes(styles, 'numFmt').map((f) => [Number(f.getAttribute('numFmtId')), f.getAttribute('formatCode') ?? 'General']));
    for (const xf of Array.from(nodes(styles, 'cellXfs')[0]?.children ?? [])) formats.push(formatCode(Number(xf.getAttribute('numFmtId') ?? 0), custom));
  }

  /** Every cell with its place; files may leave `r` out, meaning the next one. */
  function* cellsOf(doc: Document): Generator<{ el: Element; row: number; col: number }> {
    let row = 0;
    for (const rowEl of nodes(doc, 'row')) {
      row = Number(rowEl.getAttribute('r')) || row + 1;
      let col = 0;
      for (const el of Array.from(rowEl.children)) {
        if (el.localName !== 'c') continue;
        const name = /^[A-Z]+/i.exec(el.getAttribute('r') ?? '')?.[0];
        col = name ? colNumber(name) : col + 1;
        yield { el, row, col };
      }
    }
  }
  const area = (ref: string) => {
    const [a, b = a] = ref.split(':').map((p) => { const m = /^\$?([A-Z]+)\$?(\d+)$/i.exec(p); return m ? { row: Number(m[2]), col: colNumber(m[1]) } : { row: 0, col: 0 }; });
    return { top: a.row, left: a.col, bottom: b.row, right: b.col };
  };

  let total = 0;
  const sheets: Sheet[] = [];
  for (const s of nodes(book, 'sheet')) {
    const rid = Array.from(s.attributes).find((a) => a.localName === 'id' && a.prefix)?.value;
    const rel = bookRels.find((r) => r.id === rid);
    if (rel?.type !== 'worksheet') continue;
    const doc = read(rel.path);
    const sheet: Sheet = {
      name: s.getAttribute('name') ?? '', path: rel.path, hidden: !['visible', null].includes(s.getAttribute('state')),
      cells: new Map(), rows: 1, cols: 1, widths: new Map(), merges: nodes(doc, 'mergeCell').map((m) => area(m.getAttribute('ref') ?? '')),
    };
    const masters = new Map<string, { text: string; row: number; col: number }>();
    const arrays: ReturnType<typeof area>[] = [];
    for (const { el, row, col } of cellsOf(doc)) {
      if (++total > MAX_CELLS) throw new Error(`Excel > ${MAX_CELLS}`);
      const raw = child(el, 'v')?.textContent ?? null;
      const type = el.getAttribute('t') ?? 'n';
      const f = child(el, 'f');
      const kind = f?.getAttribute('t') ?? 'normal';
      let value: Value = null;
      if (type === 'inlineStr') { const is = child(el, 'is'); value = is ? plainText(is) : ''; }
      else if (raw !== null) {
        value = type === 's' ? strings[Number(raw)] ?? '' : type === 'b' ? raw === '1' || raw === 'true' : type === 'e' ? new CellError(raw)
          : type === 'n' ? (raw.trim() === '' || !Number.isFinite(Number(raw)) ? null : Number(raw)) : raw;
      }
      let formula = f ? f.textContent ?? '' : null;
      if (f && kind === 'shared') {
        const si = f.getAttribute('si') ?? '';
        if (formula) masters.set(si, { text: formula, row, col });
        else {
          const m = masters.get(si);
          try { formula = m ? shiftFormula(m.text, row - m.row, col - m.col) : ''; } catch { formula = ''; }
        }
      }
      if (f && kind === 'array' && f.getAttribute('ref')) arrays.push(area(f.getAttribute('ref')!));
      const style = Number(el.getAttribute('s') ?? 0);
      if (value === null && formula === null && !style) continue;
      sheet.cells.set(keyOf(row, col), {
        value, formula, style, fixed: !!f && (kind === 'array' || kind === 'dataTable' || !formula), shared: kind === 'shared', stale: false,
      });
      if (value !== null || formula !== null) { sheet.rows = Math.max(sheet.rows, row); sheet.cols = Math.max(sheet.cols, col); }
    }
    for (const c of nodes(doc, 'col')) {
      const width = Number(c.getAttribute('width')) || 0;
      for (let i = Number(c.getAttribute('min')); i <= Math.min(Number(c.getAttribute('max')), 1024); i++) sheet.widths.set(i, /^(1|true)$/.test(c.getAttribute('hidden') ?? '') ? 0 : width);
    }
    // A table's headings are repeated in a file of their own.
    for (const r of relations(rel.path)) {
      if (r.type !== 'table' || !entries[r.path]) continue;
      const table = read(r.path).documentElement;
      const at = area(table.getAttribute('ref') ?? '');
      if (table.getAttribute('headerRowCount') !== '0') arrays.push({ ...at, bottom: at.top });
      if (Number(table.getAttribute('totalsRowCount') ?? 0)) arrays.push({ ...at, top: at.bottom });
    }
    for (const a of arrays) for (const [key, cell] of sheet.cells) {
      if (rowOf(key) >= a.top && rowOf(key) <= a.bottom && colOf(key) >= a.left && colOf(key) <= a.right) cell.fixed = true;
    }
    sheets.push(sheet);
  }
  if (!sheets.length) throw new Error('xlsx');

  const original = sheets.map((s) => new Map([...s.cells].map(([k, c]) => [k, { ...c }])));
  const edited = sheets.map(() => new Map<number, Edit>());
  const byName = new Map(sheets.map((s, i) => [s.name.toLowerCase(), i]));

  /** Works out again every formula that an edit reaches; all others keep the value they were saved with. */
  function recalculate() {
    const now = new Date();
    sheets.forEach((s, i) => {
      for (const [key, was] of original[i]) { const c = s.cells.get(key); if (c && !edited[i].has(key)) Object.assign(c, was); }
    });
    // Some programs save formulas without their results: those are worked out from the start.
    const unsolved = (i: number, key: number) => { const c = original[i].get(key); return c?.formula != null && c.value === null; };
    if (!edited.some((e) => e.size) && !original.some((cells, i) => [...cells.keys()].some((k) => unsolved(i, k)))) return;
    const formulas = sheets.map((s) => [...s.cells].filter(([, c]) => c.formula !== null).map(([k]) => k).sort((a, b) => a - b));
    const reached = sheets.map(() => new Map<number, boolean>());
    const place = (a: Area, home: number) => (a.sheet === null ? home : byName.get(a.sheet.toLowerCase()) ?? -1);
    const isReached = (i: number, key: number): boolean => {
      if (edited[i].has(key)) return true;
      const c = sheets[i].cells.get(key);
      if (!c || c.formula === null) return false;
      if (unsolved(i, key)) return true;
      const known = reached[i].get(key);
      if (known !== undefined) return known;
      reached[i].set(key, false); // Circular references keep their saved values.
      const areas = c.formula ? formulaAreas(c.formula) : null;
      const hit = !areas || areas.some((a) => {
        const at = place(a, i);
        if (at < 0) return true;
        const inside = (k: number) => rowOf(k) >= a.top && rowOf(k) <= a.bottom && colOf(k) >= a.left && colOf(k) <= a.right;
        for (const k of edited[at].keys()) if (inside(k)) return true;
        if (a.top === a.bottom && a.left === a.right) return isReached(at, keyOf(a.top, a.left));
        return formulas[at].some((k) => inside(k) && isReached(at, k));
      });
      reached[i].set(key, hit);
      return hit;
    };
    const state = sheets.map(() => new Map<number, 'working' | 'done'>());
    const stuck = new Error('stale');
    const settle = (i: number, key: number): Value => {
      const c = sheets[i].cells.get(key);
      if (!c) return null;
      if (c.formula === null || !isReached(i, key)) return c.value;
      const at = state[i].get(key);
      if (at === 'working') throw stuck;
      if (at !== 'done') {
        state[i].set(key, 'working');
        try {
          c.value = evaluate(c.formula, {
            now,
            size: (name) => sheets[name === null ? i : byName.get(name.toLowerCase()) ?? i],
            cell: (r) => {
              const to = r.sheet === null ? i : byName.get(r.sheet.toLowerCase());
              if (to === undefined) throw stuck;
              return settle(to, keyOf(r.row, r.col));
            },
          });
          c.stale = false;
        } catch { c.stale = true; }
        state[i].set(key, 'done');
      }
      if (c.stale) throw stuck;
      return c.value;
    };
    formulas.forEach((keys, i) => keys.forEach((k) => { try { settle(i, k); } catch { /* Marked on the cell. */ } }));
  }

  recalculate();

  function set(index: number, row: number, col: number, edit: Edit | undefined) {
    const s = sheets[index];
    const key = keyOf(row, col);
    const was = original[index].get(key);
    if (!edit) {
      edited[index].delete(key);
      if (was) s.cells.set(key, { ...was }); else s.cells.delete(key);
    } else {
      edited[index].set(key, edit);
      s.cells.set(key, {
        value: 'value' in edit ? edit.value : null, formula: 'formula' in edit ? edit.formula : null,
        style: was?.style ?? 0, fixed: false, shared: false, stale: false,
      });
      s.rows = Math.max(s.rows, row);
      s.cols = Math.max(s.cols, col);
    }
    recalculate();
  }

  function exportBlob() {
    const output = { ...entries };
    if (!edited.some((e) => e.size)) return blob;
    sheets.forEach((s, i) => {
      const changed = new Map<number, Cell>();
      for (const key of edited[i].keys()) changed.set(key, s.cells.get(key)!);
      for (const [key, c] of s.cells) {
        if (c.formula === null || edited[i].has(key)) continue;
        const was = original[i].get(key)!;
        const same = c.value === was.value || (c.value instanceof CellError && was.value instanceof CellError && c.value.code === was.value.code);
        if (c.stale || !same) changed.set(key, c);
      }
      if (!changed.size) return;
      const doc = read(s.path);
      const make = (tag: string) => doc.createElementNS(MAIN, tag);
      const found = new Map([...cellsOf(doc)].map((c) => [keyOf(c.row, c.col), c.el]));
      // A shared formula is written once for many cells: after a change to one of them each gets its own.
      if ([...edited[i].keys()].some((k) => original[i].get(k)?.shared)) {
        for (const [key, el] of found) {
          const f = child(el, 'f');
          if (f?.getAttribute('t') !== 'shared') continue;
          ['t', 'si', 'ref'].forEach((a) => f.removeAttribute(a));
          f.textContent = original[i].get(key)?.formula ?? '';
        }
      }
      const data = nodes(doc, 'sheetData')[0];
      const rows = new Map<number, Element>();
      let last = 0;
      for (const el of nodes(data, 'row')) { last = Number(el.getAttribute('r')) || last + 1; el.setAttribute('r', String(last)); rows.set(last, el); }
      const cellIn = (row: number, col: number) => {
        let rowEl = rows.get(row);
        if (!rowEl) {
          rowEl = make('row');
          rowEl.setAttribute('r', String(row));
          const after = [...rows].filter(([r]) => r > row).sort(([a], [b]) => a - b)[0]?.[1] ?? null;
          data.insertBefore(rowEl, after);
          rows.set(row, rowEl);
        }
        rowEl.removeAttribute('spans');
        // Places are written out, so that a cell put in between moves none of the others.
        let at = 0;
        let before: Element | null = null;
        for (const el of Array.from(rowEl.children)) {
          if (el.localName !== 'c') continue;
          const name = /^[A-Z]+/i.exec(el.getAttribute('r') ?? '')?.[0];
          at = name ? colNumber(name) : at + 1;
          el.setAttribute('r', colName(at) + row);
          if (at > col && !before) before = el;
        }
        const el = make('c');
        el.setAttribute('r', colName(col) + row);
        rowEl.insertBefore(el, before);
        nodes(doc, 'dimension').forEach((d) => d.remove());
        return el;
      };
      for (const [key, c] of [...changed].sort(([a], [b]) => a - b)) {
        const known = found.get(key);
        if (!known && c.value === null && c.formula === null) continue;
        const el = known ?? cellIn(rowOf(key), colOf(key));
        const isEdit = edited[i].has(key);
        if (isEdit) {
          // Text in several styles keeps the first one.
          const keepRun = child(el, 'is')?.querySelector('rPr') ?? null;
          Array.from(el.children).filter((x) => x.localName !== 'extLst').forEach((x) => x.remove());
          el.removeAttribute('t');
          el.removeAttribute('cm');
          el.removeAttribute('vm');
          if (c.formula !== null) { const f = make('f'); f.textContent = c.formula; el.prepend(f); }
          else if (typeof c.value === 'string') {
            const is = make('is');
            const t = make('t');
            t.textContent = c.value.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\ufffe\uffff]/g, '');
            t.setAttributeNS('http://www.w3.org/XML/1998/namespace', 'xml:space', 'preserve');
            if (keepRun) { const r = make('r'); r.append(keepRun, t); is.append(r); } else is.append(t);
            el.setAttribute('t', 'inlineStr');
            el.prepend(is);
            continue;
          }
        }
        child(el, 'v')?.remove();
        el.removeAttribute('t');
        // A value that is no longer right is left out, so every program works it out.
        if (c.stale || c.value === null) continue;
        const v = make('v');
        if (typeof c.value === 'boolean') { el.setAttribute('t', 'b'); v.textContent = c.value ? '1' : '0'; }
        else if (c.value instanceof CellError) { el.setAttribute('t', 'e'); v.textContent = c.value.code; }
        else { if (typeof c.value === 'string') el.setAttribute('t', 'str'); v.textContent = String(c.value); }
        const f = child(el, 'f');
        if (f) f.after(v); else el.prepend(v);
      }
      output[s.path] = strToU8(new XMLSerializer().serializeToString(doc));
    });
    // Excel works everything out again on opening, and its list of formulas is rebuilt.
    const workbook = read(bookPath);
    let calc = nodes(workbook, 'calcPr')[0];
    if (!calc) {
      calc = workbook.createElementNS(MAIN, 'calcPr');
      const before = ['definedNames', 'externalReferences', 'functionGroups', 'sheets'].map((t) => child(workbook.documentElement, t)).find(Boolean)!;
      before.after(calc);
    }
    calc.setAttribute('fullCalcOnLoad', '1');
    output[bookPath] = strToU8(new XMLSerializer().serializeToString(workbook));
    const chain = part('calcChain');
    if (chain) {
      delete output[chain];
      const rels = read(relsPath(bookPath));
      nodes(rels, 'Relationship').filter((r) => r.getAttribute('Type')!.endsWith('/calcChain')).forEach((r) => r.remove());
      output[relsPath(bookPath)] = strToU8(new XMLSerializer().serializeToString(rels));
      const types = read('[Content_Types].xml');
      nodes(types, 'Override').filter((o) => o.getAttribute('PartName')?.slice(1) === chain).forEach((o) => o.remove());
      output['[Content_Types].xml'] = strToU8(new XMLSerializer().serializeToString(types));
    }
    return new Blob([new Uint8Array(zipSync(output, { level: 6 }))], { type: blob.type });
  }

  return {
    sheets,
    formatOf: (c: Cell | undefined) => formats[c?.style ?? 0] ?? 'General',
    cell: (index: number, row: number, col: number) => sheets[index].cells.get(keyOf(row, col)),
    editOf: (index: number, row: number, col: number) => edited[index].get(keyOf(row, col)),
    set,
    exportBlob,
  };
}
export type SheetModel = Awaited<ReturnType<typeof sheetModel>>;
