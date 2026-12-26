import assert from 'node:assert/strict';
import test from 'node:test';
import { strFromU8, strToU8, unzipSync, zipSync } from 'fflate';
import { DocumentError, convertText, decode, printableHtml, sheetFiles } from './island-text.ts';

const go = (text: string | Uint8Array, from: string, to: string, locale = 'en') => convertText('dosya.' + from, typeof text === 'string' ? strToU8(text) : text, from, to, locale);
const text = (...a: Parameters<typeof go>) => strFromU8(go(...a)).replace(/^\ufeff/, '');
const print = (s: string | Uint8Array, ext: string, locale = 'tr') => printableHtml('dosya.' + ext, typeof s === 'string' ? strToU8(s) : s, ext, locale);
const zip = (files: Record<string, string>) => zipSync(Object.fromEntries(Object.entries(files).map(([k, v]) => [k, strToU8(v)])));
const unreadable = (f: () => unknown) => assert.throws(f, (e) => e instanceof DocumentError && !!e.tr && !!e.message);

test('tables keep every cell on the way through Excel', () => {
  const csv = 'Ad;Kod;Fiyat;Not\r\nŞule;007;12,50;"a ""b""; c"\r\nAli;100;1.234,75;"iki\r\nsatır"\r\n', xlsx = go(csv, 'csv', 'xlsx');
  assert.equal(text(xlsx, 'xlsx', 'csv'), 'Ad,Kod,Fiyat,Not\r\nŞule,007,12.5,"a ""b""; c"\r\nAli,100,1234.75,"iki\nsatır"\r\n');
  assert.equal(text(xlsx, 'xlsx', 'csv', 'tr'), 'Ad;Kod;Fiyat;Not\r\nŞule;007;12,5;"a ""b""; c"\r\nAli;100;1234,75;"iki\nsatır"\r\n');
  assert.deepEqual(JSON.parse(text(csv, 'csv', 'json')), [{ Ad: 'Şule', Kod: '007', Fiyat: 12.5, Not: 'a "b"; c' }, { Ad: 'Ali', Kod: '100', Fiyat: 1234.75, Not: 'iki\nsatır' }]);
  assert.match(text('[{"a":1,"b":{"c":2}},{"d":null}]', 'json', 'md'), /^\| a \| b \| d \|\n\| ---: \| --- \| --- \|\n\| 1 \| \{"c":2\} \|  \|/);
});
test('the separator is found and stray quotes do no harm', () => {
  assert.equal(text('Şehir;Not\nAnkara;a, b, c\nİzmir;x\n', 'csv', 'tsv'), 'Şehir\tNot\r\nAnkara\ta, b, c\r\nİzmir\tx\r\n');
  assert.equal(text('a,b\n"1,5","2;3"\n', 'csv', 'tsv'), 'a\tb\r\n1,5\t2;3\r\n');
  assert.equal(text('sep=|\na|b\n1|2', 'csv', 'tsv'), 'a\tb\r\n1\t2\r\n');
  assert.equal(text('a,b\n"bir,2\n3,4', 'csv', 'tsv'), 'a\tb\r\n"""bir"\t2\r\n3\t4\r\n');
  // 1.234 may be a thousand here, so it stays as it was written.
  assert.deepEqual(JSON.parse(text('a;b\n1.234;x', 'csv', 'json')), [{ a: '1.234', b: 'x' }]);
  unreadable(() => go('', 'csv', 'xlsx'));
});
test('JSON keeps the order of its columns, long numbers and several tables', () => {
  assert.equal(text('Ad,2026,2025,Ad\nx,1,2,y', 'csv', 'json'), '[\n  {\n    "Ad": "x",\n    "2026": 1,\n    "2025": 2,\n    "Ad_2": "y"\n  }\n]\n');
  assert.equal(text('{"id":12345678901234567890}\n{"id":2}', 'json', 'csv'), 'id\r\n12345678901234567890\r\n2\r\n');
  const both = '{"Bir":[{"a":"5"}],"İki":[{"b":true}]}', xlsx = go(both, 'json', 'xlsx');
  assert.deepEqual(JSON.parse(text(xlsx, 'xlsx', 'json')), JSON.parse(both));
  assert.deepEqual(sheetFiles('k.xlsx', xlsx, 'csv', 'en').map((f) => [f.name, strFromU8(f.data)]), [['k-Bir.csv', 'a\r\n5\r\n'], ['k-İki.csv', 'b\r\nTRUE\r\n']]);
  unreadable(() => go('{"a":', 'json', 'csv'));
});
test('workbooks of other programs are read', () => {
  const rel = (list: string) => `<Relationships>${list}</Relationships>`, type = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships/';
  const book = zip({
    '_rels/.rels': rel(`<Relationship Id="a" Type="${type}officeDocument" Target="/xl/workbook.xml"/>`),
    'xl/_rels/workbook.xml.rels': rel(`<Relationship Id="r1" Type="${type}worksheet" Target="worksheets/z.xml"/><Relationship Id="r2" Type="${type}worksheet" Target="/xl/worksheets/a.xml"/><Relationship Id="r3" Type="${type}styles" Target="styles.xml"/><Relationship Id="r4" Type="${type}sharedStrings" Target="sharedStrings.xml"/>`),
    'xl/workbook.xml': '<x:workbook xmlns:x="m" xmlns:r="r"><x:sheets><x:sheet name="Gizli" state="hidden" sheetId="2" r:id="r2"/><x:sheet name="Ana" sheetId="1" r:id="r1"/></x:sheets></x:workbook>',
    'xl/styles.xml': '<styleSheet><numFmts><numFmt numFmtId="170" formatCode="[$-41F]d\\ mmmm\\ yyyy;@"/><numFmt numFmtId="171" formatCode="#,##0.00\\ [$₺-41F]"/><numFmt numFmtId="172" formatCode="[h]:mm"/></numFmts><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="170"/><xf numFmtId="171"/><xf numFmtId="10"/><xf numFmtId="172"/><xf numFmtId="22"/></cellXfs></styleSheet>',
    'xl/sharedStrings.xml': '<sst><si><t>Ad</t></si><si><r><t>zen</t></r><r><t xml:space="preserve">gin </t></r><rPh><t>no</t></rPh></si><si/></sst>',
    'xl/worksheets/a.xml': '<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>',
    'xl/worksheets/z.xml': '<x:worksheet xmlns:x="m"><x:sheetData><x:row r="1"><x:c r="A1" t="s"><x:v>0</x:v></x:c><x:c r="C1" t="inlineStr"><x:is><x:t>a &amp; b_x000D_\n</x:t></x:is></x:c></x:row>'
      + '<x:row r="3"><x:c r="A3" t="s"><x:v>1</x:v></x:c><x:c r="B3" s="1"><x:v>46381</x:v></x:c><x:c r="C3" s="2"><x:v>46381</x:v></x:c><x:c r="D3" s="3"><x:v>1234.5</x:v></x:c><x:c r="E3" s="4"><x:v>0.125</x:v></x:c><x:c r="F3" s="5"><x:v>1.5</x:v></x:c><x:c r="G3" s="6"><x:v>46381.5</x:v></x:c><x:c r="H3" t="b"><x:v>1</x:v></x:c><x:c r="I3"><x:f>0.1+0.2</x:f><x:v>0.30000000000000004</x:v></x:c><x:c r="J3" t="e"><x:v>#N/A</x:v></x:c></x:row></x:sheetData></x:worksheet>',
  });
  assert.equal(text(book, 'xlsx', 'tsv'), 'Ad\t\t"a & b\n"' + '\t'.repeat(7) + '\r\n' + '\t'.repeat(9) + '\r\n"zengin "\t2026-12-25\t2026-12-25\t1234.5\t0.125\t36:00\t2026-12-25 12:00\tTRUE\t0.3\t#N/A\r\n');
  assert.match(text(book, 'xlsx', 'html', 'tr'), /<td>25\.12\.2026<\/td><td[^>]*>1\.234,50 ₺<\/td><td[^>]*>12,50%<\/td>/);
});
test('dates become dates in Excel and what only looks like one does not', () => {
  const sheet = strFromU8(unzipSync(go('a;b;c\n25.12.2026;2026-12-25;31.02.2026', 'csv', 'xlsx'))['xl/worksheets/sheet1.xml']);
  assert.match(sheet, /<c r="A2" s="4"><v>46381<\/v><\/c><c r="B2" s="2"><v>46381<\/v><\/c><c r="C2" t="inlineStr">/);
});

