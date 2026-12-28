import { test } from 'node:test';
import assert from 'node:assert/strict';
import { strFromU8, strToU8, unzipSync, zipSync } from 'fflate';
import { shareInlineStrings } from './file-sheet-strings.ts';

const zip = (files: Record<string, string>) => zipSync(Object.fromEntries(Object.entries(files).map(([k, v]) => [k, strToU8(v)])));
const read = (bytes: Uint8Array) => Object.fromEntries(Object.entries(unzipSync(bytes)).map(([k, v]) => [k, strFromU8(v)]));
const base = {
  '[Content_Types].xml': '<Types xmlns="c"></Types>',
  'xl/_rels/workbook.xml.rels': '<Relationships xmlns="r"></Relationships>',
};

test('texts in cells move to a new shared list', () => {
  const files = read(shareInlineStrings(zip({
    ...base,
    'xl/worksheets/sheet1.xml': '<sheetData><row r="1"><c r="A1" s="2" t="inlineStr"><is><t>Ay $&amp;</t></is></c><c r="B1" t="inlineStr"/><c r="C1" t="inlineStr"><is><r><t>Ge</t></r><r><t>lir</t></r></is></c><c r="D1"><v>5</v></c></row></sheetData>',
  })));
  assert.equal(files['xl/worksheets/sheet1.xml'], '<sheetData><row r="1"><c r="A1" s="2" t="s"><v>0</v></c><c r="B1"/><c r="C1" t="s"><v>1</v></c><c r="D1"><v>5</v></c></row></sheetData>');
  assert.match(files['xl/sharedStrings.xml'], /<si><t>Ay \$&amp;<\/t><\/si><si><r><t>Ge<\/t><\/r><r><t>lir<\/t><\/r><\/si><\/sst>$/);
  assert.match(files['[Content_Types].xml'], /PartName="\/xl\/sharedStrings\.xml"/);
  assert.match(files['xl/_rels/workbook.xml.rels'], /Target="sharedStrings\.xml"/);
});

test('they follow the ones already shared, under the names each file uses', () => {
  const files = read(shareInlineStrings(zip({
    ...base,
    'xl/sharedStrings.xml': '<x:sst xmlns:x="m" count="2" uniqueCount="2"><x:si><x:t>a</x:t></x:si><x:si><x:t>b</x:t></x:si></x:sst>',
    'xl/worksheets/sheet1.xml': '<row><c r="A1" t="s"><v>1</v></c><c r="B1" t="inlineStr"><is><t>c</t></is></c></row>',
    'xl/worksheets/sheet2.xml': '<x:row><x:c r="A1" t="inlineStr"><x:is><x:t>d</x:t></x:is></x:c></x:row>',
  })));
  assert.equal(files['xl/sharedStrings.xml'], '<x:sst xmlns:x="m"><x:si><x:t>a</x:t></x:si><x:si><x:t>b</x:t></x:si><x:si><x:t>c</x:t></x:si><x:si><x:t>d</x:t></x:si></x:sst>');
  assert.equal(files['xl/worksheets/sheet1.xml'], '<row><c r="A1" t="s"><v>1</v></c><c r="B1" t="s"><v>2</v></c></row>');
  assert.equal(files['xl/worksheets/sheet2.xml'], '<x:row><x:c r="A1" t="s"><x:v>3</x:v></x:c></x:row>');
});

test('a workbook without them stays as it is', () => {
  const bytes = zip({ ...base, 'xl/worksheets/sheet1.xml': '<row><c r="A1"><v>1</v></c></row>' });
  assert.equal(shareInlineStrings(bytes), bytes);
});
