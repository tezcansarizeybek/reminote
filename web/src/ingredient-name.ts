// What goes on a shopping list for one recipe line: the thing to buy, without amounts, measures or how it
// is cut ("1 dal maydanoz" -> "Maydanoz", "2 yemek kaşığı zeytinyağı" -> "Zeytinyağı"). Used when the AI
// can't be reached; the AI does the same job better (and in any language).

const MEASURES = [
  'su bardağı', 'çay bardağı', 'kahve fincanı', 'yemek kaşığı', 'tatlı kaşığı', 'çay kaşığı', 'kahve kaşığı',
  'tutam', 'dal', 'demet', 'adet', 'yaprak', 'diş', 'baş', 'avuç', 'dilim', 'parça', 'paket', 'kutu', 'kase',
  'bardak', 'kaşık', 'litre', 'lt', 'ml', 'kg', 'gr', 'g', 'gram', 'kilo', 'tane', 'kavanoz', 'şişe', 'fincan',
  'cup', 'cups', 'tbsp', 'tsp', 'tablespoons?', 'teaspoons?', 'pinch', 'bunch', 'sprigs?', 'cloves?', 'pieces?',
  'slices?', 'cans?', 'packs?', 'oz', 'lb', 'lbs', 'handful',
];
const SIZES = ['büyük', 'küçük', 'orta boy', 'orta', 'large', 'small', 'medium', 'yarım', 'çeyrek', 'half'];
const NOT_BOUGHT = /^(su|ılık su|sıcak su|soğuk su|kaynar su|buz|water|ice|warm water|cold water|hot water)$/i;

const measure = new RegExp(`^(?:(?:${SIZES.join('|')})\\s+)?(?:${MEASURES.join('|')})\\.?(?=\\s|$)\\s*`, 'iu');
const size = new RegExp(`^(?:${SIZES.join('|')})(?=\\s)\\s*`, 'iu');
const amount = /^(?:[\d.,/½¼¾⅓⅔-]+|bir|iki|üç|dört|beş|altı|yedi|sekiz|dokuz|on|one|two|three|four|five|a|an)(?=\s|$)\s*/iu;

const capitalize = (s: string) => (s ? s.charAt(0).toLocaleUpperCase('tr') + s.slice(1) : s);

/** The plain name to buy, or null when the line is not something one buys (water, ice, an empty line). */
export function ingredientName(line: string): string | null {
  let s = line
    .replace(/\([^)]*\)/g, ' ') // "(isteğe bağlı)", "(200 g)"
    .split(/(?<!\d),|,(?!\d)|[;:]| - /)[0] // "soğan, ince doğranmış" (but not "1,5")
    .replace(/\s+/g, ' ')
    .trim();
  for (let i = 0; i < 4; i++) {
    const before = s;
    s = s.replace(amount, '').replace(measure, '').replace(size, '').replace(/^(?:of|de)\s+/i, '').trim();
    if (s === before) break;
  }
  s = s.replace(/\s+(?:için|for garnish|to taste|isteğe göre|isteğe bağlı|yeteri kadar|kadar)$/i, '').trim();
  if (!s || NOT_BOUGHT.test(s)) return null;
  return capitalize(s);
}