const RICH = `# Başlık & \\<ek>

Bir **kalın** söz, *eğik* ve ***ikisi***, ~~çizili~~, \`kod\`, [bağlantı](https://x.y/a_b?c=1&d=2).

- bir
- iki
  1. alt bir
  2. alt iki
- [x] bitti

3. üç
4. dört

> Alıntı

\`\`\`
if (a < b) {
  x();
}
\`\`\`

| Ad | Sayı |
| --- | ---: |
| Şule \\| A | 12<br>13 |

---

Son 😀 \\*yıldız\\* snake_case
`;
test('documents survive the way through Word and HTML', () => {
  assert.equal(text(RICH, 'md', 'md'), RICH);
  assert.equal(text(go(RICH, 'md', 'docx'), 'docx', 'md'), RICH);
  assert.equal(text(go(RICH, 'md', 'html'), 'html', 'md'), RICH);
  assert.match(text(RICH, 'md', 'txt'), /^Başlık & <ek>\n\nBir kalın söz, eğik ve ikisi, çizili, kod, bağlantı \(https:\/\/x\.y\/a_b\?c=1&d=2\)\.\n\n• bir\n• iki\n {2}1\. alt bir\n {2}2\. alt iki\n☑ bitti\n\n3\. üç\n4\. dört\n/);
  assert.equal(text(go(RICH, 'md', 'html'), 'html', 'csv'), 'Ad,Sayı\r\nŞule | A,"12\n13"\r\n');
});
test('a Word file has every part it names, and pictures', () => {
  const png = 'iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAYAAACNMs+9AAAAFUlEQVR42mNk+M9Qz0AEYBxVSF+FABJADveWkH6oAAAAAElFTkSuQmCC';
  const docx = go(`![nokta](data:image/png;base64,${png}) ve [a](http://bo zuk) [b](<https://x.y/a b>)\n\n1. a\n\ny\n\n1. b`, 'md', 'docx'), files = unzipSync(docx);
  const rels = strFromU8(files['word/_rels/document.xml.rels']), body = strFromU8(files['word/document.xml']);
  for (const [, id] of body.matchAll(/r:(?:id|embed)="(\w+)"/g)) assert.ok(rels.includes(`Id="${id}"`));
  for (const [, target] of rels.matchAll(/Target="([^":]+)"/g)) assert.ok(files['word/' + target], target);
  for (const [, id] of body.matchAll(/numId w:val="(\d+)"/g)) assert.ok(strFromU8(files['word/numbering.xml']).includes(`w:numId="${id}"`));
  assert.ok(rels.includes('https://x.y/a%20b'));
  assert.ok(text(docx, 'docx', 'md').startsWith(`![nokta][image1] ve`) && text(docx, 'docx', 'md').endsWith(`[image1]: <data:image/png;base64,${png}>\n`));
  assert.ok(print(docx, 'docx').includes(`<img src="data:image/png;base64,${png}" alt="nokta" width="10" height="10">`));
});
test('Word files of others: styles by name, numbering, joined cells, notes, fields and changes', () => {
  const p = (inside: string, props = '') => `<w:p><w:pPr>${props}</w:pPr>${inside}</w:p>`, r = (t: string, props = '') => `<w:r><w:rPr>${props}</w:rPr><w:t>${t}</w:t></w:r>`;
  const item = (t: string, level = 0) => p(r(t), `<w:numPr><w:ilvl w:val="${level}"/><w:numId w:val="7"/></w:numPr>`), cell = (t: string, props = '') => `<w:tc><w:tcPr>${props}</w:tcPr>${p(r(t))}</w:tc>`;
  const type = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships/';
  const docx = zip({
    '_rels/.rels': `<Relationships><Relationship Id="1" Type="${type}officeDocument" Target="word/document2.xml"/></Relationships>`,
    'word/_rels/document2.xml.rels': `<Relationships><Relationship Id="s" Type="${type}styles" Target="styles.xml"/><Relationship Id="n" Type="${type}numbering" Target="numbering.xml"/><Relationship Id="f" Type="${type}footnotes" Target="footnotes.xml"/></Relationships>`,
    'word/styles.xml': '<w:styles xmlns:w="w"><w:style w:type="paragraph" w:styleId="Balk2"><w:name w:val="heading 2"/></w:style><w:style w:type="paragraph" w:styleId="Benim"><w:name w:val="Benim"/><w:basedOn w:val="Balk2"/></w:style></w:styles>',
    'word/numbering.xml': '<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="3"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:num w:numId="7"><w:abstractNumId w:val="3"/></w:num></w:numbering>',
    'word/footnotes.xml': `<w:footnotes xmlns:w="w"><w:footnote w:id="2">${p(r('Not'))}</w:footnote></w:footnotes>`,
    'word/document2.xml': `<?xml version="1.0"?><w:document xmlns:w="w"><w:body>${p(r('Bölüm'), '<w:pStyle w:val="Benim"/>')}${item('bir')}${item('iç', 1)}${p(r('ara'))}${item('iki')}`
      + p(`${r('bold', '<w:b/>')}${r(' off', '<w:b w:val="0"/>')}<w:del><w:r><w:delText>silinen</w:delText></w:r></w:del><w:ins>${r(' yeni')}</w:ins><w:r><w:footnoteReference w:id="2"/></w:r>`)
      + p('<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> HYPERLINK "https://a.b/c" \\o "ipucu" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>' + r('alan') + '<w:r><w:fldChar w:fldCharType="end"/></w:r>' + r(' sonra'))
      + `<w:tbl><w:tblPr/><w:tr>${cell('a', '<w:gridSpan w:val="2"/>')}${cell('b')}</w:tr><w:tr>${cell('c', '<w:vMerge w:val="restart"/>')}${cell('d')}${cell('e')}</w:tr><w:tr>${cell('', '<w:vMerge/>')}${cell('f')}${cell('g')}</w:tr></w:tbl><w:sectPr/></w:body></w:document>`,
  });
  assert.equal(text(docx, 'docx', 'md'), '## Bölüm\n\n1. bir\n   - iç\n\nara\n\n2. iki\n\n**bold** off yeni<sup>[1]</sup>\n\n[alan](https://a.b/c) sonra\n\n| a |  | b |\n| --- | --- | --- |\n| c | d | e |\n|  | f | g |\n\n---\n\n[1] Not\n');
  const html = text(docx, 'docx', 'html');
  assert.match(html, /<td colspan="2">a<\/td><td>b<\/td>/);
  assert.match(html, /<td rowspan="2">c<\/td>/);
  assert.equal(text(go(html, 'html', 'docx'), 'docx', 'html').match(/<table>[\s\S]*<\/table>/)?.[0], html.match(/<table>[\s\S]*<\/table>/)?.[0]);
});
test('HTML as it is found in the wild', () => {
  assert.equal(text('<script>x()</script><p>a&amp;b &Ccedil;a&gbreve; &#350; &#99999999;', 'html', 'txt'), 'a&b Çağ Ş \ufffd\n');
  assert.equal(text('<b style="font-weight:normal"><p>düz <span style="font-weight:700">kalın </span>son</p><ul><li>bir<li>iki<ul><li>iç</ul></ul></b><table><tr><td>a<td>b<tr><td>c</table>', 'html', 'md'), 'düz **kalın** son\n\n- bir\n- iki\n  - iç\n\n| a | b |\n| --- | --- |\n| c |  |\n');
  assert.equal(text('<table><tr><td><h1>Bülten</h1><table><tr><td>iç</td></tr></table></td></tr></table>', 'html', 'md'), '# Bülten\n\niç\n');
  assert.equal(text(Uint8Array.from([...strToU8('<meta charset="windows-1251"><p>'), 0xcf, 0xf0, 0xe8]), 'html', 'txt'), 'При\n');
  assert.equal(text('<p>5 < 6 <a href="javascript:x()">tık</a>', 'html', 'md'), '5 < 6 tık\n');
});
test('Markdown is only marked where it has to be', () => {
  assert.equal(text('# x\n1. y\n- z\na * b', 'txt', 'md'), '\\# x  \n1\\. y  \n\\- z  \na \\* b\n');
  assert.equal(text('<p>a<b>"b"</b>c</p>', 'html', 'md'), 'a<strong>"b"</strong>c\n');
  assert.equal(text(text('<p>a<b>"b"</b>c</p>', 'html', 'md'), 'md', 'html').match(/<p>.*<\/p>/)?.[0], '<p>a<strong>&quot;b&quot;</strong>c</p>');
});
test('RTF with code pages, lists, links and tables', () => {
  const rtf = String.raw`{\rtf1\ansi\ansicpg1254\deff0{\fonttbl{\f0\fnil\fcharset162 Arial;}{\f1\fnil Consolas;}}{\stylesheet{\s0 Normal;}{\s1\b heading 1;}}{\*\generator x;}
\pard\s1\b Ba\'fel\'fdk\par
\pard\plain\f0 T\'fcrk\'e7e \u351?\u305? \b kal\'fdn\b0  {\field{\*\fldinst{HYPERLINK "https://a.b"}}{\fldrslt{\ul ba\'f0}}}\line {\f1 kod}\par
\pard{\pntext\f0 1.\tab}{\*\pn\pnlvlbody}\fi-360\li720 bir\par{\pntext\f0 2.\tab}iki\par
\trowd\cellx1000\cellx2000\pard\intbl a\cell b\cell\row\trowd\cellx2000\pard\intbl c\cell\row\pard son\{\}\par}`;
  assert.equal(text(rtf, 'rtf', 'md'), '# Başlık\n\nTürkçe şı **kalın** [bağ](https://a.b)  \n`kod`\n\n1. bir\n2. iki\n\n| a | b |\n| --- | --- |\n| c |  |\n\nson{}\n');
  unreadable(() => go('düz metin', 'rtf', 'md'));
});
test('an e-book gives its chapters in order', () => {
  const book = zip({
    'META-INF/container.xml': '<container><rootfiles><rootfile full-path="OPS/a.opf"/></rootfiles></container>',
    'OPS/a.opf': '<package><manifest><item id="b" href="2.xhtml"/><item id="a" href="b%C3%B6l%C3%BCm.xhtml"/></manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>',
    'OPS/bölüm.xhtml': '<?xml version="1.0"?><html><head><title/></head><body><h1><a id="x"/>Bir</h1></body></html>', 'OPS/2.xhtml': '<html><body><p>İki</p></body></html>',
  });
  assert.equal(text(book, 'epub', 'md'), '# Bir\n\nİki\n');
});
test('subtitles go both ways', () => {
  const srt = '1\n00:00:01,500 --> 00:00:02,000\nMerhaba, 1,5\n\n2\n00:00:03,000 --> 00:00:04,000\n<i>İki</i> & 5 < 6\n', vtt = text(srt, 'srt', 'vtt');
  assert.equal(vtt, 'WEBVTT\n\n1\n00:00:01.500 --> 00:00:02.000\nMerhaba, 1,5\n\n2\n00:00:03.000 --> 00:00:04.000\n<i>İki</i> &amp; 5 &lt; 6\n');
  assert.equal(text(vtt, 'vtt', 'srt'), srt);
  assert.equal(text(srt, 'srt', 'txt'), 'Merhaba, 1,5\nİki & 5 < 6\n');
  // Out of order, short times, no empty line between, notes, settings and voices.
  assert.equal(text('WEBVTT x\n\nNOTE\n00:09.000 --> 00:10.000\n\n00:05.000 --> 00:06.000 line:0\n<v Ali>b</v>\n00:01.000 --> 00:02.000\na', 'vtt', 'srt'), '1\n00:00:01,000 --> 00:00:02,000\na\n\n2\n00:00:05,000 --> 00:00:06,000\nb\n');
  assert.equal(text('1\r\n0:00:01,5 --> 0:00:02,5\r\n{\\an8}a\r\n2\r\n0:00:03,0 --> 0:00:04,0\r\nb', 'srt', 'srt'), '1\n00:00:01,500 --> 00:00:02,500\na\n\n2\n00:00:03,000 --> 00:00:04,000\nb\n');
  unreadable(() => go('düz metin', 'srt', 'vtt'));
});
test('text is read whatever wrote it', () => {
  const wide = (s: string, bom: boolean, big: boolean) => Uint8Array.from([...(bom ? [0xfeff] : []), ...[...s].map((c) => c.charCodeAt(0))].flatMap((c) => (big ? [c >> 8, c & 255] : [c & 255, c >> 8])));
  assert.equal(decode(new Uint8Array([0xfe, 0xf0, 0xdd]), 'windows-1254'), 'şğİ');
  for (const bom of [true, false]) for (const big of [true, false]) assert.equal(decode(wide('Merhaba şğ', bom, big)), 'Merhaba şğ');
  assert.equal(decode(strToU8('\ufeffşğ')), 'şğ');
  unreadable(() => go(new Uint8Array([1, 0, 0, 0, 200, 3, 0, 0, 0, 9, 9]), 'txt', 'md'));
});
test('damaged files say so', () => {
  const docx = go(RICH, 'md', 'docx'), xlsx = go('a,b\n1,2', 'csv', 'xlsx');
  for (const [bytes, ext] of [[docx, 'docx'], [xlsx, 'xlsx']] as const) {
    unreadable(() => go(bytes.slice(0, bytes.length / 2), ext, 'html'));
    unreadable(() => go('hiç', ext, 'html'));
    unreadable(() => go(Uint8Array.from([0xd0, 0xcf, 0x11, 0xe0]), ext, 'html'));
  }
  unreadable(() => go(xlsx, 'docx', 'md'));
  unreadable(() => go(docx, 'xlsx', 'csv'));
  unreadable(() => go(zip({ 'word/document.xml': '<w:document xmlns:w="w"><w:body><w:p>' }), 'docx', 'md'));
  unreadable(() => go('# metin', 'md', 'csv'));
});
test('a page for print needs nothing else and runs nothing', () => {
  const page = print('<title>Sayfa</title><style>@import "http://x/a.css";.k{background:url(http://x/a.png);color:red}</style><body onload="x()"><p class=k onclick="x()">a <a href="javascript:x()">b</a><a href="https://iyi.y">c</a><img src="http://x/b.png" onerror=x()><img src="data:image/png;base64,AA"><iframe src="file:///C:/"></iframe><script>kötü()</script>', 'html');
  assert.match(page, /<title>Sayfa<\/title>/);
  assert.match(page, /<p class="k">a <a>b<\/a><a href="https:\/\/iyi\.y">c<\/a><img><img src="data:image\/png;base64,AA"><\/p>/);
  assert.doesNotMatch(page, /http:\/\/x|onclick|onload|onerror|iframe|<script|javascript:|file:/);
  assert.match(page, /default-src 'none'/);
  assert.doesNotMatch(print('![a](http://x/b.png) [y](../z.html) <script>x()</script>', 'md'), /http:\/\/x|\.\.\/z|<script/);
  assert.match(print('Ad;Tutar\n<b>;12,50', 'csv'), /<thead>\n<tr><th>Ad<\/th><th style="text-align:right">Tutar<\/th><\/tr>\n<\/thead>[\s\S]*<td>&lt;b&gt;<\/td><td style="text-align:right">12,50<\/td>/);
  assert.match(print(Array.from({ length: 14 }, (_, i) => 'k' + i).join(';') + '\n', 'csv'), /A4 landscape/);
  assert.equal(print('a,b\n' + '1,2\n'.repeat(1000), 'csv').match(/<thead>/g)?.length, 3);
  assert.match(print('a\n  b', 'txt'), /<p>a<br> {2}b<\/p>/);
});
