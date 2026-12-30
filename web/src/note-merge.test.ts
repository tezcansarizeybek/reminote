import assert from 'node:assert/strict';
import test from 'node:test';
import { noteHead, previewText } from './note-head.ts';
import type { NoteDoc } from './sync.ts';
import { commonPairs, mergeNote, mergeText, sameNote } from './note-merge.ts';

test('note index omits bodies and transcripts but keeps attachment references and a bounded fallback title', () => {
  const id = 'a'.repeat(24);
  const content = 'x'.repeat(100000) + '![a](att:' + id + ')';
  const n = { title: 'Title', content, transcript: 'private', media: 'private', tags: ['home'] } as unknown as NoteDoc;
  const head = noteHead(n);
  assert.equal(head._firstLine, '');
  assert.equal(head._hasBody, true);
  assert.equal(head._hasPreview, true);
  assert.deepEqual(head.attachments, [id]);
  assert.equal(JSON.stringify(head).includes('private'), false);
  assert.ok(JSON.stringify(head).length < 500);
  assert.equal(noteHead({ ...n, title: '' })._firstLine.length, 160);
});

test('long notes have bounded excerpts without splitting a surrogate pair', () => {
  const text = 'a'.repeat(4096);
  assert.equal(noteHead({ title: 't', content: text } as NoteDoc)._hasPreview, false);
  assert.equal(previewText(text + 'tail'), text);
  assert.equal(previewText(text.slice(1) + '📌'), text.slice(1));
  assert.equal(previewText('📌'), '📌');
});

test('the first line used as a title skips blank-line markers', () => {
  const n = { title: '', content: '&nbsp;\n\n&nbsp;\n\nGerçek başlık\nmore' } as unknown as NoteDoc;
  assert.equal(noteHead(n)._firstLine, 'Gerçek başlık');
});

test('changes in different places are both kept', () => {
  assert.equal(mergeText('a\nb\nc\nd', 'A\nb\nc\nd', 'a\nb\nc\nD'), 'A\nb\nc\nD');
  assert.equal(mergeText('a\nb\nc', 'a\nc', 'a\nb\nc\nd'), 'a\nc\nd');
  // Neighbouring lines, and words of one line.
  assert.equal(mergeText('süt\nekmek', 'süt 2 litre\nekmek', 'süt\nekmek tam buğday'), 'süt 2 litre\nekmek tam buğday');
  assert.equal(mergeText('Toplantı salı günü saat onda', 'Toplantı çarşamba günü saat onda', 'Toplantı salı günü saat on birde'),
    'Toplantı çarşamba günü saat on birde');
});

test('one side unchanged takes the other as it is', () => {
  assert.equal(mergeText('x', 'x', 'y'), 'y');
  assert.equal(mergeText('x', 'y', 'x'), 'y');
  assert.equal(mergeText('x', 'y', 'y'), 'y');
  assert.equal(mergeText('', '', 'y'), 'y');
});

test('blank lines written or removed by one side are kept', () => {
  assert.equal(mergeText('a\n\n\n\nb', 'a\n\n\n\nb', 'a\n\n\n\n&nbsp;\n\nb'), 'a\n\n\n\n&nbsp;\n\nb');
  assert.equal(mergeText('a\n\n\n\n&nbsp;\n\nb', 'a\n\n\n\n&nbsp;\n\nb', 'a\n\n\n\nb'), 'a\n\n\n\nb');
});

test('both adding in one place keeps both', () => {
  assert.equal(mergeText('liste', 'liste\nbenim', 'liste\nonun'), 'liste\nonun\nbenim');
  assert.equal(mergeText('', 'benim', 'onun'), 'onun\nbenim');
  // One is the other with more typed: not doubled.
  assert.equal(mergeText('', 'merhaba dünya', 'merhaba'), 'merhaba dünya');
  assert.equal(mergeText('ilk satır', 'ilk satır devam ediyor', 'ilk satır devam'), 'ilk satır devam ediyor');
});

test('a word changed twice stays as here; a deletion never eats a change', () => {
  assert.equal(mergeText('saat 10', 'saat 11', 'saat 12'), 'saat 11');
  assert.equal(mergeText('a\nb\nc', 'a\nc', 'a\nb2\nc'), 'a\nb2\nc');
});

