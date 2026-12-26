// Space key wrapping, and interop with what the earlier Flutter app wrote.
// Usage for interop: VEC_IN=dart.json VEC_OUT=web.json npm test
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { generateIdentity, generateRecoveryKey, unwrapSpaceKey, wrapSpaceKey } from './crypto.ts';

const ctx = { space: 's1', uid: 'u2', version: 1 };

test('a wrapped space key opens only for its member, space and version', async () => {
  const alice = await generateIdentity();
  const bob = await generateIdentity();
  const key = generateRecoveryKey();
  const wrap = await wrapSpaceKey(key, alice.public, ctx);
  assert.equal(await unwrapSpaceKey(wrap, alice, ctx), key);
  assert.equal(await unwrapSpaceKey(wrap, bob, ctx), null);
  assert.equal(await unwrapSpaceKey(wrap, alice, { ...ctx, version: 2 }), null);
  assert.equal(await unwrapSpaceKey(wrap, alice, { ...ctx, uid: 'u3' }), null);
});

const input = process.env.SPACE_VEC_IN;

test('opens space keys wrapped by the phone', { skip: !input }, async () => {
  const v = JSON.parse(readFileSync(input!, 'utf8'));
  assert.equal(await unwrapSpaceKey(v.wrap, v.identity, ctx), v.key);
  if (process.env.SPACE_VEC_OUT) {
    writeFileSync(process.env.SPACE_VEC_OUT, JSON.stringify({ wrap: await wrapSpaceKey(v.key, v.identity.public, ctx) }));
  }
});
