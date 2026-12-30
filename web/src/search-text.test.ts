import assert from 'node:assert/strict';
import test from 'node:test';
import { excerpt, foldText, matches, plainText, wordsOf } from './search-text.ts';

test('case and accents do not matter', () => {
  assert.equal(foldText('IĞDIR İzmir Şöğüt'), 'igdir izmir sogut');
  for (const s of ['İstanbul’da 🎂 çay', 'Straße ﬁn', 'é́x']) assert.equal(foldText(s).length, s.normalize('NFC').length, s);
  assert.ok(matches(foldText('Çilek reçeli'), wordsOf('RECEL')) > 0);
});
test('every word is needed, the phrase counts more', () => {
  const text = foldText('Kira sözleşmesi yarın bitiyor');
  assert.equal(matches(text, wordsOf('kira araba')), 0);
  assert.ok(matches(text, wordsOf('kira sözleşme')) > matches(text, wordsOf('sözleşme kira')));
  assert.ok(matches(text, wordsOf('yarın')) > matches(text, wordsOf('arın')));
});
test('text without its Markdown', () => {
  assert.equal(plainText('# Liste\n- [ ] **süt**\n- [x] [ekmek](https://x.y)\n![foto](reminote:ab)\n\n> alıntı'), 'Liste süt ekmek alıntı');
  assert.equal(plainText('İlk\n\n&nbsp;\n\n&nbsp;\n\nSon'), 'İlk Son');
});
test('an excerpt shows the word', () => {
  const text = 'a '.repeat(80) + 'aranan kelime burada ' + 'b '.repeat(80), out = excerpt(text, foldText(text), wordsOf('kelime'));
  assert.ok(out.includes('kelime') && out.startsWith('…') && out.endsWith('…') && out.length < 100);
  assert.equal(excerpt('kısa not', 'kisa not', ['not']), 'kısa not');
});
