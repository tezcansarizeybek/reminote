import assert from 'node:assert/strict';
import test from 'node:test';
import { badName, buildTree, folderPaths, namesIn, normalizePath, parentOf, rebase, uniqueName } from './doc-paths.ts';

test('paths are tidied and ".." never climbs out', () => {
  assert.equal(normalizePath(' /a\\b//c.txt '), 'a/b/c.txt');
  assert.equal(normalizePath('a/./../b/'), 'a/b/');
  assert.equal(normalizePath('/'), '');
  assert.equal(parentOf('a/b/c.txt'), 'a/b');
  assert.equal(parentOf('a/b/'), 'a');
  assert.equal(parentOf('c.txt'), '');
});

test('names with slashes or nothing in them are refused', () => {
  assert.equal(badName('a/b'), 'chars');
  assert.equal(badName('  '), 'empty');
  assert.equal(badName('..'), 'empty');
  assert.equal(badName('notes.md'), null);
});

test('the tree comes from paths, with empty folders kept by markers', () => {
  const tree = buildTree([
    { id: '1', path: 'src/main.ts' },
    { id: '2', path: 'README.md' },
    { id: '3', path: 'src/lib/util10.ts' },
    { id: '4', path: 'src/lib/util9.ts' },
    { id: '5', path: 'empty/' },
    { id: '6', path: 'src/' },
  ]);
  assert.deepEqual(tree.folders.map((f) => f.name), ['empty', 'src']);
  assert.equal(tree.folders[0].marker, '5');
  assert.deepEqual(tree.files.map((f) => f.path), ['README.md']);
  const src = tree.folders[1];
  assert.equal(src.marker, '6');
  assert.deepEqual(src.files.map((f) => f.id), ['1']);
  assert.deepEqual(src.folders[0].files.map((f) => f.name), ['util9.ts', 'util10.ts']);
  assert.deepEqual(folderPaths(tree), ['', 'empty', 'src', 'src/lib']);
});

test('moving a folder rewrites everything under it and nothing else', () => {
  assert.equal(rebase('src/lib/a.ts', 'src', 'code'), 'code/lib/a.ts');
  assert.equal(rebase('src/', 'src', 'old/src'), 'old/src/');
  assert.equal(rebase('srcx/a.ts', 'src', 'code'), 'srcx/a.ts');
  assert.equal(rebase('a.ts', '', 'in'), 'in/a.ts');
});

test('copies get a free name', () => {
  assert.equal(uniqueName('a.txt', new Set(['a.txt', 'a (2).txt'])), 'a (3).txt');
  assert.equal(uniqueName('Makefile', new Set(['Makefile'])), 'Makefile (2)');
  assert.equal(uniqueName('new', new Set()), 'new');
  assert.deepEqual([...namesIn([{ id: '1', path: 'a/b.txt' }, { id: '2', path: 'a/c/d.txt' }, { id: '3', path: 'a/' }, { id: '4', path: 'e.txt' }], 'a')].sort(), ['b.txt', 'c']);
});
