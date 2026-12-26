// Checks the trial ad slot, the offer and a test payment in the running site for a free, paid, refunded and
// listed account, what the apps' pages say about the same accounts, and writes ads-check.md next to this file. Uses the emulators, a throwaway database and a headless Chrome. From app/:
//   cargo build -p reminote-api
//   npx -y firebase-tools@13 emulators:exec --only auth,firestore --project demo-reminote "node web/dev/ads-check.mjs"
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { fakePolar, orderEvent, sign } from './polar.mjs';
import { account, API, device, dir, here, SITE, sleep, start, stop, until } from './site.mjs';

const polar = await fakePolar();
/** Opens a payment page the way the site does; returns the reference its payment carries. */
async function checkout(who) {
  const res = await fetch(`${API}/api/payments/checkout`, { method: 'POST', headers: { Authorization: `Bearer ${who.idToken}` } });
  if (!res.ok) throw new Error(`checkout: ${res.status}`);
  return polar.asked.at(-1).body.metadata.reference;
}
async function pay(type, reference) {
  const raw = orderEvent({ type, reference }), id = `${type}-${reference}`, at = Math.floor(Date.now() / 1000);
  const res = await fetch(`${API}/api/payments/events`, { method: 'POST', body: raw, headers: { 'webhook-id': id, 'webhook-timestamp': at, 'webhook-signature': sign(id, at, raw) } });
  if (!res.ok) throw new Error(`${type}: ${res.status}`);
}

/** Just enough of each app for the page to take itself for it. */
const APPS = {
  Masaüstü: `if (location.protocol !== 'about:') { const later = new Proxy(() => {}, { get: (_, k) => (k === 'then' ? undefined : later), apply: () => new Promise(() => {}) }); window.reminoteDesktop = new Proxy({ kind: 'main', platform: 'win32', island: undefined, widgets: undefined, stats: undefined, screenImage: undefined }, { get: (o, k) => (k in o ? o[k] : k.startsWith?.('on') ? () => () => {} : later) }); }`,
};
/** Everything on the page that could lead to a payment. */
const ways = (d) => d.page(`document.querySelectorAll('[data-offer], [data-act="buy"], #adSlot, a[href*="pay" i], a[href*="polar" i]').length`);

const lines = [];
let failed = 0;
const check = (what, ok, detail = '') => {
  if (!ok) failed++;
  lines.push(`| ${what} | ${ok ? 'geçti' : 'KALDI'} | ${detail} |`);
  console.log(ok ? 'ok  ' : 'FAIL', what, detail);
};

