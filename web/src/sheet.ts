// Spreadsheet formulas and number formats, without the DOM: file-sheet.ts reads and writes the workbook.
// Formulas are as they are stored in the file: English names, commas, A1 references.

export class CellError {
  readonly code: string;
  constructor(code: string) { this.code = code; }
}
/** A function or reference this engine does not know; the program that opens the file works it out. */
export class Unsupported extends Error {}
export type Value = number | string | boolean | null | CellError;
export type Ref = { sheet: string | null; row: number; col: number };
export type Area = { sheet: string | null; top: number; left: number; bottom: number; right: number };
export type Source = {
  cell(ref: Ref): Value;
  /** The last used row and column, for references to whole columns and rows. */
  size(sheet: string | null): { rows: number; cols: number };
  now?: Date;
};

const MAX_ROW = 1048576;
const MAX_COL = 16384;
/** More cells than this in one range are left to the program that opens the file. */
const MAX_AREA = 200_000;

export const colName = (col: number): string => (col > 26 ? colName(Math.floor((col - 1) / 26)) : '') + String.fromCharCode(65 + ((col - 1) % 26));
export const colNumber = (name: string) => [...name.toUpperCase()].reduce((n, ch) => n * 26 + ch.charCodeAt(0) - 64, 0);

// Reading a formula

