import assert from 'node:assert/strict';
import test from 'node:test';
import { addDays, copiedWeek, foldName, missingIngredients, neededIngredients, sameProduct, servingsOf, weekDays, weekStart } from './meal-plan.ts';

test('weeks start on Monday', () => {
  assert.equal(weekStart(new Date('2026-12-22T09:00:00')), '2026-12-21');
  assert.equal(weekStart(new Date('2026-12-27T23:00:00')), '2026-12-21');
  assert.equal(weekStart(new Date('2026-12-21T00:30:00')), '2026-12-21');
  assert.deepEqual(weekDays('2026-12-28').slice(-2), ['2027-01-02', '2027-01-03']);
  assert.equal(addDays('2026-03-28', 2), '2026-03-30');
});

test('names match without case or diacritics, Turkish letters included', () => {
  assert.equal(foldName('  IŞIK  Çiğ-Köfte '), 'isik cig kofte');
  assert.equal(foldName('İnce Bulgur'), 'ince bulgur');
  assert.ok(sameProduct('Domates', 'cherry domates'));
  assert.ok(sameProduct('SOĞAN', 'sogan'));
  assert.ok(!sameProduct('su', 'susam'));
  assert.equal(servingsOf('4 kişilik'), 4);
  assert.equal(servingsOf('yok'), null);
});

const recipes = [
  {
    id: 'r1', title: 'Menemen', servings: '2 kişilik',
    ingredients: [
      { name: 'yumurta', quantity: 4, unit: 'pcs' },
      { name: 'domates', quantity: 200, unit: 'g' },
      { name: 'tuz', quantity: null, unit: null },
    ],
  },
  { id: 'r2', title: 'Çorba', servings: null, ingredients: [{ name: 'Domates', quantity: 0.5, unit: 'kg' }, { name: 'nane', quantity: null, unit: null }] },
];

test('ingredients are scaled to servings and summed per product', () => {
  const needed = neededIngredients(
    [
      { date: '2026-12-21', slot: 'breakfast', recipe_id: 'r1', title: 'Menemen', servings: 4 },
      { date: '2026-12-22', slot: 'dinner', recipe_id: 'r2', title: 'Çorba', servings: 6 },
      { date: '2026-12-23', slot: 'lunch', recipe_id: null, title: 'Dışarıda' },
      { date: '2026-12-24', slot: 'lunch', recipe_id: 'gone', title: 'Silinmiş' },
    ],
    recipes,
  );
  const domates = needed.find((n) => n.name === 'domates')!;
  // 200 g × 2 for four people, plus 0.5 kg (the soup has no servings, so it is not scaled).
  assert.equal(domates.quantity, 900);
  assert.equal(domates.unit, 'g');
  assert.deepEqual(domates.recipes, ['Menemen', 'Çorba']);
  assert.equal(needed.find((n) => n.name === 'yumurta')!.quantity, 8);
});

test('what the fridge and the open shopping list hold is left out', () => {
  const needed = neededIngredients([{ date: '2026-12-21', slot: 'breakfast', recipe_id: 'r1', title: 'Menemen' }, { date: '2026-12-21', slot: 'dinner', recipe_id: 'r2', title: 'Çorba' }], recipes);
  const missing = missingIngredients(
    needed,
    [{ name: 'Domates', quantity: 0.3, unit: 'kg' }, { name: 'Yumurta', quantity: 10, unit: 'pcs' }],
    [{ name: 'NANE' }],
  );
  assert.deepEqual(missing.map((m) => [m.name, m.quantity, m.unit]), [['domates', 400, 'g']]);
  // An amount that cannot be compared counts as enough.
  assert.deepEqual(missingIngredients(needed, [{ name: 'domates', quantity: 1, unit: 'kutu' }, { name: 'yumurta' }], []).map((m) => m.name), ['nane']);
});

test('copying last week moves meals seven days and skips duplicates', () => {
  const copied = copiedWeek(
    [{ date: '2026-12-14', slot: 'dinner', recipe_id: 'r2', title: 'Çorba' }, { date: '2026-12-15', slot: 'lunch', title: 'Salata' }],
    [{ date: '2026-12-21', slot: 'dinner', recipe_id: 'r2', title: 'çorba' }],
  );
  assert.deepEqual(copied, [{ date: '2026-12-22', slot: 'lunch', title: 'Salata' }]);
});
