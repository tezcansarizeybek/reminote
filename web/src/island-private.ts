// Finds what people usually hide in a screenshot or a document: mail addresses, phone, card, IBAN and
// identity numbers. Numbers with a check digit are only taken when it is right. No browser imports.

export type Word = { text: string; x: number; y: number; width: number; height: number };

const digits = (s: string) => s.replace(/\D/g, '');
/** Payment cards: every second digit from the right counts double. */
export const isCard = (s: string) => {
  const d = digits(s);
  if (d.length < 13 || d.length > 19 || /^(\d)\1+$/.test(d)) return false;
  return [...d].reverse().reduce((sum, c, i) => { const n = Number(c) * (i % 2 ? 2 : 1); return sum + (n > 9 ? n - 9 : n); }, 0) % 10 === 0;
};
export const isIban = (s: string) => {
  const v = s.replace(/[^A-Za-z0-9]/g, '').toUpperCase();
  if (!/^[A-Z]{2}\d{2}[A-Z0-9]{11,30}$/.test(v)) return false;
  let rest = 0;
  for (const c of v.slice(4) + v.slice(0, 4)) rest = Number(`${rest}${/\d/.test(c) ? c : c.charCodeAt(0) - 55}`) % 97;
  return rest === 1;
};
/** Turkish identity number. */
export const isTckn = (s: string) => {
  const d = [...digits(s)].map(Number);
  if (d.length !== 11 || !d[0]) return false;
  const odd = d[0] + d[2] + d[4] + d[6] + d[8], even = d[1] + d[3] + d[5] + d[7];
  return (((odd * 7 - even) % 10) + 10) % 10 === d[9] && d.slice(0, 10).reduce((a, b) => a + b) % 10 === d[10];
};
const isPhone = (s: string) => {
  const d = digits(s);
  // An international number, or a Turkish one from home.
  return /^\s*(\+|00)/.test(s) ? d.length >= 10 && d.length <= 15 : /^0?[2-58]\d{9}$/.test(d);
};

const KINDS: [RegExp, (s: string) => boolean][] = [
  // Readers of pictures put spaces around the signs.
  [/[\p{L}\d._%+-]+ ?[@©] ?[\p{L}\d-]+(?: ?\. ?[\p{L}\d-]+)*\.[\p{L}]{2,}/gu, () => true],
  [/\b[A-Z]{2}\d{2}(?:[ -]?[A-Z0-9]){11,30}\b/g, isIban],
  [/\b\d(?:[ -]?\d){12,18}\b/g, isCard],
  [/\b[1-9]\d{10}\b/g, isTckn],
  [/(?:\+|\b00|\b)?\(?\d{1,4}\)?(?:[ .()-]{0,3}\d){7,13}\b/g, isPhone],
];

/** The words of one line that belong to something private. */
export function privateWords(line: Word[]): Word[] {
  let text = '';
  const at = line.map((w) => { const from = text.length + (text ? 1 : 0); text += (text ? ' ' : '') + w.text; return [from, text.length] as const; });
  const found = new Set<Word>();
  for (const [pattern, real] of KINDS) {
    for (const m of text.matchAll(pattern)) {
      if (!real(m[0])) continue;
      const from = m.index, to = from + m[0].length;
      at.forEach(([a, b], i) => { if (a < to && b > from) found.add(line[i]); });
    }
  }
  return line.filter((w) => found.has(w));
}

/** Boxes over them, a little larger than the letters; neighbours become one. */
export function privateAreas(lines: Word[][]) {
  return lines.flatMap((line) => {
    const out: { x: number; y: number; width: number; height: number; next: number }[] = [];
    const hit = new Set(privateWords(line));
    line.forEach((w, i) => {
      if (!hit.has(w)) return;
      const pad = w.height * 0.18, last = out.at(-1);
      const box = { x: Math.max(0, w.x - pad), y: Math.max(0, w.y - pad), right: Math.min(1, w.x + w.width + pad), bottom: Math.min(1, w.y + w.height + pad) };
      if (last?.next === i) {
        const right = Math.max(last.x + last.width, box.right), bottom = Math.max(last.y + last.height, box.bottom);
        last.y = Math.min(last.y, box.y);
        last.width = right - last.x;
        last.height = bottom - last.y;
        last.next = i + 1;
      } else out.push({ x: box.x, y: box.y, width: box.right - box.x, height: box.bottom - box.y, next: i + 1 });
    });
    return out.map(({ next: _, ...a }) => a);
  });
}