test('checklists: ticks and new items from both sides', () => {
  const base = '- [ ] süt\n- [ ] ekmek\n- [ ] yumurta';
  assert.equal(
    mergeText(base, '- [x] süt\n- [ ] ekmek\n- [ ] yumurta', '- [ ] süt\n- [ ] ekmek\n- [x] yumurta\n- [ ] peynir'),
    '- [x] süt\n- [ ] ekmek\n- [x] yumurta\n- [ ] peynir',
  );
});

test('common positions are real, ordered and as many as possible', () => {
  // Against the plain longest-common-subsequence table, on many small random lists.
  let seed = 7;
  const random = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
  for (let round = 0; round < 500; round++) {
    const make = () => Array.from({ length: random(12) }, () => 'abcd'[random(4)]);
    const [a, b] = [make(), make()];
    const pairs = commonPairs(a, b);
    pairs.forEach(([x, y], i) => {
      assert.equal(a[x], b[y]);
      if (i) assert.ok(x > pairs[i - 1][0] && y > pairs[i - 1][1]);
    });
    const table = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0));
    for (let i = a.length - 1; i >= 0; i--)
      for (let j = b.length - 1; j >= 0; j--)
        table[i][j] = a[i] === b[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
    assert.equal(pairs.length, table[0][0], `${a.join('')} / ${b.join('')}`);
  }
});

test('separate edits of a long text never lose a line', () => {
  let seed = 11;
  const random = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
  for (let round = 0; round < 200; round++) {
    const base = Array.from({ length: 30 }, (_, i) => `satır ${i}`);
    const [mine, theirs] = [[...base], [...base]];
    const [x, y] = [random(31), random(31)];
    mine.splice(x, 0, 'BENİM');
    theirs.splice(y, 0, 'ONUN');
    const out = mergeText(base.join('\n'), mine.join('\n'), theirs.join('\n')).split('\n');
    assert.deepEqual(out.filter((l) => !/^[BO]/.test(l)), base);
    assert.equal(out.length, 32);
  }
});

test('two people adding words and paragraphs all over a note lose none of them', () => {
  let seed = 5;
  const random = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
  for (let round = 0; round < 400; round++) {
    let count = 0;
    const type = (text: string, who: string) => {
      const paragraphs = text.split('\n\n');
      for (let i = 0; i < 1 + random(12); i++) {
        const word = `${who}${count++}`;
        if (random(4)) paragraphs[random(paragraphs.length)] += ` ${word}`;
        else paragraphs.splice(random(paragraphs.length + 1), 0, word);
      }
      return paragraphs.join('\n\n');
    };
    let base = 'Birinci satır\n\nSon satır\n\nBir şey daha';
    // One after another, as conflicts come in while both go on.
    for (let step = 0; step < 4; step++) base = mergeText(base, type(base, `a${step}x`), type(base, `b${step}x`));
    const found = base.match(/[ab]\dx\d+/g) ?? [];
    assert.equal(found.length, count, base);
    assert.equal(new Set(found).size, count);
  }
});

test('a rewritten huge text is merged in reasonable time', () => {
  const lines = (tag: string) => Array.from({ length: 6000 }, (_, i) => `${tag} ${i}`).join('\n');
  const from = Date.now();
  assert.equal(mergeText(lines('a'), `${lines('a')}\nson`, lines('a').replace('a 5', 'z 5')), `${lines('a').replace('a 5', 'z 5')}\nson`);
  mergeText(lines('a'), lines('b'), lines('c'));
  assert.ok(Date.now() - from < 5000, `${Date.now() - from} ms`);
});

test('settings merge one by one', () => {
  const base = { id: 'n', updated_at: '1', title: 'A', content: 'x', is_pinned: false, color: null, tags: ['ev', 'iş'] };
  const mine = { ...base, updated_at: '2', title: 'B', tags: ['ev', 'yeni'] };
  const theirs = { ...base, updated_at: '3', title: 'C', is_pinned: true, tags: ['ev', 'iş', 'acil'], content: 'x ![a](att:0123456789abcdef01234567)' };
  assert.deepEqual(mergeNote(base, mine, theirs), {
    ...mine, title: 'B', is_pinned: true, tags: ['ev', 'yeni', 'acil'], content: theirs.content, attachments: ['0123456789abcdef01234567'],
  });
  assert.ok(sameNote(base, { ...base, updated_at: '9', _space: 's', folder: undefined }));
  assert.ok(!sameNote(base, theirs));
});
