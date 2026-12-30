import assert from 'node:assert/strict';
import test from 'node:test';
import { daysLeft, exportable, importable, isExpired, makeBackup, mergeAction, notesMarkdown, parseBackup, trashLabel } from './backup-logic.ts';

const now = Date.parse('2026-12-22T12:00:00Z');
const daysAgo = (n: number) => new Date(now - n * 86_400_000).toISOString();

test('a deleted record is labelled from whatever field its module uses', () => {
  assert.equal(trashLabel({ title: '  Shopping plan ' }), 'Shopping plan');
  assert.equal(trashLabel({ title: '', name: 'Milk' }), 'Milk');
  assert.equal(trashLabel({ content: '\n# Heading line\nmore' }), 'Heading line');
  assert.equal(trashLabel({ content: '- [ ] buy bread' }), 'buy bread');
  assert.equal(trashLabel({ amount: 42 }), '42');
  assert.equal(trashLabel({}), '');
});

test('trash entries count down 30 days and then expire', () => {
  assert.equal(daysLeft(daysAgo(0), now), 29);
  assert.equal(daysLeft(daysAgo(29.5), now), 0);
  assert.equal(daysLeft(daysAgo(40), now), 0);
  assert.equal(isExpired(daysAgo(29.9), now), false);
  assert.equal(isExpired(daysAgo(30), now), true);
  assert.equal(isExpired('not a date', now), true);
});

test('a backup keeps records without device-only fields, with their space', () => {
  const b = makeBackup({ notes: [{ id: 'a', title: 'x', _space: 's1', _from: 's1' }, { id: 'b', _space: null }] }, new Date(now));
  assert.equal(b.app, 'reminote');
  assert.equal(b.version, 1);
  assert.deepEqual(b.collections.notes, [{ id: 'a', title: 'x', space: 's1' }, { id: 'b', space: null }]);
  assert.deepEqual(exportable({ id: 'c', _local: 1 }), { id: 'c', space: null });
});

test('reading a backup rejects other files and drops what it cannot use', () => {
  assert.throws(() => parseBackup('nope', ['notes']), /not-json/);
  assert.throws(() => parseBackup('{"app":"other","collections":{}}', ['notes']), /not-backup/);
  assert.throws(() => parseBackup('{"app":"reminote","version":2,"collections":{}}', ['notes']), /newer-version/);
  const b = parseBackup(JSON.stringify({
    app: 'reminote', version: 1, exported_at: 'x',
    collections: { notes: [{ id: 'ok' }, { id: 'bad id!' }, { title: 'no id' }], trash: [{ id: 't' }], unknown: [{ id: 'u' }] },
  }), ['notes']);
  assert.deepEqual(Object.keys(b.collections), ['notes']);
  assert.deepEqual(b.collections.notes, [{ id: 'ok' }]);
});

test('an imported record goes back without device-only fields', () => {
  assert.deepEqual(importable({ id: 'a', space: 's1', title: 't', _from: 'x' }), { fields: { id: 'a', title: 't' }, space: 's1' });
  assert.deepEqual(importable({ id: 'a', space: null }), { fields: { id: 'a' }, space: null });
});

test('a backup copy replaces the one here only when it is newer', () => {
  assert.equal(mergeAction(undefined, { id: 'a' }), 'add');
  assert.equal(mergeAction({ updated_at: daysAgo(2) }, { updated_at: daysAgo(1) }), 'replace');
  assert.equal(mergeAction({ updated_at: daysAgo(1) }, { updated_at: daysAgo(2) }), 'skip');
  assert.equal(mergeAction({ updated_at: daysAgo(1) }, { updated_at: daysAgo(1) }), 'skip');
  assert.equal(mergeAction({ updated_at: daysAgo(1) }, {}), 'skip');
});

test('notes become one Markdown file, newest first', () => {
  const md = notesMarkdown(
    [
      { title: 'Old', content: 'body', updated_at: daysAgo(3), tags: ['a', 'b'], folder: 'Work' },
      { title: '', content: 'First line\nsecond', kind: 'todo', is_done: true, updated_at: daysAgo(1) },
      { title: '', content: '', updated_at: daysAgo(2) },
    ],
    { untitled: 'Untitled', folder: 'Folder', tags: 'Tags' },
    (n) => (typeof n.folder === 'string' ? n.folder : null),
  );
  assert.equal(md, [
    '## [x] First line', '', 'First line\nsecond', '',
    '---', '',
    '## Untitled', '',
    '---', '',
    '## Old', '', '**Folder:** Work  \n**Tags:** #a #b', '', 'body',
  ].join('\n') + '\n');
});

test('exported notes keep their blank lines for other Markdown readers', () => {
  const md = notesMarkdown(
    [{ title: 'Not', content: 'İlk\n\n\n\n&nbsp;\n\nSon', updated_at: daysAgo(1) }],
    { untitled: 'Untitled', folder: 'Folder', tags: 'Tags' },
    () => null,
  );
  assert.ok(md.includes('İlk\n\n&nbsp;\n\n&nbsp;\n\nSon'));
});
