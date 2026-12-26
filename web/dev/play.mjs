// A stand-in for the Google Play Developer API: hands out access tokens and answers about purchases the way
// Google's documentation says (purchases.productsv2, products.acknowledge, voidedpurchases). It is not Google Play:
// nothing here shows that a real test purchase works.
import { createVerify, generateKeyPairSync, randomBytes } from 'node:crypto';
import { once } from 'node:events';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export const PRODUCT = 'remove_ads';
const BASE = '/androidpublisher/v3/applications/dev.reminote.life_os/purchases/';

export async function fakePlay() {
  const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
  const dir = mkdtempSync(join(tmpdir(), 'reminote-play-')), access = randomBytes(12).toString('hex');
  const purchases = new Map(), voided = [];
  const fake = {
    purchases, voided, env: {}, acknowledged: [], failing: false, failAcknowledge: false, pageSize: 1,
    /** A purchase as Google Play would keep it; returns its token. */
    sell(reference, change = {}) {
      const token = `${randomBytes(12).toString('hex')}.AO-J1O_${randomBytes(12).toString('hex')}`;
      purchases.set(token, {
        kind: 'androidpublisher#productPurchaseV2', orderId: 'GPA.0000-0000-0000-00000', regionCode: 'TR',
        productLineItem: [{ productId: PRODUCT, productOfferDetails: { quantity: 1, refundableQuantity: 1 } }],
        purchaseStateContext: { purchaseState: 'PURCHASED' }, testPurchaseContext: { fopType: 'TEST' },
        purchaseCompletionTime: '2026-12-01T10:00:00.123Z', acknowledgementState: 'ACKNOWLEDGEMENT_STATE_PENDING',
        obfuscatedExternalAccountId: reference, ...change,
      });
      return token;
    },
    refund(token, at = 1_796_200_000) {
      purchases.get(token).purchaseStateContext = { purchaseState: 'CANCELLED' };
      voided.push({ kind: 'androidpublisher#voidedPurchase', purchaseToken: token, voidedTimeMillis: String(at * 1000), voidedReason: 1, voidedSource: 1 });
    },
    close: () => { server.close(); rmSync(dir, { recursive: true, force: true }); },
  };
  const server = createServer(async (req, res) => {
    let text = '';
    for await (const part of req) text += part;
    const say = (status, body = {}) => { res.writeHead(status, { 'content-type': 'application/json' }); res.end(JSON.stringify(body)); };
    const url = new URL(req.url, fake.env.PLAY_API);
    if (url.pathname === '/token') {
      const [head, body, signature] = new URLSearchParams(text).get('assertion').split('.');
      const claims = JSON.parse(Buffer.from(body, 'base64url'));
      const genuine = createVerify('RSA-SHA256').update(`${head}.${body}`).verify(publicKey, signature, 'base64url')
        && claims.iss === 'play@test' && claims.aud === `${fake.env.PLAY_API}/token` && claims.scope === 'https://www.googleapis.com/auth/androidpublisher';
      return genuine ? say(200, { access_token: access, expires_in: 3600 }) : say(401);
    }
    if (req.headers.authorization !== `Bearer ${access}`) return say(401);
    if (fake.failing) return say(503);
    if (!url.pathname.startsWith(BASE)) return say(404);
    const path = url.pathname.slice(BASE.length);
    if (path === 'voidedpurchases' && req.method === 'GET') {
      const from = Number(url.searchParams.get('token') ?? 0), next = from + fake.pageSize;
      return say(200, { voidedPurchases: voided.slice(from, next), ...(next < voided.length ? { tokenPagination: { nextPageToken: String(next) } } : {}) });
    }
    const asked = /^productsv2\/tokens\/([^/:]+)$/.exec(path)?.[1];
    if (asked && req.method === 'GET') return purchases.has(asked) ? say(200, purchases.get(asked)) : say(404);
    const [, product, token] = /^products\/([^/]+)\/tokens\/([^/:]+):acknowledge$/.exec(path) ?? [];
    if (token && req.method === 'POST' && decodeURIComponent(product) === PRODUCT && purchases.has(token)) {
      if (fake.failAcknowledge) return say(503);
      purchases.get(token).acknowledgementState = 'ACKNOWLEDGEMENT_STATE_ACKNOWLEDGED';
      fake.acknowledged.push(token);
      return say(200);
    }
    say(404);
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  writeFileSync(join(dir, 'play.json'), JSON.stringify({ client_email: 'play@test', private_key: privateKey.export({ type: 'pkcs8', format: 'pem' }) }));
  fake.env = { PLAY_API: `http://127.0.0.1:${server.address().port}`, PLAY_CREDENTIALS: join(dir, 'play.json'), PLAY_PRODUCT: PRODUCT };
  return fake;
}
