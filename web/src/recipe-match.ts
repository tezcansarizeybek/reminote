export const recipeWords = (value: string): string[] => value.toLocaleLowerCase('tr').replaceAll('ı', 'i')
  .normalize('NFKD').replace(/\p{M}/gu, '').match(/[\p{L}\p{N}]+/gu) ?? [];

const stopwords = new Set(['tarif', 'tarifi', 'tarifleri', 'nasil', 'yapilir', 'recipe', 'recipes', 'how', 'to', 'make', 've', 'ile', 'and']);

export function recipeTerms(query: string) {
  return [...new Set(recipeWords(query))].filter(term => !stopwords.has(term));
}

export function recipeScore(path: string, terms: string[]) {
  let slug = path.split('/').filter(Boolean).at(-1) ?? '';
  try { slug = decodeURIComponent(slug); } catch { return null; }
  const tokens = recipeWords(slug);
  if (!terms.length || !terms.every(term => tokens.some(token => token.startsWith(term)))) return null;
  const exact = terms.filter(term => tokens.includes(term)).length;
  return exact * 10 + (tokens.join(' ').includes(terms.join(' ')) ? 12 : 0) - tokens.length * 0.5;
}

/** Publishers use both standalone Recipe objects and WebPage.mainEntity within a graph. */
export function* recipeNodes(json: string) {
  const stack: unknown[] = [];
  try { stack.push(JSON.parse(json.trim().replace(/;$/, ''))); } catch { return; }
  while (stack.length) {
    const node = stack.pop();
    if (!node || typeof node !== 'object') continue;
    const row = node as Record<string, unknown>;
    const type = row['@type'];
    if ([type].flat().some(k => typeof k === 'string' && /^(?:https?:\/\/schema\.org\/)?Recipe$/i.test(k))) yield row;
    for (const child of Object.values(row)) if (child && typeof child === 'object') stack.push(child);
  }
}
