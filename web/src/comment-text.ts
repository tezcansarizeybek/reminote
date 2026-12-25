// The text of a comment: who "@name" means, and what to show as a mention or a link.
// No browser imports, so it runs under node's tests.

export type Person = { uid: string; email: string };
export type Part = { kind: 'text' | 'link'; text: string } | { kind: 'mention'; text: string; uid: string };

/** What to type after "@" for each person: the part before the "@" of their address, or all of it when two share that. */
export function handles(people: Person[]): Map<string, string> {
  const local = (p: Person) => p.email.split('@')[0].toLowerCase();
  return new Map(people.filter((p) => p.email).map((p) =>
    [p.uid, people.filter((other) => local(other) === local(p)).length > 1 ? p.email : p.email.split('@')[0]]));
}

const literal = (s: string) => s.replace(/[.*+?^${}()|[\]\\/-]/g, '\\$&');

/** The text cut into plain parts, links and mentions of `people`. */
export function parts(text: string, people: Person[]): Part[] {
  const byHandle = new Map([...handles(people)].map(([uid, h]) => [h.toLowerCase(), uid]));
  // Longest first: "@ali.can" is not "@ali" and ".can". A suffix may follow an apostrophe ("@bora'ya").
  const names = [...byHandle.keys()].sort((a, b) => b.length - a.length).map(literal).join('|');
  const mention = names ? `|(?<![\\p{L}\\p{N}_.+@-])@(${names})(?![\\p{L}\\p{N}_+@-]|\\.[\\p{L}\\p{N}])` : '';
  const out: Part[] = [];
  let from = 0;
  const plain = (to: number) => { if (to > from) out.push({ kind: 'text', text: text.slice(from, to) }); };
  for (const m of text.matchAll(new RegExp(`https?:\\/\\/[^\\s<>"]+${mention}`, 'giu'))) {
    const uid = m[1] && byHandle.get(m[1].toLowerCase());
    // The full stop or bracket after an address is not part of it.
    const found = uid ? m[0] : m[0].replace(/[.,;:!?)\]}'’”]+$/, '');
    plain(m.index);
    out.push(uid ? { kind: 'mention', text: found, uid } : { kind: 'link', text: found });
    from = m.index + found.length;
  }
  plain(text.length);
  return out;
}

/** The people a comment mentions, each once. */
export const mentionedIn = (text: string, people: Person[]): string[] =>
  [...new Set(parts(text, people).flatMap((p) => (p.kind === 'mention' ? [p.uid] : [])))];

/** The "@…" being typed right before the caret, or null. */
export function typedMention(text: string, caret: number): { from: number; query: string } | null {
  const m = /(?:^|[\s([{"'“‘«])@([^\s@]{0,40})$/u.exec(text.slice(0, caret));
  return m ? { from: caret - m[1].length - 1, query: m[1] } : null;
}
