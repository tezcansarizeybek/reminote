// Buys and refunds once on the site and reads the same account in the real desktop and Android apps, next to a
// free account and one the admin added. Then buys once in the Android app: first with the real Google Play, which
// has nothing to sell on an emulator, then with its answers put in place of the purchase sheet. Payments are the
// stand-ins of polar.mjs and play.mjs, so a real test purchase is still to be made. From app/ (in web/ for vite):
//   VITE_SITE_URL=http://127.0.0.1:8787 REMINOTE_NO_GZIP=1 npx vite build --mode emulator
//   cargo build -p reminote-api
//   TAURI_CONFIG='{"identifier":"dev.reminote.smoke"}' REMINOTE_SITE=http://127.0.0.1:8787 cargo build -p reminote-desktop
//   (cd web && npx cap sync android && cd android && ./gradlew assembleDebug)   with an emulator running
//   REMINOTE_PORT=8787 npx -y firebase-tools@13 emulators:exec --only auth,firestore --project demo-reminote "node web/dev/apps-check.mjs desktop android"
// Build the web app and `cap sync` again afterwards: these builds only know this computer.
import { execFileSync, spawn } from 'node:child_process';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { fakePlay } from './play.mjs';
import { fakePolar, orderEvent, sign } from './polar.mjs';
import { account, API, device, dir, drive, here, sleep, SITE, start, stop, until } from './site.mjs';

const which = process.argv.slice(2), polar = await fakePolar(), play = await fakePlay(), PACKAGE = 'dev.reminote.life_os';
let failed = 0, desktopApp;
const check = (what, ok, detail = '') => { if (!ok) failed++; console.log(ok ? 'ok  ' : 'FAIL', what, detail); };

/** The page an app shows, through its debugging port. */
async function attach(port, wanted) {
  const target = await until(`the page on ${port}`, async () => (await (await fetch(`http://localhost:${port}/json`)).json()).find((t) => t.type === 'page' && wanted(t.url)), 60_000);
  const socket = new WebSocket(target.webSocketDebuggerUrl), waiting = new Map();
  await new Promise((ok, no) => { socket.onopen = ok; socket.onerror = no; });
  let n = 0;
  socket.onmessage = ({ data }) => { const m = JSON.parse(data); waiting.get(m.id)?.(m); waiting.delete(m.id); };
  // An app that went away or hangs must fail the check, not stop it.
  socket.onclose = () => { for (const answer of waiting.values()) answer({ error: { message: `the app on ${port} went away` } }); waiting.clear(); };
  return drive((method, params = {}) => new Promise((ok, no) => {
    if (socket.readyState !== WebSocket.OPEN) return no(new Error(`the app on ${port} went away`));
    const id = ++n, timer = setTimeout(() => { waiting.delete(id); no(new Error(`no answer from the app on ${port}: ${params.expression ?? method}`)); }, 60_000);
    waiting.set(id, (m) => { clearTimeout(timer); m.error ? no(new Error(m.error.message)) : ok(m.result); });
    socket.send(JSON.stringify({ id, method, params }));
  }));
}

