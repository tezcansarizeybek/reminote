// Extra suggestions for the Files editor, on top of what each language brings: words from the other
// open files, and a few snippets for languages whose CodeMirror package has none.
import { completeAnyWord, snippetCompletion as s, type Completion, type CompletionContext, type CompletionResult, type CompletionSource } from '@codemirror/autocomplete';

const SNIPPETS: Record<string, Completion[]> = {
  HTML: [
    s('<!DOCTYPE html>\n<html lang="${tr}">\n<head>\n\t<meta charset="utf-8">\n\t<meta name="viewport" content="width=device-width, initial-scale=1">\n\t<title>${Title}</title>\n</head>\n<body>\n\t${}\n</body>\n</html>\n', { label: 'html5', detail: 'skeleton', type: 'keyword' }),
    s('<a href="${url}">${text}</a>', { label: 'a', detail: 'link', type: 'keyword' }),
    s('<ul>\n\t<li>${}</li>\n</ul>', { label: 'ul', detail: 'list', type: 'keyword' }),
    s('<script src="${main.js}"></script>', { label: 'script', detail: 'src', type: 'keyword' }),
    s('<link rel="stylesheet" href="${style.css}">', { label: 'link', detail: 'stylesheet', type: 'keyword' }),
  ],
  CSS: [
    s('@media (max-width: ${760}px) {\n\t${}\n}', { label: '@media', detail: 'query', type: 'keyword' }),
    s('display: flex;\nalign-items: ${center};\ngap: ${8px};', { label: 'flex', detail: 'layout', type: 'keyword' }),
    s('display: grid;\ngrid-template-columns: ${repeat(2, 1fr)};\ngap: ${8px};', { label: 'grid', detail: 'layout', type: 'keyword' }),
    s('@keyframes ${name} {\n\tfrom { ${} }\n\tto { }\n}', { label: '@keyframes', detail: 'animation', type: 'keyword' }),
  ],
  Python: [
    s('def ${name}(${args}):\n\t${pass}', { label: 'def', detail: 'function', type: 'keyword' }),
    s('class ${Name}:\n\tdef __init__(self${, args}):\n\t\t${pass}', { label: 'class', detail: 'definition', type: 'keyword' }),
    s('for ${item} in ${items}:\n\t${pass}', { label: 'for', detail: 'loop', type: 'keyword' }),
    s('if ${condition}:\n\t${pass}', { label: 'if', detail: 'block', type: 'keyword' }),
    s('with open(${path}, encoding="utf-8") as ${f}:\n\t${pass}', { label: 'with open', detail: 'file', type: 'keyword' }),
    s('try:\n\t${pass}\nexcept ${Exception} as e:\n\t${raise}', { label: 'try', detail: 'block', type: 'keyword' }),
    s('if __name__ == "__main__":\n\t${main()}', { label: 'main', detail: 'entry point', type: 'keyword' }),
  ],
  Markdown: [
    s('| ${Column} | ${Column} |\n| --- | --- |\n| ${} |  |', { label: 'table', detail: 'Markdown', type: 'keyword' }),
    s('```${lang}\n${}\n```', { label: 'code', detail: 'block', type: 'keyword' }),
    s('- [ ] ${}', { label: 'task', detail: 'checkbox', type: 'keyword' }),
    s('[${text}](${url})', { label: 'link', detail: 'Markdown', type: 'keyword' }),
  ],
  SQL: [
    s('SELECT ${columns}\nFROM ${table}\nWHERE ${condition};', { label: 'select', detail: 'query', type: 'keyword' }),
    s('INSERT INTO ${table} (${columns})\nVALUES (${values});', { label: 'insert', detail: 'query', type: 'keyword' }),
    s('UPDATE ${table}\nSET ${column} = ${value}\nWHERE ${condition};', { label: 'update', detail: 'query', type: 'keyword' }),
    s('CREATE TABLE ${name} (\n\tid INTEGER PRIMARY KEY,\n\t${}\n);', { label: 'create table', detail: 'DDL', type: 'keyword' }),
  ],
  Shell: [
    s('#!/usr/bin/env bash\nset -euo pipefail\n\n${}', { label: 'bash', detail: 'script header', type: 'keyword' }),
    s('if [ ${condition} ]; then\n\t${}\nfi', { label: 'if', detail: 'block', type: 'keyword' }),
    s('for ${f} in ${list}; do\n\t${}\ndone', { label: 'for', detail: 'loop', type: 'keyword' }),
  ],
  Java: [
    s('public class ${Name} {\n\tpublic static void main(String[] args) {\n\t\t${}\n\t}\n}', { label: 'main', detail: 'class', type: 'keyword' }),
    s('for (int ${i} = 0; ${i} < ${n}; ${i}++) {\n\t${}\n}', { label: 'for', detail: 'loop', type: 'keyword' }),
  ],
  'C++': [s('for (int ${i} = 0; ${i} < ${n}; ${i}++) {\n\t${}\n}', { label: 'for', detail: 'loop', type: 'keyword' }), s('int main() {\n\t${}\n\treturn 0;\n}', { label: 'main', detail: 'function', type: 'keyword' })],
  C: [s('for (int ${i} = 0; ${i} < ${n}; ${i}++) {\n\t${}\n}', { label: 'for', detail: 'loop', type: 'keyword' }), s('int main(void) {\n\t${}\n\treturn 0;\n}', { label: 'main', detail: 'function', type: 'keyword' })],
  Go: [s('func ${name}(${}) {\n\t\n}', { label: 'func', detail: 'function', type: 'keyword' }), s('if err != nil {\n\treturn ${err}\n}', { label: 'iferr', detail: 'error check', type: 'keyword' })],
  Rust: [s('fn ${name}(${}) {\n\t\n}', { label: 'fn', detail: 'function', type: 'keyword' }), s('for ${item} in ${items} {\n\t${}\n}', { label: 'for', detail: 'loop', type: 'keyword' })],
  PHP: [s('function ${name}(${}) {\n\t\n}', { label: 'function', detail: 'definition', type: 'keyword' }), s('foreach (${items} as ${item}) {\n\t${}\n}', { label: 'foreach', detail: 'loop', type: 'keyword' })],
};
SNIPPETS.SCSS = SNIPPETS.LESS = SNIPPETS.CSS;
SNIPPETS.Vue = SNIPPETS.HTML;

