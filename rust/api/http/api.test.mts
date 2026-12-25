// The API over HTTP, on a throwaway folder: cargo build -p reminote-api --example contract, then
// node --test rust/api/http/*.test.mts
import assert from 'node:assert/strict';
import { spawn, type ChildProcess } from 'node:child_process';
import { createSign, generateKeyPairSync } from 'node:crypto';
import { once } from 'node:events';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';

process.env.ADMIN_EMAILS = 'admin@example.test';

const PROJECT = 'test-project';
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

before(async () => {
  fixture = mkdtempSync(join(tmpdir(), 'reminote-'));
  writeFileSync(join(fixture, 'public.pem'), publicKey.export({ type: 'spki', format: 'pem' }));
  const binary = fileURLToPath(new URL('../../../target/debug/examples/contract', import.meta.url));
  const child = spawn(binary, [fixture], { stdio: ['ignore', 'pipe', 'inherit'] });
  server = child;
  base = await Promise.race([
    once(child.stdout, 'data').then(([line]) => String(line).trim()),
    once(child, 'exit').then(() => { throw new Error('the API exited'); }),
  ]);
  for (const t of [A, B, C]) {
    assert.equal((await call(t, 'PUT', '/api/me/docs/config', { data: { verifier: envelope() } })).status, 200);
  }
});
after(async () => {
  server.kill();
  await once(server, 'exit');
  rmSync(fixture, { recursive: true, force: true });
});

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

test('comments go where notes or plans are shared', async () => {
  const note = (scope: string) => call(B, 'POST', '/api/write', { writes: [{ scope, coll: 'comments', id: 'c1', sealed: envelope() }] });
  await sharedSpace('spTalk', { plans: true });
  assert.equal((await note('spTalk')).status, 200);
  await sharedSpace('spFood', { fridge: true });
  assert.equal((await note('spFood')).status, 403);
  assert.equal((await call(A, 'PATCH', '/api/spaces/spFood', { modules: { comments: true } })).status, 400, 'not a module of its own');
});
