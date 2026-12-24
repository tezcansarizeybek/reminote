import assert from 'node:assert/strict';
import test from 'node:test';
import { recipeNodes, recipeScore, recipeTerms } from './recipe-match.ts';

test('Turkish queries match encoded slugs and rank the closest recipe first', () => {
  const q = recipeTerms('MERCİMEK ile ÇORBA nasıl yapılır?');
  assert.deepEqual(q, ['mercimek', 'corba']);
  assert.ok(recipeScore('/tarif/mercimek-%C3%A7orba/', q)! > recipeScore('/suzme-mercimek-corbasi/', q)!);
  assert.equal(recipeScore('/mercimek-koftesi/', q), null);
  assert.equal(recipeScore('/pilav/', []), null);
});
test('read nested recipe schema and skip malformed or unrelated data', () => {
  const row = { '@type': ['Thing', 'https://schema.org/Recipe'], name: 'Pilav' };
  const json = JSON.stringify({ '@graph': [{ mainEntity: row }, { '@type': 'Article' }] });
  assert.deepEqual([...recipeNodes(json + ';')], [row]);
  assert.deepEqual([...recipeNodes('{')], []);
});
