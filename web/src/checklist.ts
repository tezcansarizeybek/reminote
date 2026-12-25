// The checklist items of a Markdown source, numbered the way the rendered checkboxes are:
// quoted ones count, those inside a fenced code block and empty ones do not.

const ITEM = /^((?:\s*>)*\s*(?:(?:[-*+]|\d+[.)])\s+)+\[)([ xX])(\][ \t]+)(\S.*)$/;
const FENCE = /^(?:\s*>)*\s*(?:(?:[-*+]|\d+[.)])\s+)*(`{3,}|~{3,})(.*)$/;

function mapItems(source: string, each: (item: RegExpMatchArray, index: number) => string): string {
  let index = 0;
  let fence = '';
  return source.split('\n').map((line) => {
    const mark = line.match(FENCE);
    if (fence) {
      if (mark && mark[1][0] === fence[0] && mark[1].length >= fence.length && !mark[2].trim()) fence = '';
      return line;
    }
    if (mark && !(mark[1][0] === '`' && mark[2].includes('`'))) {
      fence = mark[1];
      return line;
    }
    const item = line.match(ITEM);
    return item ? each(item, index++) : line;
  }).join('\n');
}

export function checklistItems(source: string): { text: string; done: boolean }[] {
  const out: { text: string; done: boolean }[] = [];
  mapItems(source, (m) => {
    out.push({ done: m[2] !== ' ', text: m[4] });
    return m[0];
  });
  return out;
}

/** Flips the n-th checklist item of the Markdown source. */
export const toggleTask = (source: string, index: number, checked: boolean) =>
  mapItems(source, (m, i) => (i === index ? `${m[1]}${checked ? 'x' : ' '}${m[3]}${m[4]}` : m[0]));
