import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import test from 'node:test';

const directory = new URL('./locales/', import.meta.url);
const readCatalog = (file: string): Record<string, string> =>
  JSON.parse(readFileSync(new URL(file, directory), 'utf8'));
const parameters = (message: string) => [...message.matchAll(/\{\{p\d+\}\}/g)].map(([name]) => name).sort();

test('all 15 locale catalogs cover the same messages and preserve interpolation', () => {
  const files = readdirSync(directory).filter((name) => name.endsWith('.json'));
  assert.equal(files.length, 15);
  const source = readCatalog('tr.json');
  const keys = Object.keys(source).sort();
  for (const file of files) {
    const messages = readCatalog(file);
    assert.deepEqual(Object.keys(messages).sort(), keys, file);
    for (const key of keys) {
      assert.ok(messages[key].trim(), `${file}: ${key} is empty`);
      // A line of its own in a one-line text is a neighbour's that slipped in.
      assert.equal(messages[key].split('\n').length, source[key].split('\n').length, `${file}: ${key} has lines of another text`);
      assert.deepEqual(parameters(messages[key]), parameters(source[key]), `${file}: ${key}`);
    }
  }
});
