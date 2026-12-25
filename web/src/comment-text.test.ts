import assert from 'node:assert/strict';
import test from 'node:test';
import { handles, mentionedIn, parts, typedMention } from './comment-text.ts';

const people = [
  { uid: 'a', email: 'ali@example.test' },
  { uid: 'c', email: 'ali.can@example.test' },
  { uid: 'b', email: 'Bora@example.test' },
];

test('mentions are found by name, whatever the case and punctuation around them', () => {
  assert.deepEqual(mentionedIn('@bora bakar mısın?', people), ['b']);
  assert.deepEqual(mentionedIn("(@BORA), @bora'ya sor. @ali.", people), ['b', 'a']);
  assert.deepEqual(mentionedIn('@ali.can', people), ['c']);
});

test('addresses, longer names and strangers are not mentions', () => {
  assert.deepEqual(mentionedIn('x@bora @boracan @bora.k @zeynep bora @', people), []);
  assert.deepEqual(mentionedIn('@bora', []), []);
});

test('people with the same name are told apart by their whole address', () => {
  const twins = [{ uid: '1', email: 'ali@a.test' }, { uid: '2', email: 'ali@b.test' }, { uid: '3', email: '' }];
  assert.deepEqual([...handles(twins)], [['1', 'ali@a.test'], ['2', 'ali@b.test']]);
  assert.deepEqual(mentionedIn('@ali ve @ali@b.test', twins), ['2']);
});

test('nothing of the text is lost, and links end before the punctuation', () => {
  const text = 'Bak: https://example.test/a?b=1. @bora\n<b>';
  const cut = parts(text, people);
  assert.equal(cut.map((p) => p.text).join(''), text);
  assert.deepEqual(cut.filter((p) => p.kind !== 'text').map((p) => p.text), ['https://example.test/a?b=1', '@bora']);
});

test('the name being typed is the one before the caret', () => {
  assert.deepEqual(typedMention('selam @bo', 9), { from: 6, query: 'bo' });
  assert.deepEqual(typedMention('@', 1), { from: 0, query: '' });
  assert.equal(typedMention('a@bo', 4), null);
  assert.equal(typedMention('@bora tamam', 11), null);
});
