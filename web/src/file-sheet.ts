// The grid an XLSX file opens in: pick a cell, write its value or formula in the line above.
import { sheetModel, type Edit } from './file-sheet-model';
import { locale, t } from './i18n';
import { colName, colNumber, editText, formatValue, typedValue } from './sheet';
import { esc } from './ui';

const ROWS = 100;
const MAX_COLS = 256;

export async function mountSheet(host: HTMLElement, blob: Blob, readOnly: boolean, onChange: (dirty: boolean) => void) {
  const model = await sheetModel(blob);
  let sheet = Math.max(0, model.sheets.findIndex((s) => !s.hidden));
  let start = 1;
  let at = { row: 1, col: 1 };
  const undo: { sheet: number; row: number; col: number; edit: Edit | undefined }[] = [];
  host.classList.add('sheet');
  host.innerHTML = `<div class="sheet-line"><input class="sheet-at" aria-label="A1" autocomplete="off" spellcheck="false">
      <input class="sheet-input" autocomplete="off" spellcheck="false" aria-label="${esc(t('files.formul'))}" placeholder="${esc(t('files.formul'))}" ${readOnly ? 'readonly' : ''}></div>
    <div class="sheet-grid" tabindex="0" role="grid" translate="no"></div>
    <p class="sheet-note" hidden>${esc(t('files.excel_hesaplar'))}</p>
    <div class="sheet-foot"><div class="sheet-tabs" role="tablist"></div>
      <div class="sheet-pager"><button type="button" class="btn small" data-prev aria-label="${esc(t('calendar.onceki'))}">‹</button><span></span>
      <button type="button" class="btn small" data-next aria-label="${esc(t('calendar.sonraki'))}">›</button></div></div>`;
  const el = <T extends HTMLElement>(q: string) => host.querySelector<T>(q)!;
  const [name, line, grid, note, tabs, pager] = [el<HTMLInputElement>('.sheet-at'), el<HTMLInputElement>('.sheet-input'),
    el('.sheet-grid'), el('.sheet-note'), el('.sheet-tabs'), el('.sheet-pager')];

  const size = () => ({ rows: model.sheets[sheet].rows + (readOnly ? 0 : 20), cols: Math.min(MAX_COLS, model.sheets[sheet].cols + (readOnly ? 0 : 3)) });
  const raw = () => {
    const c = model.cell(sheet, at.row, at.col);
    return !c ? '' : c.formula !== null ? `=${c.formula}` : editText(c.value, model.formatOf(c), locale());
  };

  function paint() {
    const s = model.sheets[sheet];
    const { rows, cols } = size();
    const last = Math.min(rows, start + ROWS - 1);
    const covered = new Set<string>();
    const spans = new Map<string, string>();
    for (const m of s.merges) {
      const top = Math.max(m.top, start);
      if (m.bottom < start || top > last) continue;
      for (let r = top; r <= Math.min(m.bottom, last); r++) for (let c = m.left; c <= Math.min(m.right, cols); c++) covered.add(`${r},${c}`);
      covered.delete(`${top},${m.left}`);
      spans.set(`${top},${m.left}`, ` rowspan="${Math.min(m.bottom, last) - top + 1}" colspan="${Math.min(m.right, cols) - m.left + 1}"`);
    }
    const width = (c: number) => { const w = s.widths.get(c); return w === 0 ? 0 : Math.round(Math.min(60, Math.max(4, w ?? 9)) * 7.5 + 8); };
    let html = `<table><colgroup><col style="width:44px">${Array.from({ length: cols }, (_, i) => `<col style="width:${width(i + 1)}px">`).join('')}</colgroup>
      <thead><tr><th></th>${Array.from({ length: cols }, (_, i) => `<th>${colName(i + 1)}</th>`).join('')}</tr></thead><tbody>`;
    let stale = false;
    for (let r = start; r <= last; r++) {
      html += `<tr><th>${r}</th>`;
      for (let c = 1; c <= cols; c++) {
        if (covered.has(`${r},${c}`)) continue;
        const cell = model.cell(sheet, r, c);
        stale ||= !!cell?.stale;
        const text = cell ? (cell.stale ? '≈' : formatValue(cell.value, model.formatOf(cell), locale())) : '';
        const cls = [typeof cell?.value === 'number' && !cell.stale ? 'n' : '', cell?.fixed ? 'fixed' : '', cell?.formula != null ? 'f' : '',
          model.editOf(sheet, r, c) ? 'changed' : '', r === at.row && c === at.col ? 'on' : ''].filter(Boolean).join(' ');
        html += `<td data-r="${r}" data-c="${c}"${spans.get(`${r},${c}`) ?? ''}${cls ? ` class="${cls}"` : ''}>${esc(text)}</td>`;
      }
      html += '</tr>';
    }
    grid.innerHTML = `${html}</tbody></table>`;
    note.hidden = !stale;
    tabs.innerHTML = model.sheets.map((x, i) => (x.hidden ? '' : `<button type="button" role="tab" aria-selected="${i === sheet}" data-sheet="${i}">${esc(x.name)}</button>`)).join('');
    pager.hidden = rows <= ROWS;
    pager.querySelector('span')!.textContent = `${start}–${last} / ${rows}`;
    pager.querySelector<HTMLButtonElement>('[data-prev]')!.disabled = start === 1;
    pager.querySelector<HTMLButtonElement>('[data-next]')!.disabled = last >= rows;
  }
  function choose(row: number, col: number, focusGrid = true) {
    const { rows, cols } = size();
    at = { row: Math.min(Math.max(1, row), rows), col: Math.min(Math.max(1, col), cols) };
    const page = Math.floor((at.row - 1) / ROWS) * ROWS + 1;
    if (page !== start) { start = page; paint(); }
    grid.querySelector('td.on')?.classList.remove('on');
    const td = grid.querySelector<HTMLElement>(`td[data-r="${at.row}"][data-c="${at.col}"]`);
    td?.classList.add('on');
    td?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    name.value = colName(at.col) + at.row;
    line.value = raw();
    line.readOnly = readOnly || !!model.cell(sheet, at.row, at.col)?.fixed;
    if (focusGrid) grid.focus({ preventScroll: true });
  }
  function commit(text = line.value) {
    if (line.readOnly || text === raw()) return;
    const typed = typedValue(text, model.formatOf(model.cell(sheet, at.row, at.col)), locale());
    undo.push({ sheet, ...at, edit: model.editOf(sheet, at.row, at.col) });
    model.set(sheet, at.row, at.col, typed && typeof typed === 'object' && 'formula' in typed ? typed : { value: typed });
    onChange(true);
    redraw();
  }
  /** Values change all over the sheet; where it is scrolled to stays. */
  function redraw() {
    const [x, y] = [grid.scrollLeft, grid.scrollTop];
    paint();
    grid.scrollTo(x, y);
  }

  grid.addEventListener('click', (e) => {
    const td = (e.target as HTMLElement).closest<HTMLElement>('td');
    if (td) choose(Number(td.dataset.r), Number(td.dataset.c));
  });
  grid.addEventListener('dblclick', () => { if (!line.readOnly) { line.focus(); line.setSelectionRange(line.value.length, line.value.length); } });
  grid.addEventListener('keydown', (e) => {
    const moves: Record<string, [number, number]> = {
      ArrowDown: [1, 0], ArrowUp: [-1, 0], ArrowRight: [0, 1], ArrowLeft: [0, -1], Enter: [1, 0], PageDown: [20, 0], PageUp: [-20, 0],
    };
    const ctrl = e.ctrlKey || e.metaKey;
    if (ctrl && e.key.toLowerCase() === 'z' && !e.shiftKey) {
      const last = undo.pop();
      e.preventDefault();
      if (!last) return;
      model.set(last.sheet, last.row, last.col, last.edit);
      sheet = last.sheet;
      onChange(undo.length > 0);
      redraw();
      return choose(last.row, last.col);
    }
    if (ctrl && e.key.toLowerCase() === 'c') return void navigator.clipboard?.writeText(grid.querySelector('td.on')?.textContent ?? '').catch(() => {});
    if (ctrl || e.altKey) return;
    if (moves[e.key]) { e.preventDefault(); return choose(at.row + moves[e.key][0], at.col + moves[e.key][1]); }
    if (line.readOnly) return;
    if (e.key === 'F2') { e.preventDefault(); line.focus(); }
    else if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); commit(''); choose(at.row, at.col); }
    // The key itself lands in the line, which has the focus by then.
    else if (e.key.length === 1) { line.value = ''; line.focus(); }
  });
  grid.addEventListener('paste', (e) => {
    const text = e.clipboardData?.getData('text/plain').replace(/\r?\n$/, '');
    if (readOnly || text === undefined) return;
    e.preventDefault();
    const from = { ...at };
    text.split(/\r?\n/).slice(0, 200).forEach((row, r) => row.split('\t').forEach((value, c) => {
      at = { row: from.row + r, col: from.col + c };
      if (at.col > 16384 || model.cell(sheet, at.row, at.col)?.fixed) return;
      line.readOnly = false;
      commit(value);
    }));
    choose(from.row, from.col);
  });
  line.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === 'Tab') {
      if (e.isComposing) return;
      e.preventDefault();
      const next = e.key === 'Enter' ? { row: at.row + (e.shiftKey ? -1 : 1), col: at.col } : { row: at.row, col: at.col + (e.shiftKey ? -1 : 1) };
      commit();
      choose(next.row, next.col);
    } else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); choose(at.row, at.col); }
  });
  // Leaving the line keeps what was written, like clicking another cell in a spreadsheet.
  line.addEventListener('change', () => commit());
  name.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter') return;
    const m = /^([A-Z]{1,3})(\d+)$/i.exec(name.value.trim());
    if (m) choose(Number(m[2]), colNumber(m[1]));
  });
  host.addEventListener('click', (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>('button');
    if (!b) return;
    if (b.dataset.sheet) { sheet = Number(b.dataset.sheet); start = 1; paint(); choose(1, 1); }
    if ('prev' in b.dataset) choose(start - ROWS, at.col);
    if ('next' in b.dataset) choose(start + ROWS, at.col);
  });
  paint();
  choose(1, 1, false);
  return {
    /** Also takes in a cell still being written. */
    exportBlob() { commit(); return model.exportBlob(); },
  };
}
