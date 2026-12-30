// Finding words inside records, whatever their case and accents. No browser imports.

/** One character in, one out, so that a place in the result is the same place in the text. */
export const foldText = (s: string) =>
  [...s.normalize('NFC')].map((c) => {
    const plain = c.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replace('ı', 'i');
    return plain.length === c.length ? plain : c;
  }).join('');

/** What a reader sees of Markdown: no attachments, addresses or marks. */
export const plainText = (md: string) =>
  md.replace(/&nbsp;|\u00a0/g, ' ').replace(/!\[[^\]]*\]\([^)]*\)/g, ' ').replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/^[ \t]*(?:[#>*+-]+|\d+\.)[ \t]+(?:\[[ xX]\][ \t]*)?/gm, '')
    .replace(/[*_~`|]{1,3}/g, '').replace(/\s+/g, ' ').normalize('NFC').trim();

/** Every word of the query has to be there. Higher is better: the whole phrase, then the start of words. */
export function matches(folded: string, words: string[]): number {
  let score = 0;
  for (const w of words) {
    const at = folded.indexOf(w);
    if (at < 0) return 0;
    score += at === 0 || /[^\p{L}\p{N}]/u.test(folded[at - 1]) ? 3 : 1;
  }
  return score + (words.length > 1 && folded.includes(words.join(' ')) ? 3 : 0);
}
export const wordsOf = (query: string) => foldText(query).split(/\s+/).filter(Boolean);

/** The text around the first word found. */
export function excerpt(text: string, folded: string, words: string[], before = 24, length = 90): string {
  const at = Math.max(0, Math.min(...words.map((w) => folded.indexOf(w)).filter((i) => i >= 0)));
  let from = Math.max(0, at - before);
  // Not in the middle of a word.
  if (from) from = Math.min(at, (text.indexOf(' ', from) + 1) || from);
  return (from ? '…' : '') + text.slice(from, from + length).trim() + (text.length > from + length ? '…' : '');
}
