// The Rust client against the real server, with accounts and records the web client's code made:
//   cargo build -p reminote-api
//   npx -y firebase-tools@13 emulators:exec --only auth --project demo-reminote "node --experimental-strip-types rust/client/tests/live.mts"
// It prepares an account, runs tests/live.rs, and then opens what that one wrote.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { SyncCipher, generateIdentity, generateRecoveryKey, wrapSpaceKey, wrapWithPassword } from '../../../web/src/crypto.ts';
import { noteHead } from '../../../web/src/note-head.ts';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const exe = process.platform === 'win32' ? '.exe' : '';
const dir = mkdtempSync(join(tmpdir(), 'reminote-live-'));
// Nobody here has anything left in Firestore.
const firestore = createServer((req, res) => {
  const list = req.method === 'POST' ? [] : { error: { code: 404 } };
  res.writeHead(req.method === 'POST' ? 200 : 404, { 'Content-Type': 'application/json' }).end(JSON.stringify(list));
}).listen(0, '127.0.0.1');
await once(firestore, 'listening');
const port = 8791, site = `http://127.0.0.1:${port}`;
const server = spawn(join(root, `target/debug/reminote-api${exe}`), { stdio: ['ignore', 'ignore', 'inherit'], env: {
  ...process.env, AUTH_EMULATOR: '1', FIREBASE_PROJECT: 'demo-reminote', PORT: String(port), REMINOTE_DATA: dir,
  FIRESTORE_URL: `http://127.0.0.1:${(firestore.address() as { port: number }).port}`,
} });
const json = async (method: string, url: string, token?: string, body?: unknown) => {
  const res = await fetch(url, { method, headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) }, body: body && JSON.stringify(body) });
  if (!res.ok) throw new Error(`${method} ${url}: ${res.status} ${await res.text()}`);
  return res.json();
};
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
let failed = 1;
try {
  for (let i = 0; !(await fetch(`${site}/api/health`).catch(() => null))?.ok; i++) {
    if (i > 100) throw new Error('the API does not start');
    await sleep(100);
  }
  const email = `web-${Date.now()}@example.test`, password = 'şifre-123';
  const { localId: uid, idToken } = await json('POST', 'http://127.0.0.1:9099/identitytoolkit.googleapis.com/v1/accounts:signUp?key=demo-key', undefined, { email, password, returnSecureToken: true });
  const api = (method: string, path: string, body?: unknown) => json(method, site + path, idToken, body);
  const key = generateRecoveryKey(), cipher = await SyncCipher.fromRecoveryKey(key), identity = await generateIdentity();
  await api('PUT', '/api/me/docs/config', { data: { verifier: await cipher.makeVerifier(`users/${uid}/encryption/config`) } });
  await api('PUT', '/api/me/docs/keys', { data: { password: await wrapWithPassword(key, { email, password, uid }) } });
  await api('PUT', '/api/me/docs/identity', { data: { sealed: await cipher.seal(identity, `users/${uid}/encryption/identity`) }, create: true });
  const at = '2026-12-01T08:00:00.000Z';
  const seal = async (c: SyncCipher, place: string, coll: string, id: string, fields: object, scope = 'me') => {
    const document: any = { id, created_at: at, updated_at: at, ...fields }, path = `${place}/${coll}/${id}`;
    const sealed = await c.seal({ deleted: false, document }, path);
    const head = coll === 'notes' ? { head: await c.seal({ document: noteHead(document) }, `${path}/head/${sealed.nonce}`) } : {};
    return { scope, coll, id, sealed, ...head };
  };
  const own = `users/${uid}`, sid = 'family1';
  const todo = { kind: 'todo', is_done: false, is_pinned: false, due_at: null, tags: [], has_audio: false };
  await api('POST', '/api/write', { writes: [
    await seal(cipher, own, 'notes', 'todo1', { ...todo, title: 'Su faturasını öde', content: 'ilk\nikinci', tags: ['ev'] }),
    await seal(cipher, own, 'plans', 'plan1', { type: 'board', title: 'Taşınma' }),
  ] });
  const spaceKey = generateRecoveryKey(), space = await SyncCipher.fromRecoveryKey(spaceKey);
  await api('POST', '/api/spaces', { id: sid, name: 'Ev', modules: { shopping: true }, versions: { 1: await wrapSpaceKey(spaceKey, identity.public, { space: sid, uid, version: 1 }) } });
  await api('POST', '/api/write', { writes: [await seal(space, `spaces/${sid}`, 'shopping', 'milk', { name: 'Süt', checked: false }, sid)] });

  const test = spawn('cargo', ['test', '-p', 'reminote-client', '--test', 'live', '--', '--nocapture', '--test-threads=1'], { cwd: root, stdio: 'inherit', env: { ...process.env, REMINOTE_TEST_SITE: site, WEB_EMAIL: email, WEB_PASSWORD: password, WEB_KEY: key } });
  const [code] = await once(test, 'exit');
  assert.equal(code, 0);

  // What the Rust client wrote, read the way the web client reads it.
  const { scopes } = await api('GET', '/api/sync?c=heads,');
  const find = (scope: string, id: string) => scopes[scope].records.find((r: { id: string }) => r.id === id).sealed;
  const note = await api('GET', '/api/note-body/me/todo1');
  const opened = await cipher.open<any>(note, `${own}/notes/todo1`);
  assert.equal(opened.document.is_done, true);
  assert.equal(opened.document.content, 'sıfır\nilk\nikinci\nüçüncü');
  assert.ok(!Object.keys(opened.document).some((k) => k.startsWith('_')));
  const index = find(`u:${uid}`, 'todo1');
  const head = await cipher.open<any>(index.head, `${own}/notes/todo1/head/${index.nonce}`);
  assert.deepEqual(head.document, JSON.parse(JSON.stringify(noteHead(opened.document))));
  const milk = await space.open<any>(find(`s:${sid}`, 'milk'), `spaces/${sid}/shopping/milk`);
  assert.equal(milk.document.checked, true);
  console.log('The web client reads what Rust wrote.');
  failed = 0;
} catch (e) {
  console.error(e);
} finally {
  server.kill();
  await once(server, 'exit');
  firestore.close();
  rmSync(dir, { recursive: true, force: true });
}
process.exit(failed);