try {
  const stamp = Date.now(), at = (name) => `${name}-${stamp}@example.test`;
  await start({ ...polar.env, PAYMENT_TESTERS: ['buyer', 'paid', 'refunded'].map(at).join(',') });

  const [free, buyer, paid, refunded, listed] = await Promise.all(['free', 'buyer', 'paid', 'refunded', 'listed'].map((name) => account(name, at(name))));
  await pay('order.paid', await checkout(paid));
  const returned = await checkout(refunded);
  await pay('order.paid', returned);
  await pay('order.refunded', returned);
  {
    const db = new DatabaseSync(join(dir, 'reminote.db'));
    db.prepare("INSERT OR REPLACE INTO docs VALUES('app','ai_access',?)").run(JSON.stringify({ emails: [listed.email] }));
    db.close();
  }

  const devices = {};
  for (const [who, label, shown] of [[free, 'Ücretsiz', true], [paid, 'Ödemiş', false], [refunded, 'İade edilmiş', true], [listed, 'Listedeki', false]]) {
    const me = JSON.stringify(await who.ads());
    const first = (devices[who.name] = await device());
    await first.open();
    await first.signIn(who);
    const text = await first.slot();
    check(`${label} hesap: alan ${shown ? 'görünür' : 'görünmez'}`, !!text === shown && (await first.count()) === (shown ? 1 : 0), `\`${me}\` ${text ?? ''}`);
    if (!shown) check(`${label} hesap: açılırken de hiç görünmedi`, (await first.page('slotSeen.length')) === 0);
    const second = await device();
    await second.open();
    await second.signIn(who);
    await second.reload(who);
    check(`${label} hesap: ikinci oturum, yenilenince aynı`, !!(await second.slot()) === shown);
  }

  // The slot stays through screens and is not covered at the end of the page, wide or narrow.
  const d = devices.free;
  for (const [width, height] of [[1280, 800], [390, 844]]) {
    await d.cdp('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: width < 700 });
    for (const path of ['', 'notes', 'shopping']) {
      const seen = await d.page(`(async () => {
        location.hash = '#/${path}';
        await new Promise((r) => setTimeout(r, 700));
        scrollTo(0, document.documentElement.scrollHeight);
        await new Promise((r) => setTimeout(r, 300));
        const box = (e) => e.getBoundingClientRect(), a = box(document.querySelector('#adSlot'));
        const over = [...document.querySelectorAll('.app-fab, nav.nav, header.top')].filter((e) => getComputedStyle(e).display !== 'none')
          .filter((e) => { const b = box(e); return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom; }).map((e) => e.className);
        return { count: document.querySelectorAll('#adSlot').length, over, inside: a.left >= 0 && a.right <= innerWidth && a.top >= 0 && a.bottom <= innerHeight };
      })()`);
      check(`${width}px, #/${path}: tek alan, üstü örtülmüyor`, seen.count === 1 && !seen.over.length && seen.inside, seen.over.join(', '));
    }
  }
  await d.cdp('Emulation.clearDeviceMetricsOverride');

  // Free to paid in one tab.
  await d.page(`slotSeen.length = 0; window.confirm = () => true; document.querySelector('#logout').click()`);
  check('Çıkışa basılınca alan hemen kayboldu', await until('sign-out', async () => (await d.page(`!!document.querySelector('#login')`)) && true) && (await d.page('slotSeen.length')) === 0);
  await d.signIn(paid);
  check('Ücretsizden ödemişe geçiş: alan hiç görünmedi', (await d.count()) === 0 && (await d.page('slotSeen.length')) === 0);

  // The offer: who sees it and with what.
  const words = `[...document.querySelectorAll('.offer')].filter((e) => e.checkVisibility()).map((e) => e.innerText.replace(/\\s+/g, ' ')).join()`;
  const plain = await device();
  await plain.open();
  await plain.signIn(free);
  await plain.status();
  const closed = await plain.page(words);
  check('Denemeye alınmamış ücretsiz hesap: fiyat ve düğme yok', /Henüz satın alınamıyor/.test(closed) && !(await plain.page(`!!document.querySelector('[data-act="buy"]')`)), closed);
  for (const [who, label] of [[paid, 'Ödemiş'], [listed, 'Listedeki']]) {
    const one = devices[who.name];
    const { text } = await one.status();
    check(`${label} hesap: teklif yok`, (await one.page(words)) === '' && !(await one.page(`!!document.querySelector('.with-ads')`)), text);
  }

  // The whole way on the site, with the same account open in the desktop app's page and in a second browser.
  const site = await device(), second = await device(), desk = await device(APPS.Masaüstü);
  for (const one of [site, second, desk]) { await one.open(); await one.signIn(buyer); }
  const everywhere = async (label, state) => {
    for (const [where, one] of [['web', site], ['ikinci tarayıcı', second], ['masaüstü sayfası', desk]]) {
      await one.page(`document.dispatchEvent(new Event('visibilitychange'))`);
      await one.status();
      const seen = await until(state, async () => { const s = await one.status(); return s.state === state && s; }, 8000).catch(() => one.status());
      check(`${label}: ${where}`, seen.state === state, seen.text);
    }
  };
  await everywhere('Ödeme öncesi', 'free');
  check('Masaüstü sayfasında ödemeye giden yol yok', (await ways(desk)) === 0);
  const open = await site.page(words);
  check('Teklifte tek fiyat, abonelik değil, bütün cihazlar', /99,00/.test(open) && /Abonelik değildir/.test(open) && /bütün cihazlar/.test(open) && (await site.page(`document.querySelectorAll('[data-act="buy"]').length`)) === 1, open);
  await site.page(`document.querySelector('[data-act="buy"]').click()`);
  check('Düğme ödeme sayfasını açar', await until('the payment page', () => site.page(`location.href.startsWith('${polar.env.PAYMENT_API}/pay/')`)));
  const asked = polar.asked.at(-1).body;
  check('Ödeme sayfası hesaba dönecek adresi taşır', asked.success_url === `${SITE}/#/settings/paid`, asked.success_url);
  // Back before the provider's event: it says so, then turns by itself.
  await site.cdp('Page.navigate', { url: asked.success_url });
  const waiting = await until('the wait', () => site.page(`document.querySelector('#adStatus')?.textContent`));
  check('Dönüşte ödemenin işlendiği yazar', /işleniyor/.test(waiting), waiting);
  await pay('order.paid', asked.metadata.reference);
  check('Bildirim gelince kendiliğinden reklamsız', await until('ad-free', () => site.page(`document.querySelector('#adStatus').dataset.status === 'purchase'`)) && (await site.count()) === 0 && (await site.page(words)) === '');
  await everywhere('Ödeme sonrası', 'purchase');
  check('Tek satın alma kaydı', (() => { const db = new DatabaseSync(join(dir, 'reminote.db'), { readOnly: true }); const n = db.prepare('SELECT COUNT(*) n FROM purchases WHERE uid=?').get(buyer.uid).n; db.close(); return n; })() === 1);
  await pay('order.refunded', asked.metadata.reference);
  await everywhere('İade sonrası', 'refunded');
  check('İade sonrası web alanı geri geldi', (await site.count()) === 1);
} catch (e) {
  console.error(e);
  check('Denetim yarıda kaldı', false, String(e.message));
} finally {
  polar.close();
  await stop();
  writeFileSync(here('ads-check.md'), `# Deneme reklam alanı denetimi\n\n${new Date().toISOString()}, \`ads-check.mjs\` ile: Auth/Firestore emülatörü, geçici veritabanı, sahte ödeme imzalayıcı, başsız Chrome.\n\n| Denetim | Sonuç | Ayrıntı |\n| --- | --- | --- |\n${lines.join('\n')}\n`);
  process.exit(failed ? 1 : 0);
}
