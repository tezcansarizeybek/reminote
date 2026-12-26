// What the checks in this folder share: the API with a throwaway database, the site, accounts of the
// Auth emulator and a headless Chrome. CHROME names another browser.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const PORT = process.env.REMINOTE_PORT ?? '8790';
export const API = `http://127.0.0.1:${PORT}`, SITE = 'http://127.0.0.1:5175';
const AUTH = 'http://127.0.0.1:9099/identitytoolkit.googleapis.com/v1';
const PASSWORD = 'ads-check-1';
const chrome = process.env.CHROME ?? ['C:/Program Files/Google/Chrome/Application/chrome.exe', '/usr/bin/google-chrome', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'].find(existsSync);
export const dir = mkdtempSync(join(tmpdir(), 'reminote-ads-'));
const children = [];
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const until = async (what, fn, ms = 30_000) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) {
    const value = await Promise.resolve().then(fn).catch(() => null);
    if (value) return value;
  }
  throw new Error(`timed out: ${what}`);
};
const run = (file, args, env = {}, cwd) => {
  const child = spawn(file, args, { stdio: ['ignore', 'ignore', 'inherit'], cwd, env: { ...process.env, ...env } });
  children.push(child);
  return child;
};
const json = async (url, body, token, method = 'POST') => {
  const res = await fetch(url, { method, headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) }, body: body && JSON.stringify(body) });
  if (!res.ok) throw new Error(`${url}: ${res.status} ${await res.text()}`);
  return res.json();
};

/** A verified account of the Auth emulator. */
export async function account(name, email = `${name}-${Date.now()}@example.test`) {
  const { localId } = await json(`${AUTH}/accounts:signUp?key=demo-key`, { email, password: PASSWORD, returnSecureToken: true });
  await json(`${AUTH}/projects/demo-reminote/accounts:update`, { localId, emailVerified: true }, 'owner');
  const { idToken } = await json(`${AUTH}/accounts:signInWithPassword?key=demo-key`, { email, password: PASSWORD, returnSecureToken: true });
  return { name, email, uid: localId, idToken, ads: async () => (await json(`${API}/api/me`, undefined, idToken, 'GET')).ads };
}

let send;
async function browser() {
  run(chrome, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${join(dir, 'chrome')}`, '--no-first-run', 'about:blank']);
  const [port, path] = (await until('Chrome', () => readFileSync(join(dir, 'chrome', 'DevToolsActivePort'), 'utf8'))).split('\n');
  const socket = new WebSocket(`ws://127.0.0.1:${port}${path}`);
  await new Promise((ok, no) => { socket.onopen = ok; socket.onerror = no; });
  const waiting = new Map();
  let n = 0;
  socket.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    waiting.get(m.id)?.(m);
    waiting.delete(m.id);
  };
  send = (method, params = {}, sessionId) => new Promise((ok, no) => {
    waiting.set(++n, (m) => (m.error ? no(new Error(`${method}: ${m.error.message}`)) : ok(m.result)));
    socket.send(JSON.stringify({ id: n, method, params, sessionId }));
  });
}
/** A browser profile of its own, like another device. `before` runs ahead of the page, e.g. to pass for an app. */
export async function device(before = '') {
  const { browserContextId } = await send('Target.createBrowserContext');
  const { targetId } = await send('Target.createTarget', { url: 'about:blank', browserContextId });
  const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
  const cdp = (method, params) => send(method, params, sessionId);
  await cdp('Page.enable');
  // Notes any moment the slot is there, with the account named in the menu.
  await cdp('Page.addScriptToEvaluateOnNewDocument', { source: `${before};window.slotSeen = [];
    new MutationObserver(() => { if (document.getElementById('adSlot')) slotSeen.push(document.querySelector('.who')?.textContent ?? '?'); })
      .observe(document, { childList: true, subtree: true });` });
  return drive(cdp);
}
/** What the checks do with an open page, in this browser or inside an app. */
export function drive(cdp) {
  const page = async (expression) => {
    const { result, exceptionDetails } = await cdp('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  const shell = (who) => until(`${who.name} opens`, () => page(`document.querySelector('.who')?.textContent === ${JSON.stringify(who.email)} && !!document.querySelector('#view > *')`));
  return {
    page, cdp,
    async open() { await cdp('Page.navigate', { url: SITE }); await until('sign-in form', () => page(`!!document.querySelector('#login')`), 60_000); },
    async signIn(who) {
      await until('sign-in form', () => page(`!!document.querySelector('#login')`));
      await page(`(() => { const f = document.querySelector('#login'); f.email.value = ${JSON.stringify(who.email)}; f.password.value = ${JSON.stringify(PASSWORD)}; f.requestSubmit(); })()`);
      await shell(who);
      await sleep(1000);
    },
    async reload(who) { await cdp('Page.reload'); await sleep(500); await shell(who); await sleep(1000); },
    slot: () => page(`document.querySelectorAll('#adSlot').length ? document.querySelector('#adSlot').innerText.replace(/\\s+/g, ' ') : null`),
    /** What the account screen says about ads: the state and its words. */
    async status() {
      await page(`location.hash = '#/settings'`);
      return until('the ad status', () => page(`(() => { const s = document.querySelector('#adStatus'); return s && { state: s.dataset.status, text: s.textContent }; })()`));
    },
    count: () => page(`document.querySelectorAll('#adSlot').length`),
  };
}

/** Starts everything; `env` is added to the API's. */
export async function start(env = {}) {
  run(here(`../../target/debug/reminote-api${process.platform === 'win32' ? '.exe' : ''}`), [], { AUTH_EMULATOR: '1', FIREBASE_PROJECT: 'demo-reminote', FIRESTORE_URL: 'http://127.0.0.1:8080', REMINOTE_DATA: dir, PORT, ADMIN_EMAILS: '', FCM_CREDENTIALS: undefined, ...env });
  await until('the API', () => fetch(`${API}/api/health`).then((r) => r.ok));
  run(process.execPath, [here('../node_modules/vite/bin/vite.js'), '--mode', 'emulator', '--host', '127.0.0.1', '--port', '5175', '--strictPort'], { REMINOTE_API: API }, here('..'));
  await until('the site', () => fetch(SITE).then((r) => r.ok));
  await browser();
}

/** Ends everything and takes the throwaway data away. */
export async function stop() {
  if (send) await send('Browser.close').catch(() => {});
  for (const child of children) if (child.exitCode === null) { child.kill(); await Promise.race([once(child, 'exit'), sleep(5000)]); }
  await sleep(500);
  try { rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch (e) { console.warn('left behind:', dir, e.message); }
}
