// Two people (or two devices) changed the same note: both changes are kept. Compared with the
// version they both started from, lines first, then the words of a line both of them touched.

type Pair = [a: number, b: number];

/** Differences past this many are not worked out one by one: the whole stretch counts as changed. */
const MAX_EDITS = 1500;

/** The positions two lists have in common, in order (Myers). */
export function commonPairs(a: readonly string[], b: readonly string[]): Pair[] {
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) { endA--; endB--; }
  const pairs: Pair[] = [];
  for (let i = 0; i < start; i++) pairs.push([i, i]);
  pairs.push(...middle(a.slice(start, endA), b.slice(start, endB)).map(([x, y]): Pair => [x + start, y + start]));
  for (let i = 0; i < a.length - endA; i++) pairs.push([endA + i, endB + i]);
  return pairs;
}

function middle(a: readonly string[], b: readonly string[]): Pair[] {
  if (!a.length || !b.length) return [];
  const max = Math.min(a.length + b.length, MAX_EDITS);
  let reach = new Map<number, number>([[1, 0]]);
  const steps: Map<number, number>[] = [];
  for (let d = 0; d <= max; d++) {
    steps.push(new Map(reach));
    for (let k = -d; k <= d; k += 2) {
      const down = k === -d || (k !== d && (reach.get(k - 1) ?? -1) < (reach.get(k + 1) ?? -1));
      let x = down ? reach.get(k + 1) ?? 0 : (reach.get(k - 1) ?? 0) + 1;
      while (x < a.length && x - k < b.length && a[x] === b[x - k]) x++;
      reach.set(k, x);
      if (x >= a.length && x - k >= b.length) return trace(steps, a.length, b.length);
    }
    reach = new Map([...reach].filter(([k]) => Math.abs(k) <= d + 1));
  }
  return [];
}

function trace(steps: Map<number, number>[], x: number, y: number): Pair[] {
  const pairs: Pair[] = [];
  for (let d = steps.length - 1; d >= 0; d--) {
    const reach = steps[d];
    const k = x - y;
    const down = k === -d || (k !== d && (reach.get(k - 1) ?? -1) < (reach.get(k + 1) ?? -1));
    const from = down ? k + 1 : k - 1;
    const fromX = d === 0 ? 0 : reach.get(from) ?? 0;
    const fromY = d === 0 ? 0 : fromX - from;
    while (x > fromX && y > fromY) pairs.push([--x, --y]);
    x = fromX;
    y = fromY;
  }
  return pairs.reverse();
}

type Clash = (base: string[], mine: string[], theirs: string[]) => string[];

function merge3(base: string[], mine: string[], theirs: string[], clash: Clash): string[] {
  const inMine = new Map(commonPairs(base, mine));
  const inTheirs = new Map(commonPairs(base, theirs));
  const same = (x: string[], y: string[]) => x.length === y.length && x.every((v, n) => v === y[n]);
  const out: string[] = [];
  let i = 0;
  let m = 0;
  let h = 0;
  for (;;) {
    // The next piece all three still have; what comes before it changed on one side or both.
    let j = i;
    while (j < base.length && !(inMine.has(j) && inTheirs.has(j))) j++;
    const last = j >= base.length;
    const nextM = last ? mine.length : inMine.get(j)!;
    const nextH = last ? theirs.length : inTheirs.get(j)!;
    const was = base.slice(i, j);
    const a = mine.slice(m, nextM);
    const b = theirs.slice(h, nextH);
    out.push(...(same(a, was) || same(a, b) ? b : same(b, was) ? a : clash(was, a, b)));
    if (last) return out;
    out.push(base[j]);
    i = j + 1;
    m = nextM + 1;
    h = nextH + 1;
  }
}

const words = (text: string) => text.match(/\n|[^\S\n]+|[\p{L}\p{M}\p{N}_]+|[^\p{L}\p{M}\p{N}_\s]/gu) ?? [];

/** Both sides wrote something new in one place: theirs, then mine, unless one is the other going on. */
function bothAdded(mine: string, theirs: string): string {
  if (mine.trimEnd().startsWith(theirs.trimEnd())) return mine;
  if (theirs.trimEnd().startsWith(mine.trimEnd())) return theirs;
  const stuck = /[\p{L}\p{N}]$/u.test(theirs) && /^[\p{L}\p{N}]/u.test(mine);
  return theirs + (!stuck ? '' : /\n/.test(mine + theirs) ? '\n\n' : ' ') + mine;
}

