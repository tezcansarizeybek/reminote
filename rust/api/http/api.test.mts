// The API over HTTP, on a throwaway folder: cargo build -p reminote-api --example contract, then
// node --test rust/api/http/*.test.mts
import assert from 'node:assert/strict';
import { spawn, type ChildProcess } from 'node:child_process';
import { createSign, generateKeyPairSync } from 'node:crypto';
import { once } from 'node:events';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { fakePlay, PRODUCT } from '../../../web/dev/play.mjs';
import { fakePolar, orderEvent, PRICE, SECRET, sign } from '../../../web/dev/polar.mjs';

process.env.ADMIN_EMAILS = 'admin@example.test';

const PROJECT = 'test-project';
/** Who may buy in test mode. */
const TESTERS = ['opener', 'looker', 'payer', 'forger', 'replayed', 'legacy', 'first', 'second', 'buyer', 'early', 'both', 'player', 'waiter', 'cheat', 'cheap', 'latecomer', 'owner', 'visitor', 'twice', 'returned'].map((n) => `${n}@example.test`).join(', ');
const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });

const b64 = (o: unknown) => Buffer.from(JSON.stringify(o)).toString('base64url');
function token(sub: string, email: string | null, extra: Record<string, unknown> = {}, kid = 'k1') {
  const now = Math.floor(Date.now() / 1000);
  const head = b64({ alg: 'RS256', kid });
  const body = b64({
    iss: `https://securetoken.google.com/${PROJECT}`,
    aud: PROJECT,
    sub,
    iat: now,
    exp: now + 3600,
    email,
    email_verified: true,
    ...extra,
  });
  const sig = createSign('RSA-SHA256').update(`${head}.${body}`).sign(privateKey).toString('base64url');
  return `${head}.${body}.${sig}`;
}

const envelope = (c = 'Y2lwaGVy') => ({ v: 1, nonce: 'AAAAAAAAAAAAAAAA', ciphertext: c, tag: 'BBBBBBBBBBBBBBBBBBBBBBBB' });
const key44 = 'K'.repeat(44);

let server: ChildProcess;
let polar: Awaited<ReturnType<typeof fakePolar>>;
let play: Awaited<ReturnType<typeof fakePlay>>;
let fixture = '';
let base = '';
const A = token('alice', 'alice@example.test');
const B = token('bob', 'bob@example.test');
const C = token('carol', 'carol@example.test');

