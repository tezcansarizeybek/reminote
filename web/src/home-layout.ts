// Which widgets the home screen shows, in what order and how wide. No browser imports.

export type Size = 1 | 2 | 3;
export type Placed = { id: string; size: Size };
/** What the layout has to know of a widget: the width it starts with, and whether it is there from the start. */
export type Known = { id: string; size: Size; start?: boolean };

const isSize = (n: unknown): n is Size => n === 1 || n === 2 || n === 3;

/** The saved layout, without widgets that no longer exist and with nothing twice; the starting one when none is saved. */
export function readLayout(saved: string | null, known: Known[]): Placed[] {
  const fresh = known.filter((k) => k.start).map(({ id, size }) => ({ id, size }));
  let list: unknown;
  try {
    list = JSON.parse(saved ?? 'null');
  } catch {
    return fresh;
  }
  if (!Array.isArray(list)) return fresh;
  const out: Placed[] = [];
  for (const item of list) {
    const k = known.find((x) => x.id === item?.id);
    if (k && !out.some((p) => p.id === k.id)) out.push({ id: k.id, size: isSize(item.size) ? item.size : k.size });
  }
  return out;
}

export const nextSize = (size: Size): Size => (size === 3 ? 1 : ((size + 1) as Size));

export function moved(list: Placed[], id: string, step: number): Placed[] {
  const from = list.findIndex((p) => p.id === id), to = from + step;
  if (from < 0 || to < 0 || to >= list.length) return list;
  const out = [...list];
  out.splice(to, 0, ...out.splice(from, 1));
  return out;
}

/** Puts the list in the order of `ids`; anything not named keeps its place at the end. */
export const reordered = (list: Placed[], ids: string[]): Placed[] => {
  const place = (p: Placed) => (ids.includes(p.id) ? ids.indexOf(p.id) : ids.length);
  return [...list].sort((a, b) => place(a) - place(b));
};
