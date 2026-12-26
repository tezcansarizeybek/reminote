import { calculate } from './core.ts';
import { foodKey } from './food-key.ts';

// English text queries for OWL-ViT. No training data or per-product classifier is required.
export const products: [prompt: string, name: string, category: string][] = [
  ['milk carton', 'Süt', 'dairy'], ['milk bottle', 'Süt', 'dairy'],
  ['yogurt cup', 'Yoğurt', 'dairy'], ['cheese', 'Peynir', 'dairy'], ['butter', 'Tereyağı', 'dairy'],
  ['egg carton', 'Yumurta', 'eggs'], ['eggs', 'Yumurta', 'eggs'],
  ['ketchup bottle', 'Ketçap', 'sauces'], ['mayonnaise jar', 'Mayonez', 'sauces'],
  ['jar of pickles', 'Turşu', 'deli'], ['jar of olives', 'Zeytin', 'deli'], ['jar of jam', 'Reçel', 'deli'],
  ['water bottle', 'Su', 'beverages'], ['bottle of orange juice', 'Portakal suyu', 'beverages'], ['bottle of fruit juice', 'Meyve suyu', 'beverages'],
  ['soda can', 'Gazlı içecek', 'beverages'], ['bread', 'Ekmek', 'bakery'],
  ['chicken meat', 'Tavuk', 'meat'], ['sausages', 'Sosis', 'deli'], ['fish', 'Balık', 'seafood'],
  ['tomato', 'Domates', 'produce'], ['cherry tomatoes', 'Çeri domates', 'produce'], ['cucumber', 'Salatalık', 'produce'], ['carrot', 'Havuç', 'produce'],
  ['bell pepper', 'Biber', 'produce'], ['lettuce', 'Marul', 'produce'], ['spinach', 'Ispanak', 'produce'],
  ['zucchini', 'Kabak', 'produce'], ['eggplant', 'Patlıcan', 'produce'], ['cabbage', 'Lahana', 'produce'],
  ['broccoli', 'Brokoli', 'produce'], ['cauliflower', 'Karnabahar', 'produce'], ['onion', 'Soğan', 'produce'],
  ['mushroom', 'Mantar', 'produce'], ['celery', 'Kereviz', 'produce'], ['corn', 'Mısır', 'produce'],
  ['apple', 'Elma', 'fruits'], ['orange fruit', 'Portakal', 'fruits'], ['pear', 'Armut', 'fruits'],
  ['lime fruit', 'Misket limonu', 'fruits'], ['grapefruit', 'Greyfurt', 'fruits'], ['lemon', 'Limon', 'fruits'], ['banana', 'Muz', 'fruits'], ['strawberry', 'Çilek', 'fruits'],
  ['grapes', 'Üzüm', 'fruits'], ['blueberries', 'Yaban mersini', 'fruits'], ['avocado', 'Avokado', 'fruits'],
  ['watermelon', 'Karpuz', 'fruits'], ['pineapple', 'Ananas', 'fruits'],
];

export const minimumScore = 0.22;

type Box = { xmin: number; ymin: number; xmax: number; ymax: number };
export type Detection = { label: string; score: number; box: Box };
export type ScanEvent = { type: 'loading'; percent: number } | { type: 'running' } | { type: 'error' }
  | { type: 'results'; detections: Detection[] };

// Keep one representative crop per product. Counting individual pieces inside
// a package or behind other objects is left to the person reviewing the photo.
export function suggestions(detections: Detection[], turkish: boolean, previousNames: string[] = []) {
  const known = detections.flatMap(({ label, score, box }) => {
    const product = products.find(([prompt]) => prompt === label);
    if (!product || !Number.isFinite(score) || !Object.values(box).every(Number.isFinite)) return [];
    return [{ name: turkish ? product[1] : product[0], category: product[2], score, box }];
  });
  const kept = calculate<[index: number, box: Box][]>('suggestions', [
    known.map(({ name, score, box }, index) => ({ index, key: foodKey(name), score, region: box })),
    previousNames.map(foodKey), minimumScore,
  ]);
  return kept.map(([index, box]) => ({ name: known[index].name, category: known[index].category, box }));
}

// Only compare against the chosen inventory. An unchecked suggestion never blocks a manual correction.
export function reviewMatches<T extends { name: string; _space?: unknown }>(
  rows: { name: string; checked: boolean }[], inventory: T[], space: string | null,
) {
  const existing = new Map<string, T[]>();
  for (const item of inventory) {
    if ((item._space ?? null) !== space) continue;
    const key = foodKey(item.name);
    if (!existing.has(key)) existing.set(key, []);
    existing.get(key)!.push(item);
  }
  const counts = new Map<string, number>();
  const keys = rows.map(({ name, checked }) => {
    const key = foodKey(name);
    if (checked) counts.set(key, (counts.get(key) ?? 0) + 1);
    return key;
  });
  return keys.map((key, i) => ({
    key, duplicate: rows[i].checked && (counts.get(key) ?? 0) > 1, matches: existing.get(key) ?? [],
  }));
}
