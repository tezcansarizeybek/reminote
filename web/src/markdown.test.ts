import assert from 'node:assert/strict';
import test from 'node:test';
import { MarkdownManager } from '@tiptap/markdown';
import StarterKit from '@tiptap/starter-kit';
import { renderMarkdown } from './markdown.ts';
import { noteMarkdown, readableNoteMarkdown } from './note-markdown.ts';

const manager = new MarkdownManager({ extensions: [StarterKit] });

const texts = (markdown: string) =>
  manager.parse(markdown).content?.map((node) => (node.content ?? []).map((child) => child.text ?? '').join('')) ?? [];

const paragraph = (text: string) => (text ? { type: 'paragraph', content: [{ type: 'text', text }] } : { type: 'paragraph', content: [] });

test('blank lines between paragraphs survive saving and opening a note again', () => {
  for (const blank of [1, 2, 3]) {
    const doc = {
      type: 'doc',
      content: [paragraph('Satır 1'), ...Array.from({ length: blank }, () => paragraph('')), paragraph('Satır 2')],
    };
    const saved = noteMarkdown(manager.serialize(doc));
    assert.deepEqual(texts(saved), ['Satır 1', ...Array<string>(blank).fill(''), 'Satır 2']);
  }
});

test('blank lines inside a code block are kept as they were', () => {
  const doc = { type: 'doc', content: [{ type: 'codeBlock', content: [{ type: 'text', text: 'a\n\n\nb' }] }] };
  assert.equal(noteMarkdown(manager.serialize(doc)), '```\na\n\n\nb\n```');
});

test('previews and the Markdown export show the same blank lines as the editor', () => {
  for (const blank of [1, 2, 3]) {
    const doc = {
      type: 'doc',
      content: [paragraph('Satır 1'), ...Array.from({ length: blank }, () => paragraph('')), paragraph('Satır 2')],
    };
    const saved = noteMarkdown(manager.serialize(doc));
    const readable = readableNoteMarkdown(saved);
    assert.equal((renderMarkdown(readable).match(/<p>&nbsp;<\/p>/g) ?? []).length, blank);
    // And another Markdown reader still gives the editor its blank paragraphs back.
    assert.deepEqual(texts(readable), ['Satır 1', ...Array<string>(blank).fill(''), 'Satır 2']);
  }
});

test('readable note Markdown leaves ordinary text and code blocks alone', () => {
  assert.equal(readableNoteMarkdown('a\n\nb'), 'a\n\nb');
  assert.equal(readableNoteMarkdown('a\n\n\nb'), 'a\n\nb');
  assert.equal(readableNoteMarkdown('```\na\n\n\n\nb\n```'), '```\na\n\n\n\nb\n```');
  assert.equal(readableNoteMarkdown('\r\n\r\nSatır'), '&nbsp;\n\nSatır');
});
