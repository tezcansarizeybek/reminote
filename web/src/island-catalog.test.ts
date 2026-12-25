import assert from 'node:assert/strict';
import test from 'node:test';
import { byKey, items, kindOf, sector, setPrinters, type Dropped } from './island-catalog.ts';
import { angle, point } from './file-wheel.ts';

const f = (...names: string[]): Dropped[] => names.map((name) => ({ name, dir: false, size: 1 }));
test('the wheels follow the file type', () => {
  assert.equal(kindOf(f('A.JPEG')[0]), 'image');
  assert.deepEqual(items('convert', f('a.jpeg')), ['png', 'webp', 'bmp', 'tiff', 'ico', 'pdf']);
  assert.ok(items('convert', f('a.mp4')).includes('mp3'));
  assert.deepEqual(items('convert', f('a.srt')), ['vtt', 'txt']);
  assert.deepEqual(items('convert', f('a.jpg', 'b.pdf')), ['pdf']);
  assert.deepEqual(items('convert', f('a.jpg', 'b.mp3')), []);
  assert.deepEqual(items('convert', f('a.exe')), []);
  assert.ok(items('convert', f('a.gif')).includes('mp4') && !items('convert', f('a.png')).includes('mp4'));
  assert.deepEqual(['a.tar.gz', 'b.TGZ', 'c.7z', 'd.M2TS', 'e.opus'].map((n) => kindOf(f(n)[0])), ['archive', 'archive', 'archive', 'video', 'audio']);
  for (const n of ['a.mp4', 'a.mp3', 'a.png', 'a.pdf']) for (const w of ['convert', 'tools', 'actions'] as const) assert.ok(items(w, f(n)).length <= 13);
});
test('PDFs of documents need something that makes them', () => {
  assert.equal(items('convert', f('a.docx'))[0], 'pdf');
  assert.deepEqual(items('convert', f('a.pptx')), []);
  setPrinters({ page: false, office: true });
  assert.deepEqual(items('convert', f('a.pptx')), ['pdf']);
  assert.ok(items('convert', f('a.xlsx')).includes('pdf') && !items('convert', f('a.md')).includes('pdf'));
  setPrinters({ page: true, office: false });
});
test('some tools need one file, some several', () => {
  assert.ok(items('tools', f('a.png')).includes('crop'));
  assert.ok(!items('tools', f('a.png', 'b.png')).includes('crop'));
  assert.ok(items('tools', f('a.png', 'b.png')).includes('collage'));
  assert.ok(items('tools', f('a.pdf', 'b.pdf')).includes('merge'));
  assert.ok(!items('tools', f('a.pdf')).includes('merge'));
  assert.ok(items('actions', f('a.exe')).includes('hash'));
  assert.deepEqual(items('actions', [{ name: 'x', dir: true, size: 0 }]), ['path', 'open']);
});
test('each key has its own wheel', () => {
  assert.deepEqual([1, 4, 2].map(byKey), ['convert', 'tools', 'actions']);
  assert.equal(byKey(0), null);
});
test('every petal answers to its own middle', () => {
  for (let count = 1; count <= 13; count++)
    for (let i = 0; i < count; i++) {
      const { x, y } = point(105, angle(count, i));
      assert.equal(sector(count, x, y, 57, 141), i, `${count}/${i}`);
    }
  assert.equal(sector(6, 160, 160, 57, 141), -1);
});
