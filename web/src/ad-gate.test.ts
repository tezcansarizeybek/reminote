import assert from 'node:assert/strict';
import test from 'node:test';
import { adGate, adStatus, type Ads } from './ad-gate.ts';

const FREE: Ads = { free: false, reason: null };
const PAID: Ads = { free: true, reason: 'purchase' };

function slot() {
  const seen = { on: false, paints: 0 };
  const gate = adGate((on) => { seen.on = on; seen.paints++; });
  return { gate, seen };
}

test('only accounts that are not ad-free see the slot', () => {
  const cases: [Ads, boolean][] = [
    [FREE, true],
    [{ free: false, reason: 'refunded' }, true],
    [PAID, false],
    [{ free: true, reason: 'admin' }, false],
  ];
  for (const [ads, shown] of cases) {
    const { gate, seen } = slot();
    gate.account('a');
    gate.known({ uid: 'a', ads });
    assert.equal(seen.on, shown, JSON.stringify(ads));
  }
});

test('the account screen names the state of the account itself, never of another one', () => {
  assert.equal(adStatus('a', { uid: 'a', ads: FREE }), 'free');
  assert.equal(adStatus('a', { uid: 'a', ads: { free: false, reason: 'refunded' } }), 'refunded');
  assert.equal(adStatus('a', { uid: 'a', ads: PAID }), 'purchase');
  assert.equal(adStatus('a', { uid: 'a', ads: { free: true, reason: 'admin' } }), 'admin');
  // Not known is said as such: neither ad-free nor not.
  for (const known of [null, { uid: 'a' }, { uid: 'b', ads: PAID }]) assert.equal(adStatus('a', known), 'unknown');
  assert.equal(adStatus(null, { uid: 'a', ads: PAID }), 'unknown');
});

test('the slot stays away while the state is loading or unknown', () => {
  const { gate, seen } = slot();
  gate.known({ uid: 'a', ads: FREE });
  assert.equal(seen.on, false, 'nobody is signed in');
  gate.account('a');
  assert.equal(seen.on, false, 'loading');
  gate.known(null);
  assert.equal(seen.on, false, 'offline');
  gate.known({ uid: 'a' });
  assert.equal(seen.on, false, 'an older server');
  gate.known({ uid: 'a', ads: FREE });
  assert.equal(seen.on, true);
  gate.known(null);
  assert.equal(seen.on, false, 'no longer known');
});

test('from a free account to a paid one, the slot goes before the new account is known', () => {
  const { gate, seen } = slot();
  gate.account('free');
  gate.known({ uid: 'free', ads: FREE });
  assert.equal(seen.on, true);
  gate.account('paid');
  assert.equal(seen.on, false, 'gone at once');
  gate.known({ uid: 'free', ads: FREE });
  assert.equal(seen.on, false, 'a late answer about the previous account');
  gate.known({ uid: 'paid', ads: PAID });
  assert.equal(seen.on, false);
  assert.equal(seen.paints, 2, 'shown once, hidden once');
});
