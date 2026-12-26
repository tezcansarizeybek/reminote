// A stand-in for Polar's sandbox: opens payment pages and signs events the way Polar's documentation says
// (Standard Webhooks). Written apart from the server's own check, so the two test each other.
import { createHmac, randomUUID } from 'node:crypto';
import { once } from 'node:events';
import { createServer } from 'node:http';

export const SECRET = `whsec_${Buffer.from('a test secret of 32 bytes length').toString('base64')}`;
export const PRICE = { amount: 9900, currency: 'try' };

export const sign = (id, at, raw, key = Buffer.from(SECRET.slice(6), 'base64')) =>
  `v1,${createHmac('sha256', key).update(`${id}.${at}.${raw}`).digest('base64')}`;

/** An order event as Polar words it. */
export const orderEvent = ({ type, reference, at = 1_700_000_000, status = type === 'order.refunded' ? 'refunded' : 'paid' }) =>
  JSON.stringify({ type, timestamp: new Date(at * 1000).toISOString().replace('Z', '000Z'), api_version: '2026-10', data: { id: randomUUID(), status, paid: true, metadata: reference === undefined ? {} : { reference } } });

/** `asked` keeps what the server sent; `answer` may change what it gets back. */
export async function fakePolar() {
  const asked = [];
  const fake = { asked, answer: (page) => page, failing: false, env: {}, close: () => server.close() };
  const server = createServer(async (req, res) => {
    let text = '';
    for await (const part of req) text += part;
    if (req.method !== 'POST') return res.end('<h1>Payment page</h1>');
    const body = JSON.parse(text);
    asked.push({ path: req.url, auth: req.headers.authorization, body });
    const [price] = body.prices[body.products[0]];
    res.writeHead(fake.failing ? 500 : 201, { 'content-type': 'application/json' });
    res.end(JSON.stringify(fake.answer({ id: randomUUID(), status: 'open', url: `${fake.env.PAYMENT_API}/pay/${asked.length}`, amount: price.price_amount, currency: price.price_currency })));
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  fake.env = {
    PAYMENT_API: `http://127.0.0.1:${server.address().port}`, PAYMENT_TOKEN: 'polar_oat_test', PAYMENT_PRODUCT: 'product-1',
    PAYMENT_PRICE: `${PRICE.amount} ${PRICE.currency}`, PAYMENT_WEBHOOK_SECRET: SECRET,
  };
  return fake;
}
