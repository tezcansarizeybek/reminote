// SPDX-License-Identifier: AGPL-3.0-or-later
// Puts the full Office editor together: ONLYOFFICE as CryptPad builds it to run without a document server,
// its file converter (x2t) and the two files of this folder that join them. See README.md.
//   node office/pack.mjs            -> office/dist/<version>/
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const here = dirname(fileURLToPath(import.meta.url));
/** Part of the address, and files there are kept for good: every change of the pack needs a new one (web/src/office-frame.ts too). */
const VERSION = readFileSync(join(here, 'VERSION'), 'utf8').trim();
const SOURCES = [
  ['editor', 'https://github.com/cryptpad/onlyoffice-editor/releases/download/v9.3.2+3/onlyoffice-editor.zip',
    '686e6527b77250864117e7c2499112eef31958df5737c6e1b3f39bf98a9cbb3a'],
  ['x2t', 'https://github.com/cryptpad/onlyoffice-x2t-wasm/releases/download/v9.3.2+4/x2t.zip',
    '638483f21230b421e96ada49fdcac7fb62a5beccd4f989aa4ac0764672816ea1'],
];
const cache = join(here, '.cache');
const out = join(here, 'dist', VERSION);
const work = `${out}.new`;

mkdirSync(cache, { recursive: true });
rmSync(work, { recursive: true, force: true });
mkdirSync(work, { recursive: true });

for (const [name, url, sha] of SOURCES) {
  const zip = join(cache, `${name}-${sha.slice(0, 12)}.zip`);
  if (!existsSync(zip)) {
    console.log('downloading', url);
    const res = await fetch(url);
    if (!res.ok) throw new Error(`${url}: ${res.status}`);
    writeFileSync(`${zip}.part`, Buffer.from(await res.arrayBuffer()));
    renameSync(`${zip}.part`, zip);
  }
  if (createHash('sha256').update(readFileSync(zip)).digest('hex') !== sha) throw new Error(`${zip} is not the file expected`);
  const to = name === 'editor' ? work : join(work, name);
  mkdirSync(to, { recursive: true });
  // Windows and macOS have a tar that reads zip files; the paths are plain ones inside `to`.
  if (process.platform === 'linux') execFileSync('unzip', ['-q', zip, '-d', to]);
  else execFileSync(process.platform === 'win32' ? join(process.env.SystemRoot, 'System32', 'tar.exe') : 'tar', ['-xf', zip, '-C', to]);
}

// What is never opened here: help pages, other editors, old browsers, the macro editor.
const EDITORS = ['documenteditor', 'spreadsheeteditor', 'presentationeditor'];
const drop = (...paths) => paths.forEach((p) => rmSync(join(work, p), { recursive: true, force: true }));
for (const e of EDITORS) {
  drop(`web-apps/apps/${e}/main/resources/help`, `web-apps/apps/${e}/main/ie`, `web-apps/apps/${e}/embed`, `web-apps/apps/${e}/forms`);
}
drop('web-apps/apps/common/main/resources/help', 'web-apps/vendor/monaco', 'sdkjs/visio', 'web-apps/apps/api/wopi');
// Spelling for the languages the app speaks, and the common neighbours.
const SPELL = /^(ar|de_DE|en_GB|en_US|es_ES|fr_FR|id_ID|it_IT|nl_NL|pt_BR|pt_PT|ru_RU|tr_TR|uk_UA)$/;
for (const d of readdirSync(join(work, 'dictionaries'))) if (!SPELL.test(d)) drop(`dictionaries/${d}`);

/** Every change made to the editor's own files is here, so its source together with this script is the source of the pack. */
function patch(file, changes) {
  const path = join(work, file);
  let text = readFileSync(path, 'utf8');
  for (const [from, to, times] of changes) {
    const parts = text.split(from);
    if (times ? parts.length - 1 !== times : parts.length < 2) throw new Error(`${file}: "${from}" found ${parts.length - 1} times`);
    text = parts.join(to);
  }
  writeFileSync(path, text);
}
// The frames are sandboxed: they have no origin of their own and cannot reach into each other.
patch('web-apps/apps/api/documents/api-orig.js', [
  ['_config.parentOrigin = window.location.origin', '_config.parentOrigin = "null"', 1],
  ['_scope.frameOrigin==msg.origin', 'msg.origin==="null"', 1],
]);
// It finds the editors by its own file's name; CryptPad's layer over it (api.js) is not needed, host.js does its part.
renameSync(join(work, 'web-apps/apps/api/documents/api-orig.js'), join(work, 'web-apps/apps/api/documents/api.js'));
for (const e of EDITORS) {
  patch(`web-apps/apps/${e}/main/index.html`, [
    ['"serviceWorker"in navigator', 'false', 1],
    ['window.parent.APP', 'window.APP'],
    ['<head>', '<head><script src="../../../../bridge.js"></script>', 1],
  ]);
}
for (const sdk of ['word', 'cell', 'slide']) for (const f of ['sdk-all-min.js', 'sdk-all.js']) {
  const path = join(work, 'sdkjs', sdk, f);
  const text = readFileSync(path, 'utf8');
  // bridge.js provides APP inside the frame itself.
  const changes = [['window.parent.APP', 'window.APP'], ['window.APP=p&&p.APP;', '']].filter(([from]) => text.includes(from));
  if (f === 'sdk-all-min.js' && changes.length !== 2) throw new Error(`${sdk}: APP`);
  if (changes.length) patch(`sdkjs/${sdk}/${f}`, changes);
}

