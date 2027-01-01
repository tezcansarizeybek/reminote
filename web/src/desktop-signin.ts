// Opened in the system browser by the desktop app (rust/desktop/src/google.rs). Asks Google, then
// posts the answer to the address the app listens on, on this computer only. The client in Rust opens it from
// the site itself (rust/app/src/platform/web.rs) and is told in the window that opened this one.
import './style.css';
import { initializeApp } from 'firebase/app';
import { browserPopupRedirectResolver, connectAuthEmulator, GoogleAuthProvider, inMemoryPersistence, initializeAuth, signInWithPopup, signOut } from 'firebase/auth';

const SCOPES = ['https://www.googleapis.com/auth/contacts.readonly', 'https://www.googleapis.com/auth/calendar.readonly'];
type TokenClient = { requestAccessToken(): void };
declare const google: { accounts: { oauth2: { initTokenClient(o: {
  client_id: string; scope: string; callback: (r: { access_token?: string; error?: string }) => void; error_callback: (e: { type: string }) => void;
}): TokenClient } } };

const tr = navigator.language.toLowerCase().startsWith('tr');
const wanted = new URLSearchParams(location.hash.slice(1));
const port = Number(wanted.get('port'));
const state = wanted.get('state') ?? '';
const scopes = (wanted.get('scopes') ?? '').split(' ').filter(Boolean);
history.replaceState(null, '', location.pathname);
const opener = wanted.get('port') === 'opener' ? (window.opener as Window | null) : null;
const valid = (!!opener || Number.isInteger(port) && port > 1023 && port < 65536) && /^[0-9a-f]{48}$/.test(state) && scopes.every((s) => SCOPES.includes(s));

document.documentElement.lang = tr ? 'tr' : 'en';
const purpose = scopes.length
  ? tr ? 'Masaüstü uygulamasının Google’dan yalnızca okuma izni almasını istiyorsun.' : 'The desktop app is asking to read from your Google account.'
  : tr ? 'Bu bilgisayardaki Reminote uygulamasında oturum açılacak.' : 'This signs you in to the Reminote app on this computer.';
document.querySelector('#app')!.innerHTML = `<div class="center"><div class="panel">
  <img class="logo" src="/icon.png" alt=""><h1>Reminote</h1>
  <p>${valid ? purpose : tr ? 'Bu sayfa Reminote masaüstü uygulamasından açılır.' : 'This page is opened by the Reminote desktop app.'}</p>
  <div class="error" id="err" role="alert"></div>
  ${valid ? `<button class="btn primary wide" id="go">${tr ? 'Google ile devam et' : 'Continue with Google'}</button>` : ''}
</div></div>`;

function hand(name: string, value: string) {
  if (opener) {
    // Only a page of this site hears it.
    opener.postMessage({ state, [name]: value }, location.origin);
    return window.close();
  }
  const form = document.createElement('form');
  form.method = 'post';
  form.action = `http://127.0.0.1:${port}/`;
  for (const [k, v] of Object.entries({ state, [name]: value })) {
    const field = document.createElement('input');
    field.type = 'hidden';
    field.name = k;
    field.value = v;
    form.append(field);
  }
  document.body.append(form);
  form.submit();
}

function signIn(): () => Promise<void> {
  const app = initializeApp({ apiKey: import.meta.env.VITE_FIREBASE_API_KEY, authDomain: import.meta.env.VITE_FIREBASE_AUTH_DOMAIN, projectId: import.meta.env.VITE_FIREBASE_PROJECT_ID, appId: import.meta.env.VITE_FIREBASE_APP_ID });
  // Kept in memory, so whoever uses the site in this browser stays signed in as they were.
  const auth = initializeAuth(app, { persistence: inMemoryPersistence, popupRedirectResolver: browserPopupRedirectResolver });
  if (import.meta.env.VITE_USE_EMULATOR === '1') connectAuthEmulator(auth, 'http://127.0.0.1:9099', { disableWarnings: true });
  const provider = new GoogleAuthProvider();
  provider.setCustomParameters({ prompt: 'select_account' });
  return async () => {
    const token = GoogleAuthProvider.credentialFromResult(await signInWithPopup(auth, provider))?.idToken;
    await signOut(auth);
    if (!token) throw new Error('no token');
    hand('id_token', token);
  };
}

async function readAccess(): Promise<() => Promise<void>> {
  await new Promise<void>((resolve, reject) => {
    const s = document.createElement('script');
    s.src = 'https://accounts.google.com/gsi/client';
    s.onload = () => resolve();
    s.onerror = () => reject(new Error('gis'));
    document.head.append(s);
  });
  return () => new Promise((resolve, reject) => google.accounts.oauth2.initTokenClient({
    client_id: String(import.meta.env.VITE_GOOGLE_CLIENT_ID ?? ''),
    scope: scopes.join(' '),
    callback: (r) => (r.access_token ? resolve(hand('access_token', r.access_token)) : reject(new Error(r.error))),
    error_callback: (e) => reject(new Error(e.type)),
  }).requestAccessToken());
}

if (valid) {
  const button = document.querySelector<HTMLButtonElement>('#go')!;
  const err = document.querySelector('#err')!;
  const failed = () => { err.textContent = tr ? 'Olmadı. Yeniden deneyebilirsin.' : 'That did not work. You can try again.'; };
  button.disabled = true;
  // Ready before the click, so the browser lets Google's window open.
  void (scopes.length ? readAccess() : Promise.resolve(signIn())).then((run) => {
    button.disabled = false;
    button.addEventListener('click', () => {
      err.textContent = '';
      button.disabled = true;
      void run().catch(failed).finally(() => { button.disabled = false; });
    });
  }, failed);
}
