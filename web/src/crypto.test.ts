// Interop check against vectors from the earlier Flutter app.
// Usage: VEC_IN=dart.json VEC_OUT=js.json npm test
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { SyncCipher, unwrapWithPassword, wrapWithPassword } from './crypto.ts';

const input = process.env.VEC_IN;

test('opens records and key wraps written by the phone', { skip: !input }, async () => {
  const v = JSON.parse(readFileSync(input!, 'utf8'));
  const c = await SyncCipher.fromRecoveryKey(v.key);
  const opened = await c.open<{ document: { title: string } }>(v.sealed, v.path);
  assert.equal(opened.document.title, 'Merhaba ğüş');
  await assert.rejects(c.open(v.sealed, 'users/u1/notes/other'));
  assert.equal(await unwrapWithPassword(v.wrap, { email: 'a@b.com', password: 'secret1', uid: 'u1' }), v.key);
  assert.equal(await unwrapWithPassword(v.wrap, { email: 'a@b.com', password: 'wrong', uid: 'u1' }), null);
  if (process.env.VEC_OUT) {
    const sealed = await c.seal({ deleted: false, document: { title: 'Webden ğüş', id: 'abc' } }, v.path);
    const wrap = await wrapWithPassword(v.key, { email: 'a@b.com', password: 'secret1', uid: 'u1' });
    writeFileSync(process.env.VEC_OUT, JSON.stringify({ sealed, wrap }));
  }
});
