import assert from 'node:assert/strict';
import test from 'node:test';
import { MarkdownManager } from '@tiptap/markdown';
import StarterKit from '@tiptap/starter-kit';
import { planPatch, type PatchBlock } from './editor-patch.ts';

const text = (value: string): PatchBlock => ({ blank: false, text: value });
const blank: PatchBlock = { blank: true, text: '' };

test('a blank line added or removed by another device reaches the editor', () => {
  const [a, b] = [text('a'), text('b')];
  assert.deepEqual(planPatch([a, b], ['a', 'b'], ['a', '', 'b']), [{ at: 1, remove: 0, from: 1, to: 2 }]);
  assert.deepEqual(planPatch([a, blank, b], ['a', '', 'b'], ['a', 'b']), [{ at: 1, remove: 1, from: 1, to: 1 }]);
});

test('an empty paragraph at either end stays where the caret is', () => {
  const doc = [blank, text('a'), blank, text('b'), blank];
  // A blank line is added between the two paragraphs.
  assert.deepEqual(planPatch(doc, ['a', '', 'b'], ['a', '', '', 'b']), [{ at: 3, remove: 0, from: 2, to: 3 }]);
  // A blank line is removed between them.
  assert.deepEqual(planPatch(doc, ['a', '', 'b'], ['a', 'b']), [{ at: 2, remove: 1, from: 1, to: 1 }]);
});

test('an empty document takes new text without trouble', () => {
  assert.deepEqual(planPatch([blank], [], ['a']), [{ at: 0, remove: 0, from: 0, to: 1 }]);
  assert.deepEqual(planPatch([blank, blank], [], ['a', '', 'b']), [{ at: 0, remove: 0, from: 0, to: 3 }]);
});

test('nothing changes when the text is the same, and a different document is refused', () => {
  assert.deepEqual(planPatch([text('a'), blank, text('b')], ['a', '', 'b'], ['a', '', 'b']), []);
  assert.throws(() => planPatch([text('a')], ['b'], ['b']), /differs/);
});

test('a blank paragraph from another device is placed between the right Tiptap blocks', () => {
  const manager = new MarkdownManager({ extensions: [StarterKit] });
  const blocks = (markdown: string): PatchBlock[] =>
    (manager.parse(markdown).content ?? []).map((node) => ({
      blank: node.type === 'paragraph' && !node.content?.length,
      text: JSON.stringify(node),
    }));
  const doc = blocks('Satır 1\n\nSatır 2');
  const was = doc.map((b) => b.text);
  const will = blocks('Satır 1\n\n\n\n&nbsp;\n\nSatır 2').map((b) => b.text);
  assert.equal(will.length, 4);
  assert.deepEqual(planPatch(doc, was, will), [{ at: 1, remove: 0, from: 1, to: 3 }]);
});
