// Opens the desktop app three times against the emulators (see src/smoke.js). From the repository root:
//   (cd web && REMINOTE_NO_GZIP=1 npx vite build --mode emulator)
//   cargo build -p reminote-api
//   TAURI_CONFIG='{"identifier":"dev.reminote.smoke"}' REMINOTE_SITE=http://127.0.0.1:8787 \
//     cargo build -p reminote-desktop --features smoke-test
//   npx firebase-tools emulators:exec --project demo-reminote "node rust/desktop/smoke.mjs"
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, readFileSync, utimesSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { crc32, deflateSync } from 'node:zlib';

const exe = process.platform === 'win32' ? '.exe' : '';
const built = (name) => fileURLToPath(new URL(`../../target/debug/${name}${exe}`, import.meta.url));
const dir = mkdtempSync(join(tmpdir(), 'reminote-smoke-'));
writeFileSync(join(dir, 'deneme.txt'), 'Merhaba İzmir');
const { strFromU8, strToU8, unzipSync, zipSync } = createRequire(new URL('../../web/package.json', import.meta.url))('fflate');
const letter = join(dir, 'mektup.docx');
writeFileSync(letter, zipSync({
  '[Content_Types].xml': strToU8('<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>'),
  '_rels/.rels': strToU8('<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>'),
  'word/document.xml': strToU8('<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Sayın Ayşe</w:t></w:r></w:p></w:body></w:document>'),
}));
const table = join(dir, 'tablo.xlsx');
writeFileSync(table, zipSync({
  '[Content_Types].xml': strToU8('<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>'),
  '_rels/.rels': strToU8('<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>'),
  'xl/workbook.xml': strToU8('<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sayfa1" sheetId="1" r:id="rId1"/></sheets></workbook>'),
  'xl/_rels/workbook.xml.rels': strToU8('<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>'),
  'xl/worksheets/sheet1.xml': strToU8('<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><v>41</v></c></row></sheetData></worksheet>'),
}));
const paper = join(dir, 'belge.pdf');
{
  let pdf = '%PDF-1.4\n';
  const at = ['<</Type/Catalog/Pages 2 0 R>>', '<</Type/Pages/Kids[3 0 R]/Count 1>>', '<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>'].map((o, i) => {
    const start = pdf.length;
    pdf += `${i + 1} 0 obj${o}endobj\n`;
    return start;
  });
  const start = pdf.length;
  writeFileSync(paper, `${pdf}xref\n0 4\n0000000000 65535 f \n${at.map((n) => `${String(n).padStart(10, '0')} 00000 n \n`).join('')}trailer<</Size 4/Root 1 0 R>>\nstartxref\n${start}\n%%EOF`);
}
const emptyPaper = readFileSync(paper);
{
  // A small picture for the File Island.
  const row = Buffer.alloc(1 + 64 * 3), part = (name, data) => {
    const out = Buffer.alloc(12 + data.length);
    out.writeUInt32BE(data.length);
    out.write(name, 4, 'latin1');
    data.copy(out, 8);
    out.writeUInt32BE(crc32(out.subarray(4, 8 + data.length)), 8 + data.length);
    return out;
  };
  const head = Buffer.from([0, 0, 0, 64, 0, 0, 0, 64, 8, 2, 0, 0, 0]);
  const rows = Buffer.concat(Array.from({ length: 64 }, (_, y) => row.map((_, i) => (i ? (i * 3 + y * 2) % 256 : 0))));
  writeFileSync(join(dir, 'resim.png'), Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), part('IHDR', head), part('IDAT', deflateSync(rows)), part('IEND', Buffer.alloc(0))]));
}

async function api() {
  const child = spawn(built('reminote-api'), { stdio: 'ignore', env: { ...process.env, AUTH_EMULATOR: '1', FIREBASE_PROJECT: 'demo-reminote', FIRESTORE_URL: 'http://127.0.0.1:8080', REMINOTE_DATA: join(dir, 'data') } });
  for (let i = 0; i < 100; i++) {
    if (await fetch('http://127.0.0.1:8787/api/health').then((r) => r.ok, () => false)) return child;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error('the API did not start');
}
async function stop(child) {
  child.kill();
  await once(child, 'exit');
}

/** Stands in for the system browser: hands a Google account of the emulator over. */
async function signIn(line) {
  const q = new URLSearchParams(line.split('#')[1]);
  const id_token = JSON.stringify({ sub: 'smoke-google', email: 'smoke-google@example.test', email_verified: true });
  const res = await fetch(`http://127.0.0.1:${q.get('port')}/`, { method: 'POST', body: new URLSearchParams({ state: q.get('state'), id_token }) });
  console.log('browser handed over', res.status);
}

async function app(run, ...args) {
  const child = spawn(built('reminote-desktop'), args, { cwd: dir, stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, REMINOTE_SMOKE: run } });
  const limit = setTimeout(() => child.kill(), 90_000);
  createInterface({ input: child.stderr }).on('line', (line) => {
    // Another program saves the table while it is open.
    if (line.includes('change the table')) utimesSync(table, new Date(), new Date(Date.now() + 5000));
    if (line.startsWith('signin ')) void signIn(line);
    else console.log(run, line.slice(0, 600));
  });
  const [code] = await once(child, 'exit');
  clearTimeout(limit);
  if (code !== 0) throw new Error(`${run} ended with ${code}`);
}

let server = await api();
try {
  await app('first', 'deneme.txt', 'mektup.docx', 'tablo.xlsx', 'belge.pdf');
  if (!strFromU8(unzipSync(readFileSync(letter))['word/document.xml']).includes('Sayın Çiğdem')) throw new Error('the document was not saved to the disk');
  if (!strFromU8(unzipSync(readFileSync(table))['xl/worksheets/sheet1.xml']).includes('<v>42</v>')) throw new Error('the table was not saved to the disk');
  const saved = readFileSync(paper);
  if (saved.equals(emptyPaper) || !saved.subarray(0, 5).equals(Buffer.from('%PDF-'))) throw new Error('the PDF was not saved to the disk');
  await stop(server);
  await app('offline');
  server = await api();
  await app('again');
  console.log('desktop smoke test passed');
} catch (e) {
  console.error(e);
  process.exitCode = 1;
} finally {
  if (server.exitCode === null) server.kill();
}
