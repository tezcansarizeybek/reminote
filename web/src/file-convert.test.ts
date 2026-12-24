import assert from 'node:assert/strict';
import test from 'node:test';
import { PDFDocument } from 'pdf-lib';
import { convert, parsePages } from './file-convert.ts';

test('Converter extracts, reverses and merges actual PDF pages', async () => {
  assert.deepEqual(parsePages('3-1, 2', 3), [2, 1, 0, 1]);
  assert.throws(() => parsePages('0', 3));
  assert.throws(() => parsePages('3-5', 3));
  const source = await PDFDocument.create();
  source.addPage([200, 300]);
  source.addPage([400, 500]);
  const file = new File([new Uint8Array(await source.save())], 'test.pdf');
  const result = await convert([file, file], 'pdf', '2-1', 0, 1, 90);
  const pdf = await PDFDocument.load(await result.arrayBuffer());
  assert.ok(pdf.getPages().every((p) => p.getRotation().angle === 90));
  assert.deepEqual(
    pdf.getPages().map((p) => p.getWidth()),
    [400, 200, 400, 200],
  );
});