/** What a side did to `base`: which pieces it kept, and what it wrote before each of them (and at the end). */
function changesTo(base: string[], side: string[]) {
  const kept = new Array<boolean>(base.length).fill(false);
  const added = Array.from({ length: base.length + 1 }, (): string[] => []);
  let gap = 0;
  let next = 0;
  for (const [i, j] of [...commonPairs(base, side), [base.length, side.length]]) {
    added[gap] = side.slice(next, j);
    if (i < base.length) kept[i] = true;
    gap = i + 1;
    next = j + 1;
  }
  return { kept, added };
}

/**
 * The words of a stretch both sides changed. Spaces and line ends repeat, so the two sides can be matched to
 * different ones of them: every addition is kept wherever it is, and only what a side really took out goes.
 */
function mergeWords(base: string, mine: string, theirs: string): string {
  const was = words(base);
  const m = changesTo(was, words(mine));
  const h = changesTo(was, words(theirs));
  let out = '';
  for (let i = 0; i <= was.length; i++) {
    const x = m.added[i].join('');
    const y = h.added[i].join('');
    const sameWord = i < was.length && !m.kept[i] && !h.kept[i] && !/\s/.test(x + y);
    out += !x ? y : !y || sameWord ? x : bothAdded(x, y);
    if (i < was.length && m.kept[i] && h.kept[i]) out += was[i];
  }
  return out;
}

/** Lines with the blank ones after them: those are everywhere, so they say nothing about where a line went. */
const lines = (text: string) => `${text}\n`.match(/[^\n]*\n+/g) ?? [];

/** `mine` with the changes between `base` and `theirs` brought in. The same word changed twice stays as in `mine`. */
export function mergeText(base: string, mine: string, theirs: string): string {
  if (mine === theirs || theirs === base) return mine;
  if (mine === base) return theirs;
  return merge3(lines(base), lines(mine), lines(theirs), (was, a, b) => {
    // One side took it away while the other wrote on.
    if (!a.length) return b;
    if (!b.length) return a;
    const [w, x, y] = [was.join(''), a.join(''), b.join('')];
    return [w.trim() ? mergeWords(w, x, y) : bothAdded(x, y)];
  }).join('').replace(/\n$/, '');
}

export const attachmentIds = (markdown: string) =>
  [...new Set([...markdown.matchAll(/\]\(att:([0-9a-f]{24})/g)].map((m) => m[1]))];

type Fields = Record<string, unknown>;
const equal = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
const strings = (v: unknown) => (Array.isArray(v) ? v.map(String) : []);

/** Fields that say nothing about the note itself, or are worked out from the rest. */
const APART = new Set(['id', 'created_at', 'updated_at', 'attachments']);
const skipped = (key: string) => key.startsWith('_') || APART.has(key);

/** True when two copies of a note say the same, whenever they were saved. */
export const sameNote = (a: Fields, b: Fields) =>
  [...new Set([...Object.keys(a), ...Object.keys(b)])].every((k) => skipped(k) || equal(a[k], b[k]));

/** `mine` with what changed between `base` and `theirs` brought in; where both changed one setting, `mine` counts. */
export function mergeNote<T extends object>(base: object, mine: T, theirs: object): T {
  const [b, m, h] = [base as Fields, mine as Fields, theirs as Fields];
  const out: Fields = { ...m };
  for (const key of new Set([...Object.keys(m), ...Object.keys(h)])) {
    if (skipped(key) || equal(h[key], b[key]) || equal(m[key], h[key])) continue;
    if (equal(m[key], b[key])) out[key] = h[key];
    else if (key === 'content') out[key] = mergeText(String(b[key] ?? ''), String(m[key] ?? ''), String(h[key] ?? ''));
    else if (key === 'tags') {
      const [was, now, other] = [strings(b[key]), strings(m[key]), strings(h[key])];
      out[key] = [...now.filter((x) => other.includes(x) || !was.includes(x)), ...other.filter((x) => !was.includes(x) && !now.includes(x))];
    }
  }
  if (typeof out.content === 'string') out.attachments = attachmentIds(out.content);
  return out as T;
}
