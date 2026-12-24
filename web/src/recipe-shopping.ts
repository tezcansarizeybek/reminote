// Recipe ingredients onto the shopping list as plain product names ("Maydanoz", not "1 dal maydanoz").
// The AI tidies the lines when it can; otherwise a simple local clean-up does.
import { shoppingNames } from './ai';
import { foodKey } from './food';
import { t } from './i18n';
import { ingredientName } from './ingredient-name';
import { addToShopping } from './shopping';
import { toast } from './ui';

export type IngredientLine = { name: string; quantity?: number | null; unit?: string | null };

const lineOf = (i: IngredientLine) => [i.quantity ?? '', i.unit ?? '', i.name].join(' ').replace(/\s+/g, ' ').trim();

/** Adds the products behind these lines (each once); returns how many went on the list. */
export async function addIngredientsToShopping(items: IngredientLine[], recipeId: string | null = null): Promise<number> {
  const lines = items.map(lineOf).filter(Boolean);
  if (!lines.length) return 0;
  let names: string[];
  try {
    toast(t('recipes.malzemeler_duzenleniyor'));
    names = await shoppingNames(lines);
    if (!names.length) throw new Error('empty');
  } catch {
    names = lines.map(ingredientName).filter((n): n is string => !!n);
  }
  const seen = new Set<string>();
  const unique = names.filter((n) => {
    const key = foodKey(n);
    if (!key || seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  // One at a time: addToShopping merges into items written a moment before.
  for (const name of unique) await addToShopping({ name, quantity: null, unit: null, source_recipe_id: recipeId });
  return unique.length;
}