/** Snippets for a language, offered where the language's own completions do not already have them. */
export function snippetSource(lang: string): CompletionSource | null {
  const list = SNIPPETS[lang];
  if (!list) return null;
  return (ctx: CompletionContext): CompletionResult | null => {
    const word = ctx.matchBefore(/[\w@<-]+/);
    if (!word || (word.from === word.to && !ctx.explicit)) return null;
    return { from: word.text.startsWith('<') ? word.from + 1 : word.from, options: list, validFor: /^[\w@-]*$/ };
  };
}

const WORD = /[\p{L}_$][\p{L}\p{N}_$]{2,}/gu;
const cache = new Map<string, { text: string; words: string[] }>();

/** Words of the other open files (and this one, through completeAnyWord). */
export function openFileWords(others: () => { key: string; text: string }[]): CompletionSource {
  return async (ctx) => {
    const here = await completeAnyWord(ctx);
    const word = ctx.matchBefore(/[\p{L}_$][\p{L}\p{N}_$]*/u);
    if (!word || word.to - word.from < 2) return here;
    const seen = new Set(here?.options.map((o) => o.label) ?? []);
    const extra: Completion[] = [];
    for (const doc of others()) {
      let hit = cache.get(doc.key);
      if (!hit || hit.text !== doc.text) {
        hit = { text: doc.text, words: [...new Set(doc.text.slice(0, 400_000).match(WORD) ?? [])] };
        cache.set(doc.key, hit);
      }
      for (const w of hit.words) {
        if (seen.has(w) || w === word.text) continue;
        seen.add(w);
        extra.push({ label: w, type: 'text', boost: -10 });
      }
    }
    if (!extra.length) return here;
    return { from: word.from, options: [...(here?.options ?? []), ...extra], validFor: /^[\p{L}\p{N}_$]*$/u };
  };
}
