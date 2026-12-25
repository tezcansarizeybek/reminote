import assert from 'node:assert/strict';
import test from 'node:test';
import { strFromU8, strToU8 } from 'fflate';
import { convertText, decode, fromCsv, fromDocx, fromXlsx } from './island-text.ts';

const go = (text: string | Uint8Array, from: string, to: string) => convertText('dosya.' + from, typeof text === 'string' ? strToU8(text) : text, from, to);
const text = (...a: Parameters<typeof go>) => strFromU8(go(...a));
test('tables keep every cell on the way through Excel', () => {
  const csv = 'Ad;Kod;Not\r\nŞule;007;"a ""b""; c"\r\nAli;12.5;"iki\nsatır"\r\n';
  const rows = [['Ad', 'Kod', 'Not'], ['Şule', '007', 'a "b"; c'], ['Ali', '12.5', 'iki\nsatır']];
  assert.deepEqual(fromCsv(csv), rows);
  assert.deepEqual(fromXlsx(go(csv, 'csv', 'xlsx')), rows);
  assert.deepEqual(fromCsv(text(go(csv, 'csv', 'xlsx'), 'xlsx', 'tsv'), '\t'), rows);
  assert.deepEqual(JSON.parse(text(csv, 'csv', 'json'))[0], { Ad: 'Şule', Kod: '007', Not: 'a "b"; c' });
  assert.match(text('[{"a":1,"b":{"c":2}},{"d":null}]', 'json', 'md'), /^\| a \| b \| d \|\n\| --- \| --- \| --- \|\n\| 1 \| \{"c":2\} \|  \|/);
});
test('documents keep headings, lists and special characters', () => {
  const md = '# Başlık & <ek>\n\nBir **kalın** söz, [bağlantı](https://x.y).\n\n- bir\n- iki\n';
  const docx = go(md, 'md', 'docx');
  assert.deepEqual(fromDocx(docx).map((b) => [b.text, b.level]), [['Başlık & <ek>', 1], ['Bir kalın söz, bağlantı.', undefined], ['• bir', undefined], ['• iki', undefined]]);
  assert.equal(text(text(md, 'md', 'html'), 'html', 'md'), '# Başlık & <ek>\n\nBir kalın söz, bağlantı.\n\n- bir\n- iki\n');
  assert.match(text('<script>x()</script><p>a&amp;b</p>', 'html', 'txt'), /^a&b\n$/);
});
test('subtitles go both ways and older Turkish files are read', () => {
  const srt = '1\n00:00:01,500 --> 00:00:02,000\nMerhaba, 1,5\n\n2\n00:00:03,000 --> 00:00:04,000\n<i>İki</i>\n';
  const vtt = text(srt, 'srt', 'vtt');
  assert.match(vtt, /^WEBVTT\n\n1\n00:00:01\.500 --> 00:00:02\.000\nMerhaba, 1,5\n/);
  assert.equal(text(vtt, 'vtt', 'srt'), srt);
  assert.equal(text(srt, 'srt', 'txt'), 'Merhaba, 1,5\nİki\n');
  assert.equal(decode(new Uint8Array([0xfe, 0xf0, 0xdd])), 'şğİ');
});
