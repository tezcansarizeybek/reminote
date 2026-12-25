import assert from 'node:assert/strict';
import test from 'node:test';
import { byMask, items, kindOf, sector, type Dropped } from './island-catalog.ts';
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
test('two keys choose an item that exists', () => {
  for (const mask of [3, 5, 6]) {
    const { wheel, item } = byMask(mask)!;
    assert.ok(items(wheel, f('a.png')).includes(item!));
  }
  assert.equal(byMask(7), null);
});
test('every petal answers to its own middle', () => {
  for (let count = 1; count <= 10; count++)
    for (let i = 0; i < count; i++) {
      const { x, y } = point(105, angle(count, i));
      assert.equal(sector(count, x, y, 57, 141), i, `${count}/${i}`);
    }
  assert.equal(sector(6, 160, 160, 57, 141), -1);
});
