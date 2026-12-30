// Fitting a merged note's blocks into the rich text editor without losing blank lines.

import { commonPairs } from './note-merge.ts';

/** A top-level block of the document: its JSON text and whether it is an empty paragraph. */
export type PatchBlock = { blank: boolean; text: string };

/** Removes `remove` blocks at `at` in the document and puts `will[from..to]` there. */
export type BlockPatch = { at: number; remove: number; from: number; to: number };

/**
 * Lines the document's blocks up with the blocks `from` was read from. Empty paragraphs at the
 * document's very start or end may only be the paragraph the caret just started, and the saved
 * text has no trace of them; blank paragraphs inside the note are part of it and must line up.
 */
function align(doc: readonly PatchBlock[], was: readonly string[]): { core: number[]; end: number } | null {
  let leading = 0;
  while (leading < doc.length && doc[leading].blank) leading++;
  let trailing = 0;
  while (trailing < doc.length && doc[doc.length - 1 - trailing].blank) trailing++;
  for (let skipLead = 0; skipLead <= leading; skipLead++) {
    for (let skipTrail = 0; skipTrail <= trailing; skipTrail++) {
      const size = doc.length - skipLead - skipTrail;
      if (size !== was.length || size < 0) continue;
      if (was.every((text, i) => doc[skipLead + i].text === text)) {
        return { core: Array.from({ length: size }, (_, i) => skipLead + i), end: doc.length - skipTrail };
      }
    }
  }
  return null;
}

/**
 * The blocks to replace in the editor's document so that it says `will`, given that it says
 * `was` when read as Markdown. Throws when the document does not match `was`.
 */
export function planPatch(doc: readonly PatchBlock[], was: readonly string[], will: readonly string[]): BlockPatch[] {
  const found = align(doc, was);
  if (!found) throw new Error('the document differs from its text');
  const { core, end } = found;
  const pairs: [number, number][] = [...commonPairs(was, will), [was.length, will.length]];
  const patches: BlockPatch[] = [];
  let a = 0;
  let b = 0;
  for (const [x, y] of pairs) {
    if (x > a || y > b) {
      const at = a < core.length ? core[a] : end;
      const until = x > a ? core[x - 1] + 1 : at;
      patches.push({ at, remove: until - at, from: b, to: y });
    }
    a = x + 1;
    b = y + 1;
  }
  return patches;
}