type Kind = 'space' | 'number' | 'string' | 'error' | 'ref' | 'columns' | 'rows' | 'name' | 'op';
type Token = { kind: Kind; text: string; sheet: string | null; body: string };
const SHEET = String.raw`(?:'(?:[^']|'')+'|[\p{L}_][\p{L}\p{N}_.]*)!`;
const PATTERNS: [Kind, RegExp][] = [
  ['space', /\s+/uy],
  ['string', /"(?:[^"]|"")*"/uy],
  ['error', /#(?:REF!|N\/A|DIV\/0!|VALUE!|NAME\?|NUM!|NULL!)/uy],
  ['columns', new RegExp(`(?:${SHEET})?\\$?[A-Z]{1,3}:\\$?[A-Z]{1,3}(?![\\p{L}\\p{N}_(.])`, 'uiy')],
  ['rows', new RegExp(`(?:${SHEET})?\\$?\\d+:\\$?\\d+(?![\\p{L}\\p{N}_.])`, 'uiy')],
  ['ref', new RegExp(`(?:${SHEET})?\\$?[A-Z]{1,3}\\$?[1-9]\\d*(?![\\p{L}\\p{N}_(.!])`, 'uiy')],
  ['number', /(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?/uiy],
  ['name', /[\p{L}_\\][\p{L}\p{N}_.\\]*/uy],
  ['op', /<>|<=|>=|[-+*/^&=<>%(),:;{}!@#[\]]/uy],
];

function tokens(formula: string): Token[] {
  const out: Token[] = [];
  let at = 0;
  while (at < formula.length) {
    let text = '';
    for (const [kind, re] of PATTERNS) {
      re.lastIndex = at;
      const m = re.exec(formula);
      if (!m) continue;
      text = m[0];
      const cut = kind === 'ref' || kind === 'columns' || kind === 'rows' ? text.lastIndexOf('!') : -1;
      const sheet = cut < 0 ? null : text.slice(0, cut).replace(/^'|'$/g, '').replace(/''/g, "'");
      out.push({ kind, text, sheet, body: text.slice(cut + 1) });
      break;
    }
    if (!text) throw new Unsupported(formula.slice(at, at + 1));
    at += text.length;
  }
  return out;
}

const REF = /^(\$?)([A-Z]+)(\$?)(\d+)$/i;

/** The same formula as it reads `rows` further down and `cols` further right (shared formulas). */
export function shiftFormula(formula: string, rows: number, cols: number): string {
  const move = (body: string) => body.replace(/(\$?)([A-Z]{1,3})(?=\$?\d|:|$)|(\$?)(\d+)/gi, (all, fixCol, col, fixRow, row) => {
    if (col) {
      const to = colNumber(col) + (fixCol ? 0 : cols);
      return to < 1 || to > MAX_COL ? '#REF!' : fixCol + colName(to);
    }
    const to = Number(row) + (fixRow ? 0 : rows);
    return to < 1 || to > MAX_ROW ? '#REF!' : fixRow + to;
  });
  return tokens(formula).map((t) => {
    if (t.kind !== 'ref' && t.kind !== 'columns' && t.kind !== 'rows') return t.text;
    const moved = move(t.body);
    return moved.includes('#REF!') ? '#REF!' : t.text.slice(0, t.text.length - t.body.length) + moved;
  }).join('');
}

/** What was typed, as it is stored: `;` between arguments is the way of many locales. */
export function storedFormula(typed: string): string {
  try {
    return tokens(typed.replace(/^=/, '')).map((t) => (t.kind === 'op' && t.text === ';' ? ',' : t.kind === 'name' ? t.text.toUpperCase()
      : t.text.slice(0, t.text.length - t.body.length) + (['ref', 'columns'].includes(t.kind) ? t.body.toUpperCase() : t.body))).join('').trim();
  } catch {
    return typed.replace(/^=/, '').trim();
  }
}

type Node =
  | { is: 'value'; value: Value }
  | { is: 'area'; area: Area; single: boolean }
  | { is: 'unary'; op: string; a: Node }
  | { is: 'binary'; op: string; a: Node; b: Node }
  | { is: 'call'; name: string; args: (Node | null)[] };

const parsed = new Map<string, Node | Unsupported>();

function parse(formula: string): Node {
  let known = parsed.get(formula);
  if (!known) {
    try { known = parseTokens(tokens(formula).filter((t) => t.kind !== 'space')); }
    catch (e) { known = e instanceof Unsupported ? e : new Unsupported(String(e)); }
    if (parsed.size > 50_000) parsed.clear();
    parsed.set(formula, known);
  }
  if (known instanceof Unsupported) throw known;
  return known;
}

const LEVELS = [['=', '<>', '<', '>', '<=', '>='], ['&'], ['+', '-'], ['*', '/'], ['^']];

function parseTokens(list: Token[]): Node {
  let i = 0;
  const op = (text: string) => list[i]?.kind === 'op' && list[i].text === text;
  const take = (text: string) => { if (!op(text)) throw new Unsupported(list[i]?.text ?? 'end'); i++; };
  const level = (n: number): Node => {
    if (n === LEVELS.length) return prefix();
    let a = level(n + 1);
    while (list[i]?.kind === 'op' && LEVELS[n].includes(list[i].text)) {
      const sign = list[i++].text;
      a = { is: 'binary', op: sign, a, b: level(n + 1) };
    }
    return a;
  };
  // In spreadsheets a minus sign binds tighter than a power: -2^2 is 4.
  const prefix = (): Node => {
    if (op('-') || op('+')) { const sign = list[i++].text; return { is: 'unary', op: sign, a: prefix() }; }
    let a = atom();
    while (op('%')) { i++; a = { is: 'unary', op: '%', a }; }
    return a;
  };
  const point = (body: string) => { const m = REF.exec(body)!; return { row: Number(m[4]), col: colNumber(m[2]) }; };
  const atom = (): Node => {
    const t = list[i++];
    if (!t) throw new Unsupported('end');
    if (t.kind === 'number') return { is: 'value', value: Number(t.text) };
    if (t.kind === 'string') return { is: 'value', value: t.text.slice(1, -1).replace(/""/g, '"') };
    if (t.kind === 'error') return { is: 'value', value: new CellError(t.text) };
    if (t.kind === 'ref') {
      const a = point(t.body);
      if (a.row > MAX_ROW || a.col > MAX_COL) throw new Unsupported(t.text);
      if (!op(':')) return { is: 'area', single: true, area: { sheet: t.sheet, top: a.row, bottom: a.row, left: a.col, right: a.col } };
      i++;
      const to = list[i++];
      if (to?.kind !== 'ref' || to.sheet) throw new Unsupported(':');
      const b = point(to.body);
      return { is: 'area', single: false, area: {
        sheet: t.sheet, top: Math.min(a.row, b.row), bottom: Math.max(a.row, b.row), left: Math.min(a.col, b.col), right: Math.max(a.col, b.col),
      } };
    }
    if (t.kind === 'columns' || t.kind === 'rows') {
      const [a, b] = t.body.replace(/\$/g, '').split(':').map((x) => (t.kind === 'columns' ? colNumber(x) : Number(x))).sort((x, y) => x - y);
      return { is: 'area', single: false, area: t.kind === 'columns'
        ? { sheet: t.sheet, top: 1, bottom: Infinity, left: a, right: b } : { sheet: t.sheet, top: a, bottom: b, left: 1, right: Infinity } };
    }
    if (t.kind === 'op' && t.text === '(') { const a = level(0); take(')'); return a; }
    if (t.kind !== 'name') throw new Unsupported(t.text);
    const name = t.text.toUpperCase().replace(/^_XLFN\.(?:_XLWS\.)?/, '');
    if (!op('(')) {
      if (name === 'TRUE' || name === 'FALSE') return { is: 'value', value: name === 'TRUE' };
      throw new Unsupported(name);
    }
    i++;
    const args: (Node | null)[] = [];
    while (!op(')')) {
      if (op(',')) { args.push(null); i++; if (op(')')) args.push(null); continue; }
      args.push(level(0));
      if (op(',')) { i++; if (op(')')) args.push(null); } else if (!op(')')) throw new Unsupported(list[i]?.text ?? 'end');
    }
    i++;
    return { is: 'call', name, args };
  };
  const root = level(0);
  if (i < list.length) throw new Unsupported(list[i].text);
  return root;
}

/** Everything a formula reads, or null when that cannot be told from its text. */
export function formulaAreas(formula: string): Area[] | null {
  const out: Area[] = [];
  const walk = (n: Node | null): boolean => {
    if (!n || n.is === 'value') return true;
    if (n.is === 'area') { out.push(n.area); return true; }
    if (n.is === 'unary') return walk(n.a);
    if (n.is === 'binary') return walk(n.a) && walk(n.b);
    return !['INDIRECT', 'OFFSET', 'TODAY', 'NOW', 'RAND', 'RANDBETWEEN', 'CELL', 'INFO'].includes(n.name) && n.args.every(walk);
  };
  try { return walk(parse(formula)) ? out : null; } catch { return null; }
}

// Working a formula out

const fail = (code: string): never => { throw new CellError(code); };
const num = (v: Value): number => {
  if (v instanceof CellError) throw v;
  if (typeof v === 'number') return v;
  if (v === null) return 0;
  if (typeof v === 'boolean') return v ? 1 : 0;
  const n = v.trim() === '' ? NaN : Number(v);
  return Number.isFinite(n) ? n : fail('#VALUE!');
};
const str = (v: Value): string => {
  if (v instanceof CellError) throw v;
  if (v === null) return '';
  if (typeof v === 'boolean') return v ? 'TRUE' : 'FALSE';
  return typeof v === 'number' ? String(Number(v.toPrecision(15))) : v;
};
const bool = (v: Value): boolean => {
  if (v instanceof CellError) throw v;
  if (typeof v === 'string') return /^true$/i.test(v) ? true : /^false$/i.test(v) ? false : fail('#VALUE!');
  return !!v;
};
const finite = (n: number) => (Number.isFinite(n) ? n : fail('#NUM!'));

/** Numbers before text before booleans; text without regard to case. */
function compare(a: Value, b: Value): number {
  if (a instanceof CellError) throw a;
  if (b instanceof CellError) throw b;
  const blank = (v: Value, other: Value): Value => (v !== null ? v : typeof other === 'string' ? '' : typeof other === 'boolean' ? false : 0);
  const x = blank(a, b);
  const y = blank(b, a);
  const rank = (v: Value) => (typeof v === 'number' ? 0 : typeof v === 'string' ? 1 : 2);
  if (rank(x) !== rank(y)) return rank(x) - rank(y);
  if (typeof x === 'string') { const [p, q] = [x.toLowerCase(), String(y).toLowerCase()]; return p < q ? -1 : p > q ? 1 : 0; }
  return Number(x) - Number(y);
}

/** Excel's own rounding: half away from zero, on the number as it is shown (1.005 → 1.01). */
function round(n: number, digits: number, how: (x: number) => number = Math.round) {
  const scaled = Number(`${Math.abs(n)}e${Math.trunc(digits)}`);
  const by = Number.isFinite(scaled) ? Number(scaled.toPrecision(15)) : Math.abs(n) * 10 ** digits;
  return Math.sign(n) * Number(`${how(by)}e${-Math.trunc(digits)}`) || 0;
}

/** A test like ">=10", "elma*" or 5, as COUNTIF and its relatives take it. */
function criterion(c: Value): (v: Value) => boolean {
  if (c instanceof CellError) throw c;
  if (typeof c !== 'string') return (v) => v !== null && !(v instanceof CellError) && typeof v === typeof (c ?? 0) && v === (c ?? 0);
  const [, sign, rest] = /^(<>|<=|>=|=|<|>)?([\s\S]*)$/.exec(c)!;
  const n = rest.trim() !== '' && Number.isFinite(Number(rest)) ? Number(rest) : null;
  const same = (v: Value) => {
    if (v instanceof CellError) return false;
    if (n !== null) return typeof v === 'number' ? v === n : typeof v === 'string' && v.trim() !== '' && Number(v) === n;
    if (rest === '') return v === null || v === '';
    const source = rest.replace(/~([*?~])|[*?]|[.+^${}()|[\]\\]/g, (m, lit) => (lit ? `\\${lit}` : m === '*' ? '[\\s\\S]*' : m === '?' ? '[\\s\\S]' : `\\${m}`));
    return typeof v === 'string' && new RegExp(`^${source}$`, 'iu').test(v);
  };
  if (!sign || sign === '=') return same;
  if (sign === '<>') return (v) => !same(v);
  return (v) => {
    if (v === null || v instanceof CellError || typeof v !== (n === null ? 'string' : 'number')) return false;
    const d = compare(v, n ?? rest);
    return sign === '<' ? d < 0 : sign === '>' ? d > 0 : sign === '<=' ? d <= 0 : d >= 0;
  };
}

// Days since 1899-12-30, as spreadsheets count them.
const DAY = 86_400_000;
const EPOCH = Date.UTC(1899, 11, 30);
export const serialToDate = (n: number) => new Date(EPOCH + Math.round(n * DAY / 1000) * 1000);
export const dateToSerial = (y: number, month: number, day: number) => (Date.UTC(y, month - 1, day) - EPOCH) / DAY;

type Grid = { rows: number; cols: number; at(r: number, c: number): Value };

export function evaluate(formula: string, source: Source): Value {
  const grid = ({ area }: { area: Area }): Grid => {
    const { rows, cols } = Number.isFinite(area.bottom) && Number.isFinite(area.right) ? { rows: 0, cols: 0 } : source.size(area.sheet);
    const bottom = Number.isFinite(area.bottom) ? area.bottom : Math.max(rows, 1);
    const right = Number.isFinite(area.right) ? area.right : Math.max(cols, 1);
    const g = { rows: bottom - area.top + 1, cols: right - area.left + 1 };
    if (g.rows * g.cols > MAX_AREA) throw new Unsupported('range');
    return { ...g, at: (r, c) => source.cell({ sheet: area.sheet, row: area.top + r, col: area.left + c }) };
  };
  const all = (g: Grid): Value[] => Array.from({ length: Math.max(0, g.rows * g.cols) }, (_, i) => g.at(Math.floor(i / g.cols), i % g.cols));

  const one = (n: Node | null | undefined): Value => {
    if (!n) return null;
    if (n.is === 'value') { if (n.value instanceof CellError) throw n.value; return n.value; }
    if (n.is === 'area') {
      if (!n.single) throw new Unsupported('range');
      const v = source.cell({ sheet: n.area.sheet, row: n.area.top, col: n.area.left });
      if (v instanceof CellError) throw v;
      return v;
    }
    if (n.is === 'unary') { const v = num(one(n.a)); return n.op === '-' ? -v || 0 : n.op === '%' ? v / 100 : v; }
    if (n.is === 'call') return call(n.name, n.args);
    const a = one(n.a);
    const b = one(n.b);
    switch (n.op) {
      case '&': return str(a) + str(b);
      case '+': return tidy(num(a) + num(b), num(a), num(b));
      case '-': return tidy(num(a) - num(b), num(a), num(b));
      case '*': return finite(num(a) * num(b));
      case '/': { const [x, y] = [num(a), num(b)]; return y === 0 ? fail('#DIV/0!') : finite(x / y); }
      case '^': return finite(num(a) ** num(b));
    }
    const d = compare(a, b);
    return n.op === '=' ? d === 0 : n.op === '<>' ? d !== 0 : n.op === '<' ? d < 0 : n.op === '>' ? d > 0 : n.op === '<=' ? d <= 0 : d >= 0;
  };
  const areaOf = (n: Node | null | undefined): Grid => (n?.is === 'area' ? grid(n) : (() => { throw new Unsupported('range'); })());
  /** The numbers of an argument list: text in cells is passed over, text written out counts. */
  const numbers = (args: (Node | null)[]) => {
    const out: number[] = [];
    for (const n of args) {
      if (n?.is !== 'area') { out.push(num(one(n))); continue; }
      for (const v of all(grid(n))) { if (v instanceof CellError) throw v; if (typeof v === 'number') out.push(v); }
    }
    return out;
  };
  const values = (args: (Node | null)[]) => args.flatMap((n) => (n?.is === 'area' ? all(grid(n)) : [one(n)]));
  const sum = (list: number[]) => { const total = list.reduce((x, y) => x + y, 0); return tidy(total, ...list); };
  /** Rows of cells that pass every (range, test) pair. */
  const passing = (pairs: (Node | null)[]) => {
    const tests = Array.from({ length: pairs.length / 2 }, (_, i) => ({ cells: all(areaOf(pairs[i * 2])), test: criterion(one(pairs[i * 2 + 1])) }));
    if (!tests.length || !Number.isInteger(pairs.length / 2) || tests.some((t) => t.cells.length !== tests[0].cells.length)) fail('#VALUE!');
    return tests[0].cells.map((_, i) => tests.every((t) => t.test(t.cells[i])));
  };
  const picked = (n: Node | null, keep: boolean[]) => {
    const cells = all(areaOf(n));
    if (cells.length !== keep.length) throw new Unsupported('shape');
    const kept = cells.filter((_, i) => keep[i]);
    for (const v of kept) if (v instanceof CellError) throw v;
    return kept.filter((v): v is number => typeof v === 'number');
  };
  const position = (wanted: Value, list: Value[], mode: number) => {
    if (mode === 0) {
      const test = typeof wanted === 'string' ? criterion(`=${wanted}`) : (v: Value) => v !== null && typeof v === typeof wanted && v === wanted;
      const at = list.findIndex(test);
      return at < 0 ? fail('#N/A') : at;
    }
    let found = -1;
    for (let i = 0; i < list.length; i++) {
      const v = list[i];
      if (v === null || typeof v !== typeof wanted) continue;
      const d = compare(v, wanted);
      if (mode > 0 ? d <= 0 : d >= 0) found = i; else break;
    }
    return found < 0 ? fail('#N/A') : found;
  };
  const date = (v: Value) => { const n = num(v); return n < 0 ? fail('#NUM!') : serialToDate(n); };
  const count = (n: Node | null | undefined, otherwise = 1) => { const v = n ? Math.trunc(num(one(n))) : otherwise; return v < 0 ? fail('#VALUE!') : v; };

  const call = (name: string, a: (Node | null)[]): Value => {
    const n = (i: number, otherwise?: number) => (a[i] === undefined ? otherwise ?? fail('#VALUE!') : num(one(a[i])));
    switch (name) {
      case 'IF': return bool(one(a[0])) ? one(a[1]) ?? 0 : a.length > 2 ? one(a[2]) ?? 0 : false;
      case 'IFS': for (let i = 0; i + 1 < a.length; i += 2) if (bool(one(a[i]))) return one(a[i + 1]); return fail('#N/A');
      case 'IFERROR': case 'IFNA':
        try { return one(a[0]) ?? 0; } catch (e) {
          if (e instanceof CellError && (name === 'IFERROR' || e.code === '#N/A')) return one(a[1]) ?? 0;
          throw e;
        }
      case 'AND': case 'OR': case 'XOR': {
        const list = values(a).filter((v) => v !== null && typeof v !== 'string').map(bool);
        if (!list.length) fail('#VALUE!');
        return name === 'AND' ? list.every(Boolean) : name === 'OR' ? list.some(Boolean) : list.filter(Boolean).length % 2 === 1;
      }
      case 'NOT': return !bool(one(a[0]));
      case 'TRUE': return true;
      case 'FALSE': return false;
      case 'NA': return fail('#N/A');
      case 'ISBLANK': return one(a[0]) === null;
      case 'ISNUMBER': case 'ISTEXT': case 'ISERROR': case 'ISNA':
        try {
          const v = one(a[0]);
          return name === 'ISNUMBER' ? typeof v === 'number' : name === 'ISTEXT' ? typeof v === 'string' : false;
        } catch (e) { if (e instanceof CellError) return name === 'ISERROR' || (name === 'ISNA' && e.code === '#N/A'); throw e; }
      case 'SUM': return sum(numbers(a));
      case 'PRODUCT': { const l = numbers(a); return l.length ? finite(l.reduce((x, y) => x * y, 1)) : 0; }
      case 'AVERAGE': { const l = numbers(a); return l.length ? sum(l) / l.length : fail('#DIV/0!'); }
      case 'MIN': return minmax(numbers(a), Math.min);
      case 'MAX': return minmax(numbers(a), Math.max);
      case 'MEDIAN': {
        const l = numbers(a).sort((x, y) => x - y);
        const mid = l.length >> 1;
        return !l.length ? fail('#NUM!') : l.length % 2 ? l[mid] : (l[mid - 1] + l[mid]) / 2;
      }
      case 'STDEV': case 'STDEV.S': case 'STDEV.P': case 'STDEVP': case 'VAR': case 'VAR.S': case 'VAR.P': case 'VARP': {
        const l = numbers(a);
        const whole = name.endsWith('P');
        const by = l.length - (whole ? 0 : 1);
        if (by < 1) fail('#DIV/0!');
        const mean = l.reduce((x, y) => x + y, 0) / l.length;
        const variance = l.reduce((x, y) => x + (y - mean) ** 2, 0) / by;
        return name.startsWith('VAR') ? variance : Math.sqrt(variance);
      }
      case 'LARGE': case 'SMALL': {
        const l = numbers([a[0]]).sort((x, y) => (name === 'LARGE' ? y - x : x - y));
        return l[Math.ceil(n(1)) - 1] ?? fail('#NUM!');
      }
      case 'COUNT': return a.reduce((total, arg) => total + (arg?.is === 'area' ? all(grid(arg)) : [quiet(arg)]).filter((v) => typeof v === 'number').length, 0);
      case 'COUNTA': return a.reduce((total, arg) => total + (arg?.is === 'area' ? all(grid(arg)) : [quiet(arg)]).filter((v) => v !== null).length, 0);
      case 'COUNTBLANK': return all(areaOf(a[0])).filter((v) => v === null || v === '').length;
      case 'COUNTIF': case 'COUNTIFS': return passing(a).filter(Boolean).length;
      case 'SUMIF': return sum(picked(a[2] ?? a[0], passing(a.slice(0, 2))));
      case 'SUMIFS': return sum(picked(a[0], passing(a.slice(1))));
      case 'AVERAGEIF': case 'AVERAGEIFS': {
        const l = name === 'AVERAGEIF' ? picked(a[2] ?? a[0], passing(a.slice(0, 2))) : picked(a[0], passing(a.slice(1)));
        return l.length ? sum(l) / l.length : fail('#DIV/0!');
      }
      case 'SUMPRODUCT': {
        const lists = a.map((arg) => all(areaOf(arg)));
        if (lists.some((l) => l.length !== lists[0].length)) fail('#VALUE!');
        return sum(lists[0].map((_, i) => lists.reduce((p, l) => { const v = l[i]; if (v instanceof CellError) throw v; return p * (typeof v === 'number' ? v : 0); }, 1)));
      }
      case 'ROUND': return round(n(0), n(1, 0));
      case 'ROUNDUP': return round(n(0), n(1, 0), Math.ceil);
      case 'ROUNDDOWN': case 'TRUNC': return round(n(0), n(1, 0), Math.floor);
      case 'INT': return Math.floor(n(0));
      case 'ABS': return Math.abs(n(0));
      case 'SIGN': return Math.sign(n(0));
      case 'SQRT': return finite(Math.sqrt(n(0)));
      case 'POWER': return finite(n(0) ** n(1));
      case 'EXP': return finite(Math.exp(n(0)));
      case 'LN': return n(0) > 0 ? Math.log(n(0)) : fail('#NUM!');
      case 'LOG10': return n(0) > 0 ? Math.log10(n(0)) : fail('#NUM!');
      case 'LOG': return n(0) > 0 ? Math.log(n(0)) / Math.log(n(1, 10)) : fail('#NUM!');
      case 'PI': return Math.PI;
      case 'MOD': { const [x, y] = [n(0), n(1)]; return y === 0 ? fail('#DIV/0!') : x - y * Math.floor(x / y); }
      case 'CONCATENATE': case 'CONCAT': return values(a).map(str).join('');
      case 'TEXTJOIN': { const skip = bool(one(a[1])); return values(a.slice(2)).map(str).filter((s) => !skip || s).join(str(one(a[0]))); }
      case 'LEN': return str(one(a[0])).length;
      case 'LEFT': return str(one(a[0])).slice(0, count(a[1]));
      case 'RIGHT': { const s = str(one(a[0])); return s.slice(Math.max(0, s.length - count(a[1]))); }
      case 'MID': { const at = count(a[1]); return at < 1 ? fail('#VALUE!') : str(one(a[0])).substr(at - 1, count(a[2])); }
      case 'UPPER': return str(one(a[0])).toUpperCase();
      case 'LOWER': return str(one(a[0])).toLowerCase();
      case 'TRIM': return str(one(a[0])).trim().replace(/ +/g, ' ');
      case 'SUBSTITUTE': if (a.length > 3) throw new Unsupported(name); return str(one(a[1])) ? str(one(a[0])).split(str(one(a[1]))).join(str(one(a[2]))) : str(one(a[0]));
      case 'VALUE': return num(one(a[0]));
      case 'DATE': { const [y, m, d] = [n(0), n(1), n(2)].map(Math.trunc); return dateToSerial(y < 1900 ? y + 1900 : y, m, d); }
      case 'YEAR': return date(one(a[0])).getUTCFullYear();
      case 'MONTH': return date(one(a[0])).getUTCMonth() + 1;
      case 'DAY': return date(one(a[0])).getUTCDate();
      case 'WEEKDAY': {
        const day = date(one(a[0])).getUTCDay();
        const type = n(1, 1);
        return type === 1 ? day + 1 : type === 2 ? (day + 6) % 7 + 1 : type === 3 ? (day + 6) % 7 : (() => { throw new Unsupported(name); })();
      }
      case 'EDATE': case 'EOMONTH': {
        const from = date(one(a[0]));
        const month = from.getUTCMonth() + 1 + Math.trunc(n(1));
        const last = new Date(Date.UTC(from.getUTCFullYear(), month, 0)).getUTCDate();
        return dateToSerial(from.getUTCFullYear(), month, name === 'EOMONTH' ? last : Math.min(last, from.getUTCDate()));
      }
      case 'TODAY': case 'NOW': {
        const now = source.now ?? new Date();
        const day = dateToSerial(now.getFullYear(), now.getMonth() + 1, now.getDate());
        return name === 'TODAY' ? day : day + (now.getHours() * 3600 + now.getMinutes() * 60 + now.getSeconds()) / 86_400;
      }
      case 'ROWS': return areaOf(a[0]).rows;
      case 'COLUMNS': return areaOf(a[0]).cols;
      case 'INDEX': {
        const g = areaOf(a[0]);
        let [r, c] = [n(1), n(2, a.length > 2 ? undefined : 0)];
        if (a.length < 3 && g.rows === 1) [r, c] = [1, r];
        else if (a.length < 3) c = 1;
        if (r < 1 || c < 1) throw new Unsupported(name);
        if (r > g.rows || c > g.cols) fail('#REF!');
        const v = g.at(Math.trunc(r) - 1, Math.trunc(c) - 1);
        if (v instanceof CellError) throw v;
        return v ?? 0;
      }
      case 'MATCH': return position(one(a[0]), all(areaOf(a[1])), a.length > 2 ? n(2) : 1) + 1;
      case 'VLOOKUP': case 'HLOOKUP': {
        const g = areaOf(a[1]);
        const down = name === 'VLOOKUP';
        const at = Math.trunc(n(2));
        if (at < 1) fail('#VALUE!');
        if (at > (down ? g.cols : g.rows)) fail('#REF!');
        const keys = Array.from({ length: down ? g.rows : g.cols }, (_, i) => (down ? g.at(i, 0) : g.at(0, i)));
        const found = position(one(a[0]), keys, a[3] === undefined || bool(one(a[3])) ? 1 : 0);
        const v = down ? g.at(found, at - 1) : g.at(at - 1, found);
        if (v instanceof CellError) throw v;
        return v ?? 0;
      }
      case 'XLOOKUP': {
        if (a.length > 4) throw new Unsupported(name);
        const keys = all(areaOf(a[1]));
        const results = all(areaOf(a[2]));
        if (keys.length !== results.length) throw new Unsupported(name);
        try { const v = results[position(one(a[0]), keys, 0)]; if (v instanceof CellError) throw v; return v ?? 0; }
        catch (e) { if (e instanceof CellError && e.code === '#N/A' && a[3]) return one(a[3]); throw e; }
      }
    }
    throw new Unsupported(name);
  };
  const quiet = (n: Node | null): Value => { try { return one(n); } catch (e) { if (e instanceof CellError) return e; throw e; } };

  try {
    return one(parse(formula)) ?? 0;
  } catch (e) {
    if (e instanceof CellError) return e;
    throw e;
  }
}

function minmax(list: number[], pick: (...n: number[]) => number) {
  return list.length ? list.reduce((x, y) => pick(x, y)) : 0;
}

/** 0.1+0.2-0.3 is 0 in a spreadsheet: a remainder far below the numbers it came from is rounding. */
function tidy(total: number, ...from: number[]) {
  finite(total);
  const most = from.reduce((m, x) => Math.max(m, Math.abs(x)), 0);
  return Math.abs(total) < most * 1e-15 ? 0 : total;
}

// Showing numbers

const BUILT_IN: Record<number, string> = {
  0: 'General', 1: '0', 2: '0.00', 3: '#,##0', 4: '#,##0.00', 9: '0%', 10: '0.00%', 11: '0.00E+00', 12: '# ?/?', 13: '# ??/??',
  14: 'dd/mm/yyyy', 15: 'd-mmm-yy', 16: 'd-mmm', 17: 'mmm-yy', 18: 'h:mm', 19: 'h:mm:ss', 20: 'h:mm', 21: 'h:mm:ss', 22: 'dd/mm/yyyy h:mm',
  37: '#,##0', 38: '#,##0', 39: '#,##0.00', 40: '#,##0.00', 45: 'mm:ss', 46: '[h]:mm:ss', 47: 'mm:ss', 48: '0.00E+00', 49: '@',
};
export const formatCode = (id: number, custom: Map<number, string>) => custom.get(id) ?? BUILT_IN[id] ?? 'General';

const bare = (code: string) => code.split(';')[0].replace(/"[^"]*"|\\.|_.|\*.|\[[^\]]*\]/g, '');
export const isDateFormat = (code: string) => !/general/i.test(code) && /[dmyhs]/i.test(bare(code));

export function formatValue(v: Value, code: string, locale: string): string {
  if (v === null) return '';
  if (v instanceof CellError) return v.code;
  if (typeof v === 'boolean') return v ? 'TRUE' : 'FALSE';
  if (typeof v === 'string') return v;
  const plain = () => (v !== 0 && (Math.abs(v) >= 1e15 || Math.abs(v) < 1e-9) ? v.toExponential(5).replace('e', 'E')
    : v.toLocaleString(locale, { useGrouping: false, maximumSignificantDigits: 11 }));
  if (isDateFormat(code)) {
    if (v < 0 || v > 2958466) return plain();
    const shape = bare(code);
    if (/\[h+\]/i.test(code)) {
      const s = Math.round(v * 86_400);
      return [Math.floor(s / 3600), ...(/s/i.test(shape) ? [Math.floor(s / 60) % 60, s % 60] : [Math.floor(s / 60) % 60])].map((x) => String(x).padStart(2, '0')).join(':');
    }
    const time = /[hs]/i.test(shape);
    const day = /[dy]/i.test(shape) || !time;
    return serialToDate(v).toLocaleString(locale, {
      timeZone: 'UTC',
      ...(day ? { year: /y/i.test(shape) ? 'numeric' : undefined, month: /mmm/i.test(shape) ? 'short' : '2-digit', day: /d/i.test(shape) ? '2-digit' : undefined } : {}),
      ...(time ? { hour: '2-digit', minute: '2-digit', second: /s/i.test(shape) ? '2-digit' : undefined } : {}),
    });
  }
  const shape = bare(code);
  if (/general|@/i.test(code) || !/[0#]/.test(shape) || /[/?]/.test(shape)) return plain();
  const decimals = /\.([0#]+)/.exec(shape)?.[1].length ?? 0;
  if (/e[+-]/i.test(shape)) return v.toExponential(decimals).replace(/e([+-])(\d)$/, 'E$10$2').replace('e', 'E');
  const percent = shape.includes('%');
  const least = /\.(0*)/.exec(shape)?.[1].length ?? 0;
  const text = round(Math.abs(v) * (percent ? 100 : 1), decimals).toLocaleString(locale, {
    minimumFractionDigits: least, maximumFractionDigits: decimals, useGrouping: /[#0],[#0]/.test(shape),
  });
  // Words and currency signs around the digits: "₺"#,##0.00 or 0.00 "kg".
  const around = code.split(';')[0].replace(/\[\$([^\]-]*)[^\]]*\]/g, '"$1"').replace(/\[[^\]]*\]|_.|\*./g, '');
  const [before, after] = [around.slice(0, around.search(/[0#]/)), around.slice(around.search(/[0#][^0#]*$/) + 1)]
    .map((s) => s.replace(/"([^"]*)"|\\(.)/g, (_, q, c) => q ?? c).replace(/[(),.%]/g, ''));
  return `${v < 0 && Number(text.replace(/\D/g, '')) ? '-' : ''}${before}${text}${percent ? '%' : ''}${after}`;
}

/** What somebody typed into a cell. */
export function typedValue(text: string, code: string, locale: string): Value | { formula: string } {
  if (text === '') return null;
  if (code === '@') return text;
  if (text.startsWith("'")) return text.slice(1);
  if (text.startsWith('=') && text.length > 1) return { formula: storedFormula(text) };
  const t = text.trim();
  if (/^(true|false)$/i.test(t)) return /^true$/i.test(t);
  const comma = (1.5).toLocaleString(locale).includes(',');
  const plain = comma && /^[+-]?\d{1,3}(\.\d{3})+(,\d+)?%?$/.test(t) ? t.replace(/\./g, '').replace(',', '.')
    : comma && /^[+-]?\d*,\d+%?$/.test(t) ? t.replace(',', '.')
      : !comma && /^[+-]?\d{1,3}(,\d{3})+(\.\d+)?%?$/.test(t) ? t.replace(/,/g, '') : t;
  if (/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?%?$/i.test(plain)) {
    const n = Number(plain.replace('%', ''));
    if (Number.isFinite(n)) return plain.endsWith('%') ? Number((n / 100).toPrecision(15)) : n;
  }
  if (isDateFormat(code)) {
    const m = /^(\d{4})-(\d{1,2})-(\d{1,2})(?:[ T](\d{1,2}):(\d{2})(?::(\d{2}))?)?$/.exec(t)
      ?? (/^(\d{1,2})[./](\d{1,2})[./](\d{4})(?: (\d{1,2}):(\d{2})(?::(\d{2}))?)?$/.exec(t)?.map((x, i, all) => (i === 1 ? all[3] : i === 3 ? all[1] : x)));
    if (m && Number(m[2]) <= 12 && Number(m[3]) <= 31) {
      return dateToSerial(Number(m[1]), Number(m[2]), Number(m[3])) + (Number(m[4] ?? 0) * 3600 + Number(m[5] ?? 0) * 60 + Number(m[6] ?? 0)) / 86_400;
    }
  }
  return text;
}

/** How a stored value reads in the edit line; typing it back gives the same value. */
export function editText(v: Value, code: string, locale: string): string {
  if (v === null) return '';
  if (v instanceof CellError) return v.code;
  if (typeof v === 'boolean') return v ? 'TRUE' : 'FALSE';
  if (typeof v === 'number') {
    if (isDateFormat(code) && v >= 1 && v < 2958466) return serialToDate(v).toISOString().slice(0, 19).replace('T00:00:00', '').replace('T', ' ');
    return (1.5).toLocaleString(locale).includes(',') ? String(v).replace('.', ',') : String(v);
  }
  return typedValue(v, code, locale) === v ? v : `'${v}`;
}