const open = {
  async desktop() {
    desktopApp = spawn(here(`../../target/debug/reminote-desktop${process.platform === 'win32' ? '.exe' : ''}`), [], { stdio: 'ignore', cwd: dir, env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9377' } });
    return attach(9377, (url) => /^(http:\/\/tauri\.localhost|tauri:\/\/localhost)/.test(url) && !url.includes('window='));
  },
  async android() {
    const adb = (...args) => execFileSync(process.env.ADB ?? 'adb', args, { encoding: 'utf8' }).trim();
    for (const port of [8787, 9099]) adb('reverse', `tcp:${port}`, `tcp:${port}`);
    adb('install', '-r', here('../android/app/build/outputs/apk/debug/app-debug.apk'));
    adb('shell', 'pm', 'clear', PACKAGE);
    adb('shell', 'am', 'start', '-n', `${PACKAGE}/.MainActivity`);
    const pid = await until('the Android app', () => adb('shell', 'pidof', PACKAGE), 60_000);
    adb('forward', 'tcp:9378', `localabstract:webview_devtools_remote_${pid}`);
    return attach(9378, (url) => url.startsWith('https://localhost'));
  },
};

async function pay(type, reference) {
  const raw = orderEvent({ type, reference }), id = `${type}-${reference}`, at = Math.floor(Date.now() / 1000);
  const res = await fetch(`${API}/api/payments/events`, { method: 'POST', body: raw, headers: { 'webhook-id': id, 'webhook-timestamp': at, 'webhook-signature': sign(id, at, raw) } });
  if (!res.ok) throw new Error(`${type}: ${res.status}`);
}
async function signOut(page) {
  await until('the app', () => page.page(`!!document.querySelector('#login, #logout, #out')`), 60_000);
  if (await page.page(`!!document.querySelector('#login')`)) return;
  await page.page(`window.confirm = () => true; document.querySelector('#logout, #out').click()`);
  await until('sign-out', () => page.page(`!!document.querySelector('#login')`));
}
/** Ways to our own payment page; none may be in an app. */
const links = `document.querySelectorAll('[data-offer], .offer-link, #adSlot, a[href*="polar" i], a[href*="checkout" i]').length`;
const ways = `document.querySelectorAll('[data-offer], .offer, .offer-link, [data-act="buy"], #adSlot, a[href*="polar" i], a[href*="checkout" i]').length`;

try {
  const stamp = Date.now(), at = (name) => `${name}-${stamp}@example.test`;
  await start({ ...polar.env, ...play.env, PAYMENT_TESTERS: `${at('buyer')},${at('player')}` });
  const [free, buyer, listed, player] = await Promise.all(['free', 'buyer', 'listed', 'player'].map((name) => account(name, at(name))));
  {
    const db = new DatabaseSync(join(dir, 'reminote.db'));
    db.prepare("INSERT OR REPLACE INTO docs VALUES('app','ai_access',?)").run(JSON.stringify({ emails: [listed.email] }));
    db.close();
  }
  const site = await device();
  await site.open();
  await site.signIn(buyer);
  const apps = [];
  for (const name of which) {
    const app = await open[name]();
    apps.push([name, app]);
    await signOut(app);
    check(`${name}: it is the app`, await app.page(name === 'android' ? `document.documentElement.classList.contains('native')` : `document.documentElement.classList.contains('desktop-main')`));
    for (const [who, state] of [[free, 'free'], [listed, 'admin'], [buyer, 'free']]) {
      await signOut(app);
      await app.signIn(who);
      // Signing out happens in the settings, so that is where the next account arrives.
      await app.page(`location.hash = '#/'`);
      await sleep(500);
      check(`${name}, ${who.name}: home has no way to a payment`, (await app.page(ways)) === 0);
      const seen = await app.status();
      check(`${name}, ${who.name}: ${state}`, seen.state === state, seen.text);
      // Only the test account is offered anything, and only in the Android app by Google Play.
      const sells = name === 'android' && who === buyer;
      check(`${name}, ${who.name}: settings have ${sells ? 'only the Google Play offer' : 'no way to a payment'}`, (await app.page(links)) === 0 && (await app.page(`document.querySelectorAll('.offer').length`)) === (sells ? 1 : 0));
    }
  }
  const everywhere = async (what, state) => {
    for (const [name, app] of apps) {
      await app.page(`location.hash = '#/'`);
      await sleep(500);
      const seen = await until(state, async () => { const s = await app.status(); return s.state === state && s; }, 10_000).catch(() => app.status());
      check(`${name}, ${what}: ${state}`, seen.state === state, seen.text);
      check(`${name}, ${what}: no way to a payment`, (await app.page(links)) === 0);
    }
  };
  await site.status();
  await site.page(`document.querySelector('[data-act="buy"]').click()`);
  await until('the payment page', () => site.page(`location.href.startsWith('${polar.env.PAYMENT_API}')`));
  const { reference } = polar.asked.at(-1).body.metadata;
  await pay('order.paid', reference);
  await everywhere('bought on the site', 'purchase');
  await pay('order.refunded', reference);
  await everywhere('refunded', 'refunded');
  await pay('order.paid', reference);
  await everywhere('the purchase sent again', 'refunded');
  check('one payment page was opened', polar.asked.length === 1);

  const phone = apps.find(([name]) => name === 'android')?.[1];
  if (phone) {
    const words = `document.querySelector('.offer')?.innerText.replace(/\\s+/g, ' ') ?? ''`;
    const button = `document.querySelector('.offer [data-act="buy"]')`;
    await signOut(phone);
    await phone.signIn(player);
    check('android, Google Play: before the purchase', (await phone.status()).state === 'free');
    // The real library in the real app. The emulator is not signed in, so it has to say so and offer no button.
    const none = await until('the answer of Google Play', async () => !(await phone.page(`!!${button}`)) && phone.page(words), 60_000);
    check('android, Google Play: not signed in, no button', /Google Play/.test(none), none);
    const real = await phone.page(`Capacitor.nativePromise('PlayBilling', 'price', { product: 'remove_ads' }).then((r) => 'price ' + r.price, (e) => 'refused ' + e.code + ' ' + e.message)`);
    check('android, Google Play: the real library answered', /^refused .*(Google Play|No such product)/.test(real), real);

    // From here on the sheet is a stand-in, the rest is the app and the server.
    await phone.page(`(() => {
      window.sheet = { asked: [], next: 'cancelled', owned: [] };
      const real = Capacitor.nativePromise;
      Capacitor.nativePromise = (plugin, method, options) => {
        if (plugin !== 'PlayBilling') return real.call(Capacitor, plugin, method, options);
        sheet.asked.push({ method, ...options });
        if (method === 'price') return Promise.resolve({ price: '₺99,00' });
        if (method === 'owned') return Promise.resolve({ state: 'owned', purchases: sheet.owned });
        return new Promise((ok) => { sheet.answer = ok; });
      };
    })()`);
    const asked = () => phone.page(`sheet.asked.filter((a) => a.method === 'buy')`);
    const press = async (n) => {
      await until('the button', () => phone.page(`!!${button} && !${button}.disabled`));
      await phone.page(`${button}.click()`);
      return (await until('the sheet', async () => { const all = await asked(); return all.length === n && all; }))[n - 1];
    };
    const reopen = async () => { await phone.page(`location.hash = '#/'`); await sleep(500); return phone.status(); };
    await reopen();
    await until('the price', () => phone.page(`/99,00/.test(${words})`));
    const offer = await phone.page(words);
    check('android, Google Play: one offer with the price of Google Play', (await phone.page(`document.querySelectorAll('[data-act="buy"]').length`)) === 1 && (await phone.page(links)) === 0, offer);
    await press(1);
    await phone.page(`sheet.answer({ state: 'cancelled', purchases: [] })`);
    check('android, Google Play: cancelled, nothing bought', (await reopen()).state === 'free');
    const { reference, product } = await press(2);
    const token = play.sell(reference);
    check('android, Google Play: the sheet gets the product and a reference', product === 'remove_ads' && /^[\w-]{32}$/.test(reference));
    await phone.page(`sheet.answer({ state: 'bought', purchases: [{ token: '${token}', paid: true, acknowledged: false }] })`);
    check('android, Google Play: ad-free after the purchase', await until('ad-free', () => phone.page(`document.querySelector('#adStatus').dataset.status === 'purchase'`)).catch(() => false));
    check('android, Google Play: acknowledged once, offer gone', play.acknowledged.length === 1 && (await phone.page(ways)) === 0);
    await site.page(`window.confirm = () => true; location.href = '${SITE}'`);
    await signOut(site);
    await site.signIn(player);
    check('site: the same account is ad-free without buying again', (await site.status()).state === 'purchase');
    const desk = apps.find(([name]) => name === 'desktop')?.[1];
    if (desk) {
      await signOut(desk);
      await desk.signIn(player);
      check('desktop: the same account is ad-free without buying again', (await desk.status()).state === 'purchase');
    }
    play.refund(token);
    for (const [name, page] of [['android', phone], ['site', site], ...(desk ? [['desktop', desk]] : [])]) {
      const seen = await until('refunded', async () => { await page.page(`location.hash = '#/'`); await sleep(500); const s = await page.status(); return s.state === 'refunded' && s; }, 15_000).catch(() => page.status());
      check(`${name}, refunded at Google Play: not ad-free`, seen.state === 'refunded', seen.text);
    }
    // Paid while the app could not hear of it: found on the next return.
    const missed = play.sell((await press(3)).reference);
    await phone.page(`sheet.answer({ state: 'cancelled', purchases: [] }); sheet.owned = [{ token: '${missed}', paid: true, acknowledged: false }]; document.dispatchEvent(new Event('visibilitychange'))`);
    check('android, Google Play: a missed purchase is made up for', await until('ad-free', () => phone.page(`document.querySelector('#adStatus').dataset.status === 'purchase'`)).catch(() => false));
  }
} catch (e) {
  console.error(e);
  failed++;
} finally {
  desktopApp?.kill();
  polar.close();
  play.close();
  await stop();
  console.log(failed ? `${failed} failed` : 'apps check passed');
  process.exit(failed ? 1 : 0);
}
