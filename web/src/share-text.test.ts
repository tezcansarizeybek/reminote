import assert from 'node:assert/strict';
import { test } from 'node:test';
import { noteContent, sharedNote, shoppingLines } from './share-text.ts';

test('a shared page keeps its name as the title', () => {
  assert.deepEqual(sharedNote('https://example.com/a', ' Güzel\n sayfa '), { title: 'Güzel sayfa', text: 'https://example.com/a' });
  assert.deepEqual(sharedNote('Güzel sayfa\r\nhttps://example.com', 'Güzel sayfa'), { title: '', text: 'Güzel sayfa\nhttps://example.com' });
  assert.deepEqual(sharedNote('', ''), { title: '', text: '' });
});

test('line breaks stay and attachments follow the text', () => {
  assert.equal(noteContent('bir\niki\n\nüç\n'), 'bir  \niki\n\nüç');
  assert.equal(noteContent('Bak', [{ id: 'a'.repeat(24), name: 'IMG [1]\n.jpg', audio: false }]), `Bak\n\n![IMG 1 .jpg](att:${'a'.repeat(24)})`);
  assert.equal(noteContent('', [{ id: 'b'.repeat(24), name: 'Ses', audio: true }]), `![Ses](att:${'b'.repeat(24)} "audio")`);
});

test('a shared list becomes shopping items', () => {
  assert.deepEqual(shoppingLines('- süt\n* 2 kg elma\n[ ] ekmek\n- [x] peynir\n✓ çay\n1. yumurta\n1,5 kg un, tuz\nhttps://example.com'), ['süt', '2 kg elma', 'ekmek', 'yumurta', '1,5 kg un', 'tuz']);
  assert.deepEqual(shoppingLines(' \n'), []);
});
