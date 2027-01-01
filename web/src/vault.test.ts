// Records sealed by the Rust clients (rust/vault) open here. rust/vault/tests/formats.rs is the other direction.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { SyncCipher, unwrapSpaceKey, unwrapWithPassword } from './crypto.ts';

test('opens what Rust sealed', async () => {
  const f = JSON.parse(readFileSync(new URL('../../rust/vault/tests/from-rust.json', import.meta.url), 'utf8'));
  const cipher = await SyncCipher.fromRecoveryKey(f.key);
  assert.deepEqual(await cipher.open(f.sealed, f.path), f.record);
  assert.ok(await cipher.verify(f.verifier, f.path));
  assert.equal(await unwrapWithPassword(f.password_wrap, f), f.key);
  assert.equal(await unwrapSpaceKey(f.space_wrap, f.identity, f), f.space_key);
});
