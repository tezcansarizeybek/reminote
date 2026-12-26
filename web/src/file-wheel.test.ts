import assert from 'node:assert/strict';
import test from 'node:test';
import { shortcut, suggestions, modes, petal, hit, point, angle } from './file-wheel.ts';

test('all six desktop combinations work with Command, or Ctrl on Windows', () => {
  for (const mac of [true, false]) {
    const results = Array.from({ length: 8 }, (_, i) =>
      shortcut(
        {
          shiftKey: !!(i & 1),
          altKey: !!(i & 2),
          ctrlKey: !mac && !!(i & 4),
          metaKey: mac && !!(i & 4),
        },
        mac,
      ),
    );
    assert.deepEqual(results, [undefined, 'convert', 'resize', 'compress', 'pdf', 'ocr', 'note', undefined]);
  }
  assert.equal(shortcut({ shiftKey: false, altKey: false, ctrlKey: true, metaKey: false }, true), undefined);
});
test('file suggestions only offer compatible actions', () => {
  const image = new File([], 'a.png');
  const pdf = new File([], 'b.pdf');
  assert.deepEqual(suggestions([image]), modes);
  assert.deepEqual(suggestions([image, pdf]), ['pdf', 'ocr', 'note']);
  assert.deepEqual(suggestions([new File([], 'a.txt')]), ['note', 'ocr']);
  assert.deepEqual(suggestions([new File([], 'a.exe')]), ['note']);
  assert.equal(new Set(modes.map((_, i) => petal(modes.length, i))).size, 6);
});

test('hovering a sector overrides the shortcut only on the ring', () => {
  for (const [i, mode] of modes.entries()) {
    const { x, y } = point(100, angle(modes.length, i));
    assert.equal(hit(x, y, 'note'), mode);
  }
  assert.equal(hit(160, 160, 'resize'), 'resize');
  assert.equal(hit(0, 0, 'ocr'), 'ocr');
});