// The build carries Microsoft's own Arial and Calibri, which may not be passed on. They are taken out of the lists of
// fonts, and the editor is told which free ones have the same widths, as it already knows for Cambria.
const owned = readdirSync(join(work, 'fonts/fonts')).filter((f) => /^(arial|calibri)(b|bd|i|bi|z)?\.ttf$/.test(f));
if (owned.length !== 8) throw new Error(`fonts to replace: ${owned.length}`);
drop(...owned.map((f) => `fonts/fonts/${f}`));
{
  const path = join(work, 'sdkjs/common/AllFonts.js');
  const window = {};
  new Function('window', readFileSync(path, 'utf8'))(window);
  const gone = (name) => name === 'Arial' || name === 'Calibri';
  const { __fonts_files: files, __fonts_infos: infos, __fonts_ranges: ranges, g_fonts_selection_bin: selection } = window;
  // Which font has a letter: start, end and place in the list of fonts. The free ones have the same letters.
  const standIn = { Arial: 'Arimo', Calibri: 'Carlito' };
  const kept = infos.map((info, i) => [...info, i]).filter(([name]) => !gone(name));
  const place = (i) => kept.findIndex(([name]) => name === (standIn[infos[i][0]] ?? infos[i][0]));
  // One record for each font file: its length (these four bytes included), the length of the name, the name, measures.
  const bin = Buffer.from(selection, 'base64');
  const records = [];
  for (let at = 4; at < bin.length; at += bin.readUInt32LE(at)) records.push(bin.subarray(at, at + bin.readUInt32LE(at)));
  if (records.length !== files.length) throw new Error('fonts: unknown format');
  const left = records.filter((r) => !gone(r.toString('utf8', 8, 8 + r.readUInt32LE(4))));
  if (left.length !== records.length - 8 || kept.length !== infos.length - 2) throw new Error('fonts: not the ones expected');
  const count = Buffer.alloc(4);
  count.writeUInt32LE(left.length);
  writeFileSync(path, Object.entries({
    __all_fonts_js_version__: window.__all_fonts_js_version__,
    // By position, so a file still has to be named where one was taken out. Nothing asks for it.
    __fonts_files: files.map((f) => (owned.includes(f.slice(7)) ? '/fonts/Arimo-Regular.ttf' : f)),
    __fonts_infos: kept,
    __fonts_ranges: ranges.map((v, i) => (i % 3 === 2 ? place(v) : v)),
    g_fonts_selection_bin: Buffer.concat([count, ...left]).toString('base64'),
  }).map(([k, v]) => `window["${k}"] = ${JSON.stringify(v)};\n`).join(''));
}
for (const sdk of ['word', 'cell', 'slide']) {
  patch(`sdkjs/${sdk}/sdk-all.js`, [
    ['["Arial","Liberation Sans",', '["Arial","Arimo","Liberation Sans",', 1],
    ['["Times New Roman","Liberation Serif"]', '["Times New Roman","Tinos","Liberation Serif"]', 1],
    ['["Courier New","Liberation Mono"]', '["Courier New","Cousine","Liberation Mono"]', 1],
    ['["Cambria","Caladea"]]', '["Cambria","Caladea"],["Calibri","Carlito"]]', 1],
    ['"Cambria":6,"Caladea":6}', '"Cambria":6,"Caladea":6,"Calibri":7,"Carlito":7}', 1],
    // The picture of a font's name is found by its place in the list as it was.
    ['new CFontInfo(info[0],i$jscomp$0,', 'new CFontInfo(info[0],info[9],', 1],
  ]);
}

for (const f of ['host.html', 'host.js', 'bridge.js', 'convert.js', 'README.md']) cpSync(join(here, f), join(work, f));
cpSync(join(here, 'AGPL-3.0.txt'), join(work, 'AGPL-3.0.txt'));

let raw = 0, packed = 0, count = 0;
(function walk(dir) {
  for (const name of readdirSync(dir)) {
    const file = join(dir, name);
    const info = statSync(file);
    if (info.isDirectory()) { walk(file); continue; }
    if (/\.(br|map)$/.test(name)) { rmSync(file); continue; }
    count++;
    raw += info.size;
    if (info.size > 1024 && /\.(js|css|html|json|svg|wasm|txt|ttf|otf|dic|aff|bin|dat|idx)$/.test(name)) {
      const gz = gzipSync(readFileSync(file), { level: 9 });
      writeFileSync(`${file}.gz`, gz);
      packed += gz.length;
    }
  }
})(work);
rmSync(out, { recursive: true, force: true });
renameSync(work, out);
console.log(`${relative(process.cwd(), out)}: ${count} files, ${raw >> 20} MB, ${packed >> 20} MB compressed`);
