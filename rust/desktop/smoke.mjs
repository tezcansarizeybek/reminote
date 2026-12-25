// Opens the desktop app three times against the emulators (see src/smoke.js). From the repository root:
//   (cd web && REMINOTE_NO_GZIP=1 npx vite build --mode emulator)
//   cargo build -p reminote-api
//   TAURI_CONFIG='{"identifier":"dev.reminote.smoke"}' REMINOTE_SITE=http://127.0.0.1:8787 \
//     cargo build -p reminote-desktop --features smoke-test
//   npx firebase-tools emulators:exec --project demo-reminote "node rust/desktop/smoke.mjs"
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { crc32, deflateSync } from 'node:zlib';

const exe = process.platform === 'win32' ? '.exe' : '';
const built = (name) => fileURLToPath(new URL(`../../target/debug/${name}${exe}`, import.meta.url));
const dir = mkdtempSync(join(tmpdir(), 'reminote-smoke-'));
writeFileSync(join(dir, 'deneme.txt'), 'Merhaba İzmir');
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
  const limit = setTimeout(() => child.kill(), 60_000);
  createInterface({ input: child.stderr }).on('line', (line) => {
    if (line.startsWith('signin ')) void signIn(line);
    else console.log(run, line.slice(0, 600));
  });
  const [code] = await once(child, 'exit');
  clearTimeout(limit);
  if (code !== 0) throw new Error(`${run} ended with ${code}`);
}

let server = await api();
try {
  await app('first', 'deneme.txt');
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
