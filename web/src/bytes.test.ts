// Interop of attachment chunks with what the earlier Flutter app wrote (sealBytes/openBytes).
// Usage: VEC_IN=dart.json VEC_OUT=web.json node --experimental-strip-types --test src/bytes.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { SyncCipher } from './crypto.ts';

const input = process.env.VEC_IN;
const key = 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8';

test('opens chunks sealed by the phone and seals chunks it can open', { skip: !input }, async () => {
  const v = JSON.parse(readFileSync(input!, 'utf8'));
  const c = await SyncCipher.fromRecoveryKey(key);
  const bytes = await c.openBytes(v.sealed, v.path);
  assert.equal(bytes.length, 700000);
  assert.ok(bytes.every((b, i) => b === i % 251));
  await assert.rejects(c.openBytes(v.sealed, v.path.replace('/0', '/1')));
  if (process.env.VEC_OUT) {
    const out = new Uint8Array(1234).map((_, i) => (i * 7) % 256);
    writeFileSync(process.env.VEC_OUT, JSON.stringify(await c.sealBytes(out, v.path)));
  }
});
