import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ingredientName } from './ingredient-name.ts';

test('keeps only the thing to buy', () => {
  assert.equal(ingredientName('1 dal maydanoz'), 'Maydanoz');
  assert.equal(ingredientName('2 yemek kaşığı zeytinyağı'), 'Zeytinyağı');
  assert.equal(ingredientName('1 adet büyük kuru soğan, ince doğranmış'), 'Kuru soğan');
  assert.equal(ingredientName('3 diş sarımsak'), 'Sarımsak');
  assert.equal(ingredientName('1,5 su bardağı un (elenmiş)'), 'Un');
  assert.equal(ingredientName('Yarım demet dereotu'), 'Dereotu');
  assert.equal(ingredientName('2 cups of flour'), 'Flour');
});

test('drops what nobody buys', () => {
  assert.equal(ingredientName('2 su bardağı ılık su'), null);
  assert.equal(ingredientName('1 su bardağı su'), null);
  assert.equal(ingredientName(''), null);
});
