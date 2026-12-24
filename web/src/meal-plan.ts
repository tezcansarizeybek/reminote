// Week arithmetic and the "what do we still need to buy" calculation for the meal plan.
// Kept free of browser and app imports so it runs under node's test runner.

export type PlanIngredient = { raw?: string; name: string; quantity: number | null; unit: string | null };
export type PlanRecipe = { id: string; title: string; servings: string | null; ingredients: PlanIngredient[] };
export type PlannedMeal = { date: string; slot: string; recipe_id?: string | null; title: string; servings?: number | null };
export type Needed = { name: string; quantity: number | null; unit: string | null; recipes: string[]; recipe_id: string | null };
export type Stock = { name: string; quantity?: number | null; unit?: string | null };

const pad = (n: number) => String(n).padStart(2, '0');

/** 'YYYY-MM-DD' of a local date. */
export const dateKey = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

/** Noon avoids a day jump when a DST change falls on that date. */
export const fromKey = (key: string) => {
  const [y, m, d] = key.split('-').map(Number);
  return new Date(y, m - 1, d, 12);
};

export const addDays = (key: string, days: number) => {
  const d = fromKey(key);
  d.setDate(d.getDate() + days);
  return dateKey(d);
};

/** The Monday of the week `d` falls in. */
export const weekStart = (d: Date) => {
  const key = dateKey(d);
  return addDays(key, -((fromKey(key).getDay() + 6) % 7));
};

export const weekDays = (monday: string) => Array.from({ length: 7 }, (_, i) => addDays(monday, i));

/** Lower case without diacritics, with Turkish İ/I handled before the generic fold. */
export const foldName = (s: unknown) =>
  String(s ?? '')
    .replace(/İ/g, 'i')
    .replace(/I/g, 'ı')
    .toLocaleLowerCase('tr')
    .replace(/ı/g, 'i')
    .normalize('NFD')
    .replace(/\p{M}+/gu, '')
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();

/** Same product: equal names, or one name's words appear whole in the other ("domates" / "cherry domates"). */
export const sameProduct = (a: unknown, b: unknown) => {
  const x = foldName(a), y = foldName(b);
  if (!x || !y) return false;
  return x === y || ` ${x} `.includes(` ${y} `) || ` ${y} `.includes(` ${x} `);
};

/** First number in "4 kişilik", "2-3 servings", "6". */
export const servingsOf = (text: unknown) => {
  const m = String(text ?? '').match(/\d+(?:[.,]\d+)?/);
  const n = m ? Number(m[0].replace(',', '.')) : NaN;
  return Number.isFinite(n) && n > 0 ? n : null;
};

const BASE: Record<string, [string, number]> = { kg: ['g', 1000], g: ['g', 1], l: ['ml', 1000], ml: ['ml', 1] };

/** b expressed in a's unit, when the two units are the same or convertible (g↔kg, ml↔l). */
const inUnitOf = (unitA: string | null, b: number, unitB: string | null) => {
  if (unitA === unitB) return b;
  const sa = unitA ? BASE[unitA] : undefined, sb = unitB ? BASE[unitB] : undefined;
  if (!sa || !sb || sa[0] !== sb[0]) return null;
  return (b * sb[1]) / sa[1];
};

const round = (n: number) => Math.round(n * 100) / 100;

/** Ingredients of the planned recipe meals, scaled to each meal's servings and summed per product. */
export function neededIngredients(meals: PlannedMeal[], recipes: PlanRecipe[]): Needed[] {
  const byId = new Map(recipes.map((r) => [r.id, r]));
  const out: Needed[] = [];
  for (const meal of meals) {
    const recipe = meal.recipe_id ? byId.get(meal.recipe_id) : undefined;
    if (!recipe) continue;
    const base = servingsOf(recipe.servings);
    const factor = base && meal.servings && meal.servings > 0 ? meal.servings / base : 1;
    for (const ing of recipe.ingredients ?? []) {
      const name = (ing.name || ing.raw || '').trim();
      if (!name) continue;
      const quantity = ing.quantity == null ? null : round(ing.quantity * factor);
      const unit = ing.unit ?? null;
      const same = out.find((n) => foldName(n.name) === foldName(name) && (
        (n.quantity == null && quantity == null && n.unit === unit) ||
        (n.quantity != null && quantity != null && inUnitOf(n.unit, quantity, unit) != null)
      ));
      if (same) {
        if (same.quantity != null && quantity != null) same.quantity = round(same.quantity + inUnitOf(same.unit, quantity, unit)!);
        if (!same.recipes.includes(recipe.title)) same.recipes.push(recipe.title);
      } else out.push({ name, quantity, unit, recipes: [recipe.title], recipe_id: recipe.id });
    }
  }
  return out;
}

/** Things every kitchen is assumed to have, so they never land on the list. */
export const STAPLES = ['su', 'tuz', 'karabiber', 'sicak su', 'ilik su', 'soguk su', 'water', 'salt', 'pepper'];

/**
 * What still has to be bought: needed minus what the fridge holds (a known amount in a compatible
 * unit is subtracted, otherwise having the product counts as enough), minus what is already open
 * on the shopping list.
 */
export function missingIngredients(needed: Needed[], fridge: Stock[], openShopping: Stock[]): Needed[] {
  const out: Needed[] = [];
  for (const n of needed) {
    if (STAPLES.includes(foldName(n.name))) continue;
    if (openShopping.some((s) => sameProduct(s.name, n.name))) continue;
    const home = fridge.filter((f) => sameProduct(f.name, n.name));
    if (!home.length) {
      out.push({ ...n, recipes: [...n.recipes] });
      continue;
    }
    if (n.quantity == null) continue;
    let left: number | null = n.quantity;
    for (const f of home) {
      const have = f.quantity == null ? null : inUnitOf(n.unit, Number(f.quantity), f.unit ?? null);
      if (have == null) {
        left = null;
        break;
      }
      left -= have;
    }
    if (left != null && left > 0) out.push({ ...n, quantity: round(left), recipes: [...n.recipes] });
  }
  return out;
}

/** Meals of last week moved seven days on, leaving out those already planned the same way. */
export function copiedWeek<T extends PlannedMeal>(previous: T[], current: PlannedMeal[]): T[] {
  const key = (m: PlannedMeal) => `${m.date}|${m.slot}|${m.recipe_id ?? ''}|${foldName(m.title)}`;
  const taken = new Set(current.map(key));
  return previous.map((m) => ({ ...m, date: addDays(m.date, 7) })).filter((m) => !taken.has(key(m)));
}