async function call(tok: string | null, method: string, path: string, body?: unknown) {
  const res = await fetch(base + path, {
    method,
    headers: { ...(tok ? { Authorization: `Bearer ${tok}` } : {}), 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await res.text();
  return { status: res.status, body: text ? JSON.parse(text) : null };
}

async function start(env: Record<string, string | undefined>) {
  const dir = mkdtempSync(join(tmpdir(), 'reminote-'));
  writeFileSync(join(dir, 'public.pem'), publicKey.export({ type: 'spki', format: 'pem' }));
  const binary = fileURLToPath(new URL('../../../target/debug/examples/contract', import.meta.url));
  const child = spawn(binary, [dir], { stdio: ['ignore', 'pipe', 'inherit'], env: { ...process.env, ...env } });
  const url: string = await Promise.race([
    once(child.stdout, 'data').then(([line]) => String(line).trim()),
    once(child, 'exit').then(() => { throw new Error('the API exited'); }),
  ]);
  return { child, dir, url };
}
async function stop(child: ChildProcess, dir: string) {
  child.kill();
  await once(child, 'exit');
  rmSync(dir, { recursive: true, force: true });
}

before(async () => {
  polar = await fakePolar();
  play = await fakePlay();
  ({ child: server, dir: fixture, url: base } = await start({ ...polar.env, ...play.env, PAYMENT_TESTERS: TESTERS }));
  for (const t of [A, B, C]) {
    assert.equal((await call(t, 'PUT', '/api/me/docs/config', { data: { verifier: envelope() } })).status, 200);
  }
});
after(() => { polar.close(); play.close(); return stop(server, fixture); });

test('rejects missing, forged and foreign tokens', async () => {
  assert.equal((await call(null, 'GET', '/api/me')).status, 401);
  const forged = A.slice(0, -4) + 'AAAA';
  assert.equal((await call(forged, 'GET', '/api/me')).status, 401);
  assert.equal((await call(token('x', null, { aud: 'other' }), 'GET', '/api/me')).status, 401);
  assert.equal((await call(token('x', null, { exp: 1 }), 'GET', '/api/me')).status, 401);
  assert.equal((await call(token('x', null, {}, 'unknown'), 'GET', '/api/me')).status, 401);
  const none = `${b64({ alg: 'none' })}.${A.split('.')[1]}.`;
  assert.equal((await call(none, 'GET', '/api/me')).status, 401);
  assert.equal((await call(A, 'GET', '/api/me')).body.uid, 'alice');
});

test('config is written once; keys merge; envelopes are checked', async () => {
  assert.equal((await call(A, 'PUT', '/api/me/docs/config', { data: { verifier: envelope() } })).status, 409);
  assert.equal((await call(A, 'PUT', '/api/me/docs/keys', { data: { account: 'a'.repeat(43) } })).status, 200);
  assert.equal((await call(A, 'PUT', '/api/me/docs/keys', { data: { account: 'short' } })).status, 400);
  assert.equal((await call(A, 'PUT', '/api/me/docs/keys', { data: { other: 1 } })).status, 400);
  const docs = await call(A, 'GET', '/api/me/docs');
  assert.equal(docs.body.keys.account, 'a'.repeat(43));
  const bad = await call(A, 'POST', '/api/write', { writes: [{ scope: 'me', coll: 'notes', id: 'n1', sealed: { v: 1 } }] });
  assert.equal(bad.status, 400);
  const coll = await call(A, 'POST', '/api/write', { writes: [{ scope: 'me', coll: 'secrets', id: 'n1', sealed: envelope() }] });
  assert.equal(coll.status, 400);
});

test('private records sync by cursor and stay private', async () => {
  const w = await call(A, 'POST', '/api/write', {
    writes: [
      { scope: 'me', coll: 'notes', id: 'n1', sealed: envelope('b25l') },
      { scope: 'me', coll: 'notes', id: 'n2', sealed: envelope('dHdv') },
    ],
  });
  assert.equal(w.status, 200);
  const first = await call(A, 'GET', '/api/sync');
  const mine = first.body.scopes['u:alice'];
  assert.deepEqual(mine.records.map((r: any) => r.id), ['n1', 'n2']);
  assert.equal(mine.records[0].sealed.ciphertext, 'b25l');
  // Nothing new after the cursor.
  const again = await call(A, 'GET', `/api/sync?c=u:alice:${mine.seq}`);
  assert.equal(again.body.scopes['u:alice'].records.length, 0);
  // An update moves the record past the cursor.
  await call(A, 'POST', '/api/write', { writes: [{ scope: 'me', coll: 'notes', id: 'n1', sealed: envelope('dXBk') }] });
  const next = await call(A, 'GET', `/api/sync?c=u:alice:${mine.seq}`);
  assert.deepEqual(next.body.scopes['u:alice'].records.map((r: any) => r.id), ['n1']);
  // Bob sees none of it.
  const bob = await call(B, 'GET', '/api/sync');
  assert.deepEqual(Object.keys(bob.body.scopes), ['u:bob']);
  assert.equal(bob.body.scopes['u:bob'].records.length, 0);
});

test('shared spaces: invitations, membership, modules, keys and removal', async () => {
  for (const [t, email] of [[A, 'alice'], [B, 'bob'], [C, 'carol']] as const) {
    assert.equal((await call(t, 'PUT', '/api/profile', { public_key: key44 })).status, 200, email);
  }
  const created = await call(A, 'POST', '/api/spaces', {
    id: 'fam1',
    name: 'Aile',
    modules: { fridge: true, notes: false },
    versions: { 1: { w: 'alice' } },
  });
  assert.equal(created.status, 200);
  assert.equal(created.body.owner, 'alice');

  // Bob is not a member yet: cannot write, read keys or see records.
  const early = await call(B, 'POST', '/api/write', { writes: [{ scope: 'fam1', coll: 'fridge', id: 'f1', sealed: envelope() }] });
  assert.equal(early.status, 403);
  assert.equal((await call(B, 'GET', '/api/spaces/fam1/keys')).status, 403);
  assert.equal((await call(B, 'POST', '/api/spaces/fam1/accept')).status, 403);

  assert.equal((await call(A, 'POST', '/api/spaces/fam1/invite', { email: 'Bob@Example.test' })).status, 200);
  // A key may be wrapped for Bob only under the uid his profile names.
  assert.equal((await call(A, 'PUT', '/api/spaces/fam1/keys/carol', { email: 'bob@example.test', versions: { 1: {} } })).status, 403);
  assert.equal((await call(A, 'PUT', '/api/spaces/fam1/keys/bob', { email: 'bob@example.test', versions: { 1: { w: 'bob' } } })).status, 200);
  // Carol (not invited) cannot wrap keys or accept.
  assert.equal((await call(C, 'PUT', '/api/spaces/fam1/keys/carol', { email: 'carol@example.test', versions: { 1: {} } })).status, 403);
  assert.equal((await call(C, 'POST', '/api/spaces/fam1/accept')).status, 403);

  const bobState = await call(B, 'GET', '/api/state');
  assert.equal(bobState.body.invitations[0].id, 'fam1');
  assert.deepEqual(bobState.body.keys.fam1, { 1: { w: 'bob' } });
  assert.equal((await call(B, 'POST', '/api/spaces/fam1/accept')).status, 200);

  // Only shared modules take writes.
  const off = await call(B, 'POST', '/api/write', { writes: [{ scope: 'fam1', coll: 'notes', id: 'x', sealed: envelope() }] });
  assert.equal(off.status, 403);
  assert.equal((await call(B, 'POST', '/api/write', { writes: [{ scope: 'fam1', coll: 'fridge', id: 'f1', sealed: envelope() }] })).status, 200);
  const aliceSync = await call(A, 'GET', '/api/sync');
  assert.deepEqual(aliceSync.body.scopes['s:fam1'].records.map((r: any) => r.id), ['f1']);
  assert.equal((await call(C, 'GET', '/api/sync')).body.scopes['s:fam1'], undefined);

  // Non-owners cannot rename, delete or remove.
  assert.equal((await call(B, 'PATCH', '/api/spaces/fam1', { name: 'X' })).status, 403);
  assert.equal((await call(B, 'DELETE', '/api/spaces/fam1')).status, 403);
  assert.equal((await call(B, 'POST', '/api/spaces/fam1/remove', { uid: 'alice', key_version: 2 })).status, 403);
  // The owner removes Bob; the key version must move forward.
  assert.equal((await call(A, 'POST', '/api/spaces/fam1/remove', { uid: 'bob', key_version: 1 })).status, 400);
  assert.equal((await call(A, 'POST', '/api/spaces/fam1/remove', { uid: 'bob', key_version: 2 })).status, 200);
  assert.equal((await call(B, 'GET', '/api/sync')).body.scopes['s:fam1'], undefined);
  assert.equal((await call(B, 'GET', '/api/state')).body.keys.fam1, undefined);
  assert.equal((await call(A, 'DELETE', '/api/spaces/fam1')).status, 200);
  assert.equal((await call(A, 'GET', '/api/sync')).body.scopes['s:fam1'], undefined);
});

test('a verified address is not taken over by an unverified account', async () => {
  const squatter = token('mallory', 'alice@example.test', { email_verified: false });
  assert.equal((await call(squatter, 'PUT', '/api/profile', { public_key: key44 })).status, 409);
  assert.equal((await call(B, 'GET', '/api/profiles/alice%40example.test')).body.uid, 'alice');
});

test('50 MiB per attachment and 500 MiB of payload per account, including retries', async () => {
  const user = token('limits', 'limits@example.test');
  await call(user, 'PUT', '/api/me/docs/config', { data: { verifier: envelope() } });
  const put = (part: string, n: number) => call(user, 'PUT', '/api/att/large/' + part, { sealed: envelope(Buffer.alloc(n).toString('base64')) });
  const chunk = 512 * 1024;
  assert.equal((await put('99', chunk)).status, 200);
  assert.equal((await put('100', 1)).status, 413);
  assert.equal((await put('099', 1)).status, 413);
  assert.equal((await put('0', chunk + 1)).status, 413);
  const db = new DatabaseSync(join(fixture, 'reminote.db'));
  try {
    db.prepare("UPDATE attachments SET payload=NULL WHERE uid='limits'").run();
    db.prepare("INSERT INTO attachments(uid,id,part,size,payload) VALUES('limits','older','0',1,?)").run(500 * 1024 * 1024 - chunk);
  } finally { db.close(); }
  assert.equal((await put('0', 1)).status, 507);
  assert.equal((await put('99', chunk)).status, 200);
  assert.equal((await put('meta', 8)).status, 200);
});

test('full personal quota can be retried without losing old ciphertext', async () => {
  const user = token('recovery', 'recovery@example.test');
  const put = (path: string) => call(user, 'PUT', '/api/att/' + path, { sealed: envelope() });
  await call(user, 'PUT', '/api/me/docs/config', { data: { verifier: envelope() } });
  assert.equal((await put('old/meta')).status, 200);
  const db = new DatabaseSync(join(fixture, 'reminote.db'));
  try {
    db.prepare("UPDATE attachments SET size=? WHERE uid='recovery'").run(670 * 1024 * 1024);
  } finally {
    db.close();
  }
  assert.equal((await put('fresh/0')).status, 507);
  const { uid, seq, ids } = (await call(user, 'GET', '/api/attachment-scan')).body;
  assert.deepEqual(ids, ['old']);
  assert.equal((await call(B, 'POST', '/api/attachment-credit', { uid, seq, ids })).status, 409);
  assert.equal((await call(user, 'POST', '/api/attachment-credit', { uid, seq, ids })).status, 200);
  assert.equal((await put('fresh/0')).status, 200);
  assert.equal((await call(user, 'GET', '/api/att/old/meta')).body.ciphertext, 'Y2lwaGVy');
});

test('attachments are private to their owner', async () => {
  assert.equal((await call(A, 'PUT', '/api/att/at1/0', { sealed: envelope() })).status, 200);
  assert.equal((await call(A, 'PUT', '/api/att/at1/meta', { sealed: envelope() })).status, 200);
  assert.equal((await call(A, 'GET', '/api/att/at1/0')).body.ciphertext, 'Y2lwaGVy');
  assert.equal((await call(B, 'GET', '/api/att/at1/0')).status, 404);
  assert.equal((await call(A, 'PUT', '/api/att/at1/..%2Fx', { sealed: envelope() })).status, 400);
  assert.deepEqual((await call(A, 'GET', '/api/att')).body.ids, ['at1']);
  assert.deepEqual((await call(B, 'GET', '/api/att')).body.ids, []);
});

/** A space of Alice's that Bob has joined. */
async function sharedSpace(id: string, modules: Record<string, boolean>) {
  for (const t of [A, B]) await call(t, 'PUT', '/api/profile', { public_key: key44 });
  assert.equal((await call(A, 'POST', '/api/spaces', { id, name: id, modules, versions: { 1: {} } })).status, 200);
  assert.equal((await call(A, 'POST', `/api/spaces/${id}/invite`, { email: 'bob@example.test' })).status, 200);
  assert.equal((await call(B, 'POST', `/api/spaces/${id}/accept`)).status, 200);
}
const numbered = (nonce: string, c?: string) => ({ ...envelope(c), nonce: nonce.padEnd(16, 'A') });
const note = (scope: string, id: string, sealed: unknown, extra = {}) =>
  ({ writes: [{ scope, coll: 'notes', id, sealed, ...extra }] });

test('encrypted note heads are optional, scoped, and expire with the body', async () => {
  await sharedSpace('headsTest', { notes: true });
  const path = '/api/note-body/headsTest/large';
  const scope = 's:headsTest';
  const first = numbered('body', 'YWJj');
  const head = numbered('head', 'ZGVm');
  const read = async (query: string) => (await call(B, 'GET', '/api/sync' + query)).body.scopes[scope].records[0].sealed;
  const preview = numbered('preview');
  const card = path.replace('note-body', 'note-preview');
  await call(A, 'POST', '/api/write', note('headsTest', 'large', first, { head, preview }));
  assert.deepEqual((await call(B, 'GET', card)).body, { preview });
  assert.notEqual((await call(C, 'GET', card)).status, 200);
  assert.deepEqual(await read('?c=heads,'), { nonce: first.nonce, head });
  assert.deepEqual(await read(''), first);
  assert.deepEqual((await call(B, 'GET', path)).body, first);
  assert.notEqual((await call(C, 'GET', path)).status, 200);
  const next = numbered('new');
  await call(B, 'POST', '/api/write', note('headsTest', 'large', next));
  const index = (nonce: string) => call(A, 'POST', '/api/note-heads', { heads: [{ scope: 'headsTest', id: 'large', nonce, head }] });
  assert.deepEqual((await call(B, 'GET', card)).body, { preview: null });
  await index(first.nonce);
  assert.deepEqual(await read('?c=heads,'), next);
  await index(next.nonce);
  assert.deepEqual(await read('?c=heads,'), { nonce: next.nonce, head });
});

test('one window at a time edits a file', async () => {
  await sharedSpace('spLock', { docs: true });
  await call(A, 'POST', '/api/write', { writes: [{ scope: 'spLock', coll: 'docs', id: 'f1', sealed: envelope() }] });
  const lock = (who: string, holder: string, release = false, id = 'f1') =>
    call(who, 'POST', '/api/file-lock', { space: 'spLock', id, holder, release });
  assert.deepEqual((await lock(A, 'w1')).body, { mine: true, by: null });
  assert.deepEqual((await lock(A, 'w1')).body, { mine: true, by: null });
  assert.deepEqual((await lock(A, 'w2')).body, { mine: false, by: null });
  assert.deepEqual((await lock(B, 'w3')).body, { mine: false, by: 'alice@example.test' });
  // Only whoever has it can give it up.
  await lock(B, 'w3', true);
  assert.equal((await lock(B, 'w3')).body.mine, false);
  await lock(A, 'w1', true);
  assert.equal((await lock(B, 'w3')).body.mine, true);
  assert.equal((await lock(C, 'w4')).status, 403);
  assert.equal((await lock(A, 'w1', false, 'missing')).status, 404);
});

test('a run of saves of a text file is one version, each one of an attached file its own', async () => {
  await sharedSpace('spRuns', { docs: true });
  for (const id of ['text', 'pdf']) for (const letter of ['A', 'B', 'C']) {
    await call(A, 'POST', '/api/write', { writes: [{ scope: 'spRuns', coll: 'docs', id, sealed: { ...envelope(), nonce: letter.repeat(16) }, ...(id === 'text' ? { text: true } : {}) }] });
  }
  const count = async (id: string) => (await call(B, 'GET', `/api/history/docs/spRuns/${id}`)).body.versions.length;
  assert.deepEqual([await count('text'), await count('pdf')], [1, 3]);
});

test('a space keeps its own attachments, for its members only', async () => {
  await sharedSpace('spAtt', { notes: true });
  assert.equal((await call(A, 'PUT', '/api/spaces/spAtt/att/ph1/0', { sealed: envelope('cGhvdG8=') })).status, 200);
  assert.deepEqual((await call(B, 'GET', '/api/spaces/spAtt/att')).body.ids, [], 'not there before its meta');
  assert.equal((await call(A, 'PUT', '/api/spaces/spAtt/att/ph1/meta', { sealed: envelope() })).status, 200);
  assert.deepEqual((await call(B, 'GET', '/api/spaces/spAtt/att')).body.ids, ['ph1']);
  assert.equal((await call(B, 'GET', '/api/spaces/spAtt/att/ph1/0')).body.ciphertext, 'cGhvdG8=');
  assert.equal((await call(C, 'GET', '/api/spaces/spAtt/att/ph1/0')).status, 403);
  assert.equal((await call(C, 'GET', '/api/spaces/spAtt/att')).status, 403);
  assert.equal((await call(C, 'PUT', '/api/spaces/spAtt/att/ph1/0', { sealed: envelope() })).status, 403);
  // Neither member's private attachments change.
  assert.equal((await call(A, 'GET', '/api/att/ph1/0')).status, 404);
  assert.equal((await call(A, 'PATCH', '/api/spaces/spAtt', { modules: { notes: false } })).status, 200);
  assert.equal((await call(B, 'PUT', '/api/spaces/spAtt/att/ph2/0', { sealed: envelope() })).status, 403);
  assert.equal((await call(A, 'DELETE', '/api/spaces/spAtt')).status, 200);
  assert.equal((await call(A, 'GET', '/api/spaces/spAtt/att/ph1/0')).status, 404);
  // A new space under the same id starts empty.
  await call(A, 'POST', '/api/spaces', { id: 'spAtt', name: 'x', modules: { notes: true }, versions: { 1: {} } });
  assert.deepEqual((await call(A, 'GET', '/api/spaces/spAtt/att')).body.ids, []);
});

test('a write based on an old copy is handed the current one instead of replacing it', async () => {
  await sharedSpace('spCas', { notes: true });
  const [first, bobs, alices] = [numbered('one'), numbered('two', 'Ym9i'), numbered('three', 'YWxpY2U=')];
  await call(A, 'POST', '/api/write', note('spCas', 'c1', first));
  const ok = await call(B, 'POST', '/api/write', note('spCas', 'c1', bobs, { base: first.nonce }));
  assert.deepEqual(ok.body.conflicts, []);
  const late = await call(A, 'POST', '/api/write', {
    writes: [...note('spCas', 'c1', alices, { base: first.nonce }).writes, ...note('spCas', 'c2', first).writes],
  });
  assert.equal(late.status, 200);
  assert.deepEqual(late.body.conflicts, [{ index: 0, sealed: bobs }]);
  assert.equal(late.body.seqs[0], null);
  assert.equal(typeof late.body.seqs[1], 'number');
  // The same write again (its answer was lost) is taken.
  assert.deepEqual((await call(B, 'POST', '/api/write', note('spCas', 'c1', bobs, { base: first.nonce }))).body.conflicts, []);
  assert.deepEqual((await call(A, 'POST', '/api/write', note('spCas', 'c1', alices, { base: bobs.nonce }))).body.conflicts, []);
});

test('files keep quick revisions separately from notes and allow attachments in docs-only spaces', async () => {
  await sharedSpace('spFiles', { docs: true });
  const path = '/api/history/docs/spFiles/file1';
  const save = (n: string, forget = false) => call(A, 'POST', '/api/write', {
    writes: [{ scope: 'spFiles', coll: 'docs', id: 'file1', sealed: numbered(n, 'YQ=='), forget }],
  });
  assert.equal((await call(A, 'PUT', '/api/spaces/spFiles/att/file1/0', { sealed: envelope() })).status, 200);
  for (const n of ['a', 'b', 'b']) assert.equal((await save(n)).status, 200);
  const versions = (await call(B, 'GET', path)).body.versions;
  assert.equal(versions.length, 2);
  assert.equal((await call(B, 'GET', path + '?c=' + versions[0].ver)).body.versions.length, 1);
  assert.equal((await call(C, 'GET', path)).status, 403);
  assert.deepEqual((await call(A, 'GET', '/api/history/spFiles/file1')).body.versions, []);
  await save('c', true);
  assert.deepEqual((await call(A, 'GET', path)).body.versions, []);
});

test('notes keep their versions, for whoever can read the note', async () => {
  await sharedSpace('spHis', { notes: true });
  const versions = async (t: string, path: string) => (await call(t, 'GET', path)).body.versions.map((v: any) => [v.uid, v.sealed.ciphertext]);
  await call(A, 'POST', '/api/write', note('spHis', 'h1', numbered('a', 'YQ==')));
  await call(A, 'POST', '/api/write', note('spHis', 'h1', numbered('b', 'Yg==')));
  await call(B, 'POST', '/api/write', note('spHis', 'h1', numbered('c', 'Yw==')));
  await call(A, 'POST', '/api/write', note('spHis', 'h1', numbered('d', 'ZA==')));
  // One person's quick saves are one version; another person's never replace it.
  assert.deepEqual(await versions(B, '/api/history/spHis/h1'), [['alice', 'ZA=='], ['bob', 'Yw=='], ['alice', 'Yg==']]);
  const newest = (await call(B, 'GET', '/api/history/spHis/h1')).body.versions[0].ver;
  assert.deepEqual(await versions(B, `/api/history/spHis/h1?c=${newest}`), [['bob', 'Yw=='], ['alice', 'Yg==']]);
  assert.equal((await call(C, 'GET', '/api/history/spHis/h1')).status, 403);
  await call(A, 'POST', '/api/write', note('me', 'h1', numbered('p', 'cHJpdmF0ZQ==')));
  assert.deepEqual(await versions(B, '/api/history/me/h1'), []);
  assert.deepEqual(await versions(A, '/api/history/me/h1'), [['alice', 'cHJpdmF0ZQ==']]);
  await call(A, 'POST', '/api/write', note('me', 'h1', numbered('q'), { forget: true }));
  assert.deepEqual(await versions(A, '/api/history/me/h1'), []);
});

test('only the admin manages AI access, and nginx asks before AI calls', async () => {
  const admin = token('adm', 'admin@example.test');
  assert.equal((await call(A, 'PUT', '/api/admin/ai-access', { emails: ['a@b.c'] })).status, 403);
  assert.equal((await call(A, 'GET', '/api/auth/ai')).status, 403);
  assert.equal((await call(admin, 'PUT', '/api/admin/ai-access', { emails: ['ALICE@example.test'] })).status, 200);
  assert.equal((await call(A, 'GET', '/api/auth/ai')).status, 204);
  assert.equal((await call(B, 'GET', '/api/auth/ai')).status, 403);
  const unverified = token('alice2', 'alice@example.test', { email_verified: false });
  assert.equal((await call(unverified, 'GET', '/api/auth/ai')).status, 403);
});

test('only verified allowlisted emails can use NIM, even with legacy settings', async () => {
  const unverified = token('alice3', 'carol@example.test', { email_verified: false });
  assert.equal((await call(unverified, 'GET', '/api/auth/ai')).status, 403);
  process.env.AI_FOR_EVERYONE = '1';
  try {
    assert.equal((await call(unverified, 'GET', '/api/auth/ai')).status, 403);
    assert.equal((await call(B, 'GET', '/api/me')).body.ai, false);
    const admin = token('adm', 'admin@example.test');
    assert.equal((await call(admin, 'GET', '/api/auth/ai')).status, 403);
    assert.equal((await call(admin, 'PUT', '/api/admin/ai-access', { emails: [] })).status, 200);
    assert.equal((await call(A, 'GET', '/api/auth/ai')).status, 403);
  } finally {
    delete process.env.AI_FOR_EVERYONE;
  }
  assert.equal((await fetch(`${base}/api/auth/ai`)).status, 401);
});

test('live updates need a one-time ticket', async () => {
  assert.equal((await fetch(`${base}/api/events?t=nope`)).status, 401);
  const { ticket } = (await call(A, 'POST', '/api/events/ticket')).body;
  const ctrl = new AbortController();
  const res = await fetch(`${base}/api/events?t=${ticket}`, { signal: ctrl.signal });
  assert.equal(res.headers.get('content-type'), 'text/event-stream');
  const reader = res.body!.getReader();
  assert.match(new TextDecoder().decode((await reader.read()).value), /event: hello/);
  await call(A, 'POST', '/api/write', { writes: [{ scope: 'me', coll: 'notes', id: 'live', sealed: envelope() }] });
  assert.match(new TextDecoder().decode((await reader.read()).value), /event: records/);
  ctrl.abort();
  assert.equal((await fetch(`${base}/api/events?t=${ticket}`)).status, 401);
});

test('pushes reach fellow members only, in their language', async () => {
  const sid = 'pushspace01';
  assert.equal((await call(A, 'POST', '/api/spaces', { id: sid, name: 'Aile', modules: { plans: true }, versions: { 1: { w: 'alice' } } })).status, 200);
  assert.equal((await call(A, 'POST', `/api/spaces/${sid}/invite`, { email: 'bob@example.test' })).status, 200);
  assert.equal((await call(B, 'POST', `/api/spaces/${sid}/accept`)).status, 200);
  assert.equal((await call(B, 'PUT', '/api/push/token', { token: 'bob-phone-token-0123456789', locale: 'tr' })).status, 200);
  assert.equal((await call(C, 'PUT', '/api/push/token', { token: 'gone-carol-token-0123456789', locale: 'en' })).status, 200);
  assert.equal((await call(B, 'PUT', '/api/push/token', { token: 'x' })).status, 400);

  // Carol is not in the space: she can neither send nor receive.
  assert.equal((await call(C, 'POST', '/api/notify', { space: sid, uids: ['bob'], kind: 'assigned' })).status, 403);
  assert.equal((await call(A, 'POST', '/api/notify', { space: sid, uids: ['carol'], kind: 'assigned' })).status, 403);
  assert.equal((await call(A, 'POST', '/api/notify', { space: sid, uids: ['bob'], kind: 'other' })).status, 400);

  const res = await call(A, 'POST', '/api/notify', { space: sid, uids: ['bob', 'alice'], kind: 'assigned' });
  assert.equal(res.status, 200);
  assert.equal(res.body.sent, 1);
  const last = JSON.parse(readFileSync(join(fixture, 'sent.jsonl'), 'utf8').trim().split('\n').at(-1)!);
  assert.equal(last.token, 'bob-phone-token-0123456789');
  assert.match(last.body, /alice@example\.test.*Aile/);
  assert.equal(last.title, 'Size bir görev atandı');
  assert.equal(last.href, '#/agenda');

  assert.equal((await call(A, 'POST', '/api/notify', { space: sid, uids: ['bob'], kind: 'mentioned' })).body.sent, 1);
  const mention = JSON.parse(readFileSync(join(fixture, 'sent.jsonl'), 'utf8').trim().split('\n').at(-1)!);
  assert.deepEqual([mention.title, mention.href, mention.channel], ['Sizden bahsedildi', '#/mentions', 'mentions']);

  // A signed-out phone stops getting them.
  assert.equal((await call(B, 'DELETE', '/api/push/token', { token: 'bob-phone-token-0123456789' })).status, 200);
  assert.equal((await call(A, 'POST', '/api/notify', { space: sid, uids: ['bob'], kind: 'assigned' })).body.sent, 0);

  // Too many in a minute.
  let status = 200;
  for (let i = 0; i < 31 && status === 200; i++) status = (await call(A, 'POST', '/api/notify', { space: sid, uids: ['bob'], kind: 'assigned' })).status;
  assert.equal(status, 429);
});

// Payments. A stand-in for Polar's sandbox (web/dev/polar.mjs) opens the pages and signs the events.
type Payment = { id: string; type: string; reference?: string; at?: number; status?: string };
type Forgery = { signature?: string; sent?: number | string; url?: string; id?: string; key?: Buffer };
const seconds = () => Math.floor(Date.now() / 1000);
async function pay(event: Payment, { sent = seconds(), url = base, key, id = event.id, signature }: Forgery = {}) {
  const raw = orderEvent(event);
  const headers = { 'webhook-id': id, 'webhook-timestamp': String(sent), 'webhook-signature': signature ?? sign(event.id, sent, raw, key) };
  return (await fetch(`${url}/api/payments/events`, { method: 'POST', body: raw, headers })).status;
}
/** Opens the payment page as this account and returns the reference its payment will carry. */
async function checkout(name: string): Promise<string> {
  const res = await call(person(name), 'POST', '/api/payments/checkout');
  assert.equal(res.status, 200, JSON.stringify(res.body));
  return polar.asked.at(-1).body.metadata.reference;
}
function rows(sql: string, dir = fixture): any[] {
  const db = new DatabaseSync(join(dir, 'reminote.db'), { readOnly: true });
  try {
    return db.prepare(sql).all().map((r) => ({ ...r }));
  } finally {
    db.close();
  }
}
const written = (dir = fixture) => [rows('SELECT * FROM purchase_events', dir), rows('SELECT * FROM purchases', dir)];
const person = (name: string, extra = {}) => token(name, `${name}@example.test`, extra);
const ads = async (tok: string) => (await call(tok, 'GET', '/api/me')).body.ads;
const offer = async (tok: string) => (await call(tok, 'GET', '/api/me')).body.offer;
const FREE = { free: false, reason: null };
const PAID = { free: true, reason: 'purchase' };
const REFUNDED = { free: false, reason: 'refunded' };
const LISTED = { free: true, reason: 'admin' };
const allow = async (...emails: string[]) =>
  assert.equal((await call(token('adm', 'admin@example.test'), 'PUT', '/api/admin/ai-access', { emails })).status, 200);

test('the payment page is opened only for a signed-in account, whose reference is kept first', async () => {
  assert.equal((await call(null, 'POST', '/api/payments/checkout')).status, 401);
  const asked = polar.asked.length;
  const res = await fetch(`${base}/api/payments/checkout`, { method: 'POST', headers: { Authorization: `Bearer ${person('opener')}`, Origin: 'https://reminote.test' } });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { url: `${polar.env.PAYMENT_API}/pay/${asked + 1}` });
  const { path, auth, body } = polar.asked.at(-1);
  assert.equal(path, '/v1/checkouts/');
  assert.equal(auth, 'Bearer polar_oat_test');
  assert.deepEqual(body.prices, { 'product-1': [{ amount_type: 'fixed', price_amount: PRICE.amount, price_currency: PRICE.currency }] });
  assert.equal(body.success_url, 'https://reminote.test/#/settings/paid');
  assert.doesNotMatch(JSON.stringify(body), /opener|example\.test/, 'the provider learns nothing about the account');
  assert.deepEqual(rows(`SELECT source,uid FROM payment_refs WHERE external_ref='${body.metadata.reference}'`), [{ source: 'polar-sandbox', uid: 'opener' }]);
  assert.deepEqual(await ads(person('opener')), FREE, 'opening the page buys nothing');
});

test('a page that fails or asks another price is not opened', async () => {
  try {
    polar.failing = true;
    assert.equal((await call(person('opener'), 'POST', '/api/payments/checkout')).status, 502);
    polar.failing = false;
    for (const other of [{ amount: PRICE.amount + 1 }, { currency: 'usd' }, { url: 'javascript:alert(1)' }]) {
      polar.answer = (page: object) => ({ ...page, ...other });
      assert.equal((await call(person('opener'), 'POST', '/api/payments/checkout')).status, 502, JSON.stringify(other));
    }
  } finally {
    polar.failing = false;
    polar.answer = (page: object) => page;
  }
});

test('only test accounts that see ads get the offer', async () => {
  assert.deepEqual(await offer(person('looker')), PRICE);
  for (const tok of [person('stranger'), person('looker', { email_verified: false })]) {
    assert.equal(await offer(tok), null);
    assert.equal((await call(tok, 'POST', '/api/payments/checkout')).status, 503);
  }
  await pay({ id: 'look-e1', type: 'order.paid', reference: await checkout('looker') });
  assert.equal(await offer(person('looker')), null, 'nothing more to buy');
  assert.equal((await call(person('looker'), 'POST', '/api/payments/checkout')).status, 409);
  try {
    await allow('opener@example.test');
    assert.equal(await offer(person('opener')), null, "on the admin's list");
    assert.equal((await call(person('opener'), 'POST', '/api/payments/checkout')).status, 409);
  } finally {
    await allow();
  }
});

test('a signed-in account cannot buy or refund by asking', async () => {
  const [free, paid] = [person('asker'), person('payer')];
  const reference = await checkout('payer');
  assert.equal(await pay({ id: 'ask-e1', type: 'order.paid', reference }), 200);
  const before = written();
  assert.equal((await call(free, 'POST', '/api/purchase', { reference: 'invented' })).status, 404);
  assert.equal((await call(paid, 'POST', '/api/purchase/refund', { reference })).status, 404);
  // A sign-in is no signature.
  assert.equal((await call(free, 'POST', '/api/payments/events', JSON.parse(orderEvent({ type: 'order.paid', reference })))).status, 401);
  assert.deepEqual(await ads(free), FREE);
  assert.deepEqual(await ads(paid), PAID);
  assert.deepEqual(written(), before);
});

test('unsigned, forged, malformed and unknown payment events write nothing', async () => {
  const event = { id: 'forge-e1', type: 'order.paid', reference: await checkout('forger') };
  const before = written();
  for (const signature of ['', 'not base64!', 'v1,', sign(event.id, seconds(), '{}'), sign(event.id, seconds(), orderEvent(event)).slice(3)]) {
    assert.equal(await pay(event, { signature }), 401, signature);
  }
  assert.equal(await pay(event, { key: Buffer.from('another secret of 32 bytes length') }), 401, 'signed with another key');
  assert.equal(await pay(event, { id: 'forge-e2' }), 401, 'the id is signed too');
  const old = seconds() - 60;
  assert.equal(await pay(event, { signature: sign(event.id, old, orderEvent(event)) }), 401, 'and so is the time');
  assert.equal(await pay({ ...event, reference: 'nobody' }), 404);
  assert.equal(await pay({ ...event, type: 'order.refunded', reference: 'nobody' }), 404);
  assert.equal(await pay({ ...event, id: '' }), 400);
  // Genuine, but not about a whole purchase of ours: taken, so the provider does not send them again.
  assert.equal(await pay({ ...event, reference: undefined }), 200);
  assert.equal(await pay({ ...event, type: 'order.created' }), 200);
  assert.deepEqual(written(), before);
  assert.deepEqual(await ads(person('forger')), FREE);
});

test('a genuine event caught and sent again later is refused', async () => {
  const event = { id: 'replay-e1', type: 'order.paid', reference: await checkout('replayed') };
  const before = written();
  for (const sent of [seconds() - 301, seconds() + 330, 'soon', '']) assert.equal(await pay(event, { sent }), 401, String(sent));
  assert.deepEqual(written(), before);
  assert.equal(await pay(event, { sent: seconds() - 240 }), 200, 'a slow delivery is still taken');
  assert.deepEqual(await ads(person('replayed')), PAID);
});

test('secrets made before September 2026 sign with their text', async () => {
  const event = { id: 'legacy-e1', type: 'order.paid', reference: await checkout('legacy') };
  assert.equal(await pay(event, { key: Buffer.from(SECRET) }), 200);
});

test('without its settings nothing is sold; without a secret every event is refused', async () => {
  const testers = { PAYMENT_TESTERS: 'alice@example.test' };
  const cases: Record<string, string | undefined>[] = [
    ...[undefined, '', ' '].map((secret) => ({ PAYMENT_WEBHOOK_SECRET: secret })),
    ...['PAYMENT_TOKEN', 'PAYMENT_PRODUCT', 'PAYMENT_PRICE', 'PAYMENT_TESTERS'].map((name) => ({ [name]: undefined })),
    { PAYMENT_PRICE: '0 try' },
    // There is no way to the live address.
    { PAYMENT_API: 'https://api.polar.sh' },
  ];
  await Promise.all(cases.map(async (change) => {
    const off = await start({ ...polar.env, ...testers, ...change });
    try {
      const tell = async (method: string, path: string) => (await fetch(off.url + path, { method, headers: { Authorization: `Bearer ${A}` } }));
      assert.equal((await (await tell('GET', '/api/me')).json()).offer, null, JSON.stringify(change));
      assert.equal((await tell('POST', '/api/payments/checkout')).status, 503, JSON.stringify(change));
      if ('PAYMENT_WEBHOOK_SECRET' in change) {
        const event = { id: 'off-e1', type: 'order.paid', reference: 'off-1' };
        assert.equal(await pay(event, { url: off.url }), 503);
        assert.equal(await pay(event, { url: off.url, key: Buffer.from(change.PAYMENT_WEBHOOK_SECRET ?? '') }), 503, 'signed with the empty key');
      }
      assert.deepEqual(written(off.dir), [[], []]);
    } finally {
      await stop(off.child, off.dir);
    }
  }));
});

test('a payment counts for the account that opened its page', async () => {
  const [first, second] = [await checkout('first'), await checkout('second')];
  assert.notEqual(first, second);
  assert.equal(await pay({ id: 'own-e1', type: 'order.paid', reference: first }), 200);
  assert.deepEqual(await ads(person('first')), PAID);
  assert.deepEqual(await ads(person('second')), FREE);
});

test('a purchase, its refund and repeats of both are each kept once', async () => {
  const who = person('buyer');
  assert.deepEqual(await ads(who), FREE);
  const reference = await checkout('buyer');
  const bought = { id: 'buy-e1', type: 'order.paid', reference, at: 1_700_000_100 };
  const refunded = { id: 'buy-e2', type: 'order.refunded', reference, at: 1_700_000_200 };
  const events = () => rows(`SELECT event_id,kind,uid,occurred_at FROM purchase_events WHERE external_ref='${reference}' ORDER BY event_id`);
  const purchases = () => rows(`SELECT uid,purchased_at,refunded_at FROM purchases WHERE external_ref='${reference}'`);
  const first = { event_id: 'buy-e1', kind: 'purchase', uid: 'buyer', occurred_at: bought.at };

  assert.deepEqual(await Promise.all([pay(bought), pay(bought)]), [200, 200]);
  assert.equal(await pay(bought), 200);
  assert.deepEqual(events(), [first]);
  assert.deepEqual(purchases(), [{ uid: 'buyer', purchased_at: bought.at, refunded_at: null }]);
  assert.deepEqual(await ads(who), PAID);
  assert.equal(await pay({ ...refunded, id: 'buy-e1' }), 409, 'the id of another event');
  assert.equal(await pay({ ...refunded, id: 'buy-e0', status: 'partially_refunded' }), 200);
  assert.deepEqual(await ads(who), PAID, 'a partial refund leaves the purchase');

  assert.equal(await pay(refunded), 200);
  assert.equal(await pay(refunded), 200);
  assert.equal(await pay(bought), 200, 'the purchase sent again does not undo the refund');
  assert.deepEqual(events(), [first, { event_id: 'buy-e2', kind: 'refund', uid: 'buyer', occurred_at: refunded.at }]);
  assert.deepEqual(purchases(), [{ uid: 'buyer', purchased_at: bought.at, refunded_at: refunded.at }]);
  assert.deepEqual(await ads(who), REFUNDED);
  assert.equal(await pay({ ...bought, id: 'buy-e4', at: 1_700_000_300 }), 200, 'nor does another event about the same payment');
  assert.deepEqual(await ads(who), REFUNDED);

  // A later payment counts on its own.
  assert.equal(await pay({ id: 'buy-e3', type: 'order.paid', reference: await checkout('buyer') }), 200);
  assert.deepEqual(await ads(who), PAID);

  const db = new DatabaseSync(join(fixture, 'reminote.db'));
  try {
    assert.throws(() => db.exec("UPDATE purchase_events SET kind='refund'"), /append-only/);
    assert.throws(() => db.exec('DELETE FROM purchase_events'), /append-only/);
  } finally {
    db.close();
  }
});

test('a refund that arrives before its purchase still counts', async () => {
  const who = person('early');
  const reference = await checkout('early');
  assert.equal(await pay({ id: 'early-e2', type: 'order.refunded', reference, at: 1_700_000_200 }), 200);
  assert.deepEqual(await ads(who), FREE);
  assert.equal(await pay({ id: 'early-e1', type: 'order.paid', reference, at: 1_700_000_100 }), 200);
  assert.deepEqual(await ads(who), REFUNDED);
  assert.deepEqual(rows(`SELECT purchased_at,refunded_at FROM purchases WHERE external_ref='${reference}'`), [{ purchased_at: 1_700_000_100, refunded_at: 1_700_000_200 }]);
  assert.equal(rows(`SELECT 1 FROM purchase_events WHERE external_ref='${reference}'`).length, 2);
});

test("the admin's list and a purchase are separate reasons for no ads", async () => {
  const [both, listed] = [person('both'), person('listed')];
  const reference = await checkout('both');
  try {
    await allow('both@example.test', 'listed@example.test');
    assert.deepEqual(await ads(listed), LISTED);
    assert.deepEqual(await ads(person('listed', { email_verified: false })), FREE, 'the address must be verified');
    assert.equal(await pay({ id: 'both-e1', type: 'order.paid', reference }), 200);
    assert.deepEqual(await ads(both), LISTED);
    // Off the list: the purchase remains.
    await allow();
    assert.deepEqual(await ads(both), PAID);
    assert.deepEqual(await ads(listed), FREE);
    // On the list again and refunded: the list remains.
    await allow('both@example.test');
    assert.equal(await pay({ id: 'both-e2', type: 'order.refunded', reference }), 200);
    assert.deepEqual(await ads(both), LISTED);
    await allow();
    assert.deepEqual(await ads(both), REFUNDED);
  } finally {
    await allow();
  }
});

// Google Play. A stand-in for its Developer API (web/dev/play.mjs) knows the purchases; the app only sends tokens.
const claim = (name: string, token: unknown) => call(person(name), 'POST', '/api/payments/play', { token });
async function playStart(name: string): Promise<string> {
  const res = await call(person(name), 'POST', '/api/payments/play/start');
  assert.equal(res.status, 200, JSON.stringify(res.body));
  assert.equal(res.body.product, PRODUCT);
  return res.body.reference;
}
const playRows = (reference: string) => rows(`SELECT source,uid,refunded_at FROM purchases WHERE external_ref='${reference}'`);
async function becomes(name: string, wanted: object) {
  for (let i = 0; i < 50; i++) {
    if (JSON.stringify(await ads(person(name))) === JSON.stringify(wanted)) return;
    await new Promise((r) => setTimeout(r, 100));
  }
  assert.deepEqual(await ads(person(name)), wanted);
}

test('Google Play: only test accounts get the product, and a reference that says nothing about them', async () => {
  const seen = async (name: string) => (await call(person(name), 'GET', '/api/me')).body.play;
  assert.deepEqual(await seen('player'), { product: PRODUCT, offer: true });
  assert.equal(await seen('stranger'), null);
  assert.equal((await call(person('stranger'), 'POST', '/api/payments/play/start')).status, 503);
  assert.equal((await call(null, 'POST', '/api/payments/play/start')).status, 401);
  assert.equal((await call(null, 'POST', '/api/payments/play', { token: 'x'.repeat(30) })).status, 401);
  const reference = await playStart('player');
  assert.match(reference, /^[\w-]{32}$/);
  assert.deepEqual(rows(`SELECT source,uid FROM payment_refs WHERE external_ref='${reference}'`), [{ source: 'google-play-test', uid: 'player' }]);
  assert.deepEqual(await ads(person('player')), FREE, 'opening the sheet buys nothing');
  try {
    await allow('player@example.test');
    assert.deepEqual(await seen('player'), { product: PRODUCT, offer: false }, "on the admin's list");
    assert.equal((await call(person('player'), 'POST', '/api/payments/play/start')).status, 409);
  } finally {
    await allow();
  }
});

test('Google Play: a purchase is kept once and acknowledged, its refund takes it back for good', async () => {
  const reference = await playStart('player'), token = play.sell(reference);
  const sent = await Promise.all([claim('player', token), claim('player', token)]);
  for (const r of sent) assert.deepEqual([r.status, r.body], [200, { state: 'purchased', yours: true }]);
  assert.deepEqual(await ads(person('player')), PAID);
  assert.ok(play.acknowledged.includes(token));
  const before = play.acknowledged.length;
  assert.equal((await claim('player', token)).status, 200);
  assert.equal(play.acknowledged.length, before, 'acknowledged only once');
  assert.deepEqual(playRows(reference), [{ source: 'google-play-test', uid: 'player', refunded_at: null }]);
  assert.equal((await call(person('player'), 'POST', '/api/payments/play/start')).status, 409, 'nothing more to buy');
  assert.equal((await call(person('player'), 'POST', '/api/payments/checkout')).status, 409, 'on the website neither');

  // Nobody sends anything: the server finds the refund at Google. The list has more than one page.
  play.voided.push({ purchaseToken: 'someone-elses-token-000000', voidedTimeMillis: '1796200000000' });
  play.refund(token);
  await becomes('player', REFUNDED);
  assert.deepEqual(playRows(reference), [{ source: 'google-play-test', uid: 'player', refunded_at: 1_796_200_000 }]);
  // The token once more, first as Google has it now, then as if its answer were out of date.
  assert.deepEqual((await claim('player', token)).body, { state: 'cancelled', yours: true });
  play.purchases.get(token).purchaseStateContext = { purchaseState: 'PURCHASED' };
  assert.equal((await claim('player', token)).status, 200);
  assert.deepEqual(await ads(person('player')), REFUNDED);
  assert.equal(rows(`SELECT 1 FROM purchase_events WHERE external_ref='${reference}'`).length, 2);

  // Bought again: a purchase of its own.
  assert.equal((await claim('player', play.sell(await playStart('player')))).status, 200);
  assert.deepEqual(await ads(person('player')), PAID);
});

test('Google Play: a refund heard of before its purchase still counts', async () => {
  const token = play.sell(await playStart('returned'));
  play.purchases.get(token).purchaseStateContext = { purchaseState: 'CANCELLED' };
  assert.deepEqual((await claim('returned', token)).body, { state: 'cancelled', yours: true });
  play.purchases.get(token).purchaseStateContext = { purchaseState: 'PURCHASED' };
  assert.equal((await claim('returned', token)).status, 200);
  assert.deepEqual(await ads(person('returned')), REFUNDED);

  // Refunded at Google before the server ever saw the token, whose answer is out of date.
  const late = play.sell(await playStart('latecomer'));
  play.refund(late);
  play.purchases.get(late).purchaseStateContext = { purchaseState: 'PURCHASED' };
  assert.equal((await claim('latecomer', late)).status, 200);
  await becomes('latecomer', REFUNDED);
});

test('Google Play: invented tokens, other products and real money buy nothing', async () => {
  const reference = await playStart('cheat');
  const before = written();
  for (const token of ['', 'short', '../../voidedpurchases?x=aaaaaaaa', 'a'.repeat(1001), 7, null]) assert.equal((await claim('cheat', token)).status, 400, String(token));
  assert.equal((await claim('cheat', 'invented-token-0123456789')).status, 403);
  const line = (productId: string) => [{ productId }];
  assert.equal((await claim('cheat', play.sell(reference, { productLineItem: line('coins') }))).status, 403);
  const real = play.sell(reference, { testPurchaseContext: undefined });
  assert.equal((await claim('cheat', real)).status, 403, 'live payments are off');
  assert.ok(!play.acknowledged.includes(real), 'so Google gives the money back');
  assert.equal((await claim('cheat', play.sell('nobody'))).status, 404);
  assert.equal((await claim('cheat', play.sell(await checkout('cheat')))).status, 404, 'a reference of the website');
  assert.equal((await claim('cheat', play.sell(reference, { obfuscatedExternalAccountId: undefined }))).status, 404);
  assert.deepEqual(written(), before);
  assert.deepEqual(await ads(person('cheat')), FREE);
});

test('Google Play: a pending payment grants nothing until it is paid', async () => {
  const token = play.sell(await playStart('waiter'), { purchaseStateContext: { purchaseState: 'PENDING' }, purchaseCompletionTime: undefined });
  assert.deepEqual((await claim('waiter', token)).body, { state: 'pending' });
  assert.deepEqual(await ads(person('waiter')), FREE);
  assert.ok(!play.acknowledged.includes(token));
  Object.assign(play.purchases.get(token), { purchaseStateContext: { purchaseState: 'PURCHASED' }, purchaseCompletionTime: '2026-12-01T10:00:00Z' });
  assert.equal((await claim('waiter', token)).status, 200);
  assert.deepEqual(await ads(person('waiter')), PAID);
});

test('Google Play: a purchase counts for the account that started it, whoever sends it', async () => {
  const token = play.sell(await playStart('owner'));
  assert.deepEqual((await claim('visitor', token)).body, { state: 'purchased', yours: false });
  assert.deepEqual(await ads(person('visitor')), FREE);
  assert.deepEqual(await ads(person('owner')), PAID);
});

test('Google Play: without an answer nothing is granted, and a failed acknowledgement is made up for', async () => {
  const token = play.sell(await playStart('twice'));
  try {
    play.failing = true;
    assert.equal((await claim('twice', token)).status, 502);
    assert.deepEqual(await ads(person('twice')), FREE);
    play.failing = false;
    play.failAcknowledge = true;
    assert.equal((await claim('twice', token)).status, 502);
    assert.deepEqual(await ads(person('twice')), PAID, 'it was paid all the same');
    play.failAcknowledge = false;
    assert.equal((await claim('twice', token)).status, 200);
    assert.ok(play.acknowledged.includes(token));
  } finally {
    play.failing = play.failAcknowledge = false;
  }
});

test("Google Play: the admin's list outlives a refund", async () => {
  const token = play.sell(await playStart('cheap'));
  assert.equal((await claim('cheap', token)).status, 200);
  try {
    await allow('cheap@example.test');
    play.refund(token);
    for (let i = 0; i < 50 && !rows(`SELECT 1 FROM purchases WHERE uid='cheap' AND refunded_at IS NOT NULL`).length; i++) await new Promise((r) => setTimeout(r, 100));
    assert.deepEqual(await ads(person('cheap')), LISTED);
  } finally {
    await allow();
  }
  assert.deepEqual(await ads(person('cheap')), REFUNDED);
});

test('Google Play: without its settings nothing is sold in the app', async () => {
  const cases: Record<string, string | undefined>[] = [
    { PLAY_PRODUCT: undefined }, { PLAY_CREDENTIALS: undefined }, { PLAY_CREDENTIALS: join(fixture, 'missing.json') },
    { PLAY_API: 'https://example.test' }, { PAYMENT_TESTERS: undefined },
  ];
  await Promise.all(cases.map(async (change) => {
    const off = await start({ ...play.env, PAYMENT_TESTERS: 'alice@example.test', ...change });
    try {
      const headers = { Authorization: `Bearer ${A}` };
      assert.equal((await (await fetch(`${off.url}/api/me`, { headers })).json()).play, null, JSON.stringify(change));
      assert.equal((await fetch(`${off.url}/api/payments/play/start`, { method: 'POST', headers })).status, 503, JSON.stringify(change));
      assert.deepEqual(written(off.dir), [[], []]);
    } finally {
      await stop(off.child, off.dir);
    }
  }));
});

test('file invitations enforce verified membership and roles across write paths', async () => {
  const owner = token('fileowner', 'fileowner@example.test');
  const scope = 'filetest';
  const path = '/api/spaces/' + scope;
  assert.equal((await call(owner, 'POST', '/api/spaces', {
    id: scope, name: 'Files', file_share: true, versions: { 1: {} },
  })).status, 200);
  assert.equal((await call(owner, 'PATCH', path, { modules: { notes: true } })).status, 403);
  for (const role of ['view', 'comment', 'edit']) {
    const email = role + '@example.test';
    const user = token(role, email);
    await call(user, 'PUT', '/api/me/docs/config', { data: { verifier: envelope() } });
    await call(user, 'PUT', '/api/profile', { public_key: key44 });
    const write = (coll: string) => call(user, 'POST', '/api/write', {
      writes: [{ scope, coll, id: role, sealed: envelope() }],
    });
    assert.equal((await call(owner, 'POST', path + '/invite', { email, role: 'admin' })).status, 400);
    assert.equal((await call(owner, 'POST', path + '/invite', { email, role })).status, 200);
    assert.equal((await call(owner, 'PUT', path + '/keys/' + role, { email, versions: { 1: {} } })).status, 403);
    assert.equal((await call(user, 'GET', '/api/sync')).body.scopes['s:' + scope], undefined);
    assert.equal((await write('docs')).status, 403);
    assert.equal((await call(token('fake', email, { email_verified: false }), 'POST', path + '/accept')).status, 403);
    assert.equal((await call(user, 'POST', path + '/accept', { role: 'edit' })).status, 200);
    assert.equal((await call(user, 'POST', path + '/invite', { email: 'other@example.test' })).status, 403);
    assert.equal((await call(user, 'PUT', path + '/keys/' + role, { email, versions: { 1: {} } })).status, 403);
    assert.equal((await call(owner, 'PUT', path + '/keys/' + role, { email, versions: { 1: {} } })).status, 200);
    assert.equal((await write('notes')).status, 403);
    assert.equal((await write('docs')).status, role === 'edit' ? 200 : 403);
    assert.equal((await write('comments')).status, role === 'view' ? 403 : 200);
    if (role === 'comment') assert.equal((await write('comments')).status, 403);
    assert.equal((await call(user, 'PUT', path + '/att/item/meta', { sealed: envelope() })).status, role === 'edit' ? 200 : 403);
    assert.equal((await call(user, 'POST', path + '/leave')).status, 200);
    assert.equal((await call(user, 'GET', path + '/att/item/meta')).status, 403);
    assert.equal((await write('docs')).status, 403);
  }
});

test('comments go where notes or plans are shared', async () => {
  const note = (scope: string) => call(B, 'POST', '/api/write', { writes: [{ scope, coll: 'comments', id: 'c1', sealed: envelope() }] });
  await sharedSpace('spTalk', { plans: true });
  assert.equal((await note('spTalk')).status, 200);
  await sharedSpace('spFood', { fridge: true });
  assert.equal((await note('spFood')).status, 403);
  assert.equal((await call(A, 'PATCH', '/api/spaces/spFood', { modules: { comments: true } })).status, 400, 'not a module of its own');
});
