// Writes merges.json, the answers the Rust client has to give too: node --experimental-strip-types rust/client/tests/merges.mts
import { writeFileSync } from 'node:fs';
import { mergeText } from '../../../web/src/note-merge.ts';

let seed = 7;
const rnd = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
const WORDS = ['süt', 'ekmek', 'Toplantı', 'salı', 'günü', 'saat', 'on', '2', 'İstanbul', '明日', 'غدا', '📌', '-', '[ ]', '**', '(a)', 'ı', '&nbsp;', 'x_y', 'a\u0301'];
const SPACES = [' ', ' ', ' ', '  ', '\u00a0', '\t', ''];
const line = () => Array.from({ length: rnd(6) }, () => WORDS[rnd(WORDS.length)] + SPACES[rnd(SPACES.length)]).join('');
const text = () => Array.from({ length: rnd(8) }, line).join(rnd(4) ? '\n' : '\n\n');
function edit(t: string): string {
  const parts = rnd(2) ? t.split('\n') : t.split(' ');
  const glue = parts.length === t.split('\n').length ? '\n' : ' ';
  for (let n = rnd(4); n >= 0; n--) {
    const at = rnd(parts.length + 1), word = rnd(2) ? line() : WORDS[rnd(WORDS.length)];
    if (rnd(3) === 0) parts.splice(at, 1);
    else if (rnd(2)) parts.splice(at, 0, word);
    else if (at < parts.length) parts[at] = rnd(2) ? word : parts[at] + word;
  }
  return parts.join(glue);
}
const cases = Array.from({ length: 1000 }, () => {
  const base = text(), mine = edit(base), theirs = rnd(8) ? edit(base) : mine + line();
  return [base, mine, theirs, mergeText(base, mine, theirs)];
});
writeFileSync(new URL('merges.json', import.meta.url), '[\n' + cases.map((c) => JSON.stringify(c)).join(',\n') + '\n]\n');
