// Records for the web (and phone) client. Sign-in is Firebase Auth; the records live on
// Reminote's own server (rust/api), sealed here before they leave: private records under
// the account key, shared ones under their space's key. The sealing paths are the ones the
// Firestore version used (users/{uid}/{collection}/{id}, spaces/{sid}/...), so data copied
// over from Firestore opens unchanged.

import { isNative, nativeGoogleIdToken, nativeSignOut, syncNativeReminders } from './native';
import { initializeApp } from 'firebase/app';
import { getToken, initializeAppCheck, ReCaptchaEnterpriseProvider } from 'firebase/app-check';
import {
  GoogleAuthProvider,
  createUserWithEmailAndPassword,
  connectAuthEmulator,
  browserLocalPersistence,
  getAuth,
  indexedDBLocalPersistence,
  initializeAuth,
  onAuthStateChanged,
  sendPasswordResetEmail,
  signInWithEmailAndPassword,
  signInWithPopup,
  signInWithCredential,
  signOut as fbSignOut,
  type User,
} from 'firebase/auth';
import { api, ApiError, listen } from './api';
import { SyncCipher, generateRecoveryKey, unwrapWithPassword, wrapWithPassword } from './crypto';
import { deleteCache, openCache, type Cache, type SealedRecord, type Write } from './store';
import { browserGoogle, isTauri } from './tauri';
import { trashLabel } from './backup-logic';
import { noteHead, previewText } from './note-head';
import { mergeNote } from './note-merge';
import type { Ads } from './ad-gate';

export const app = initializeApp({
  apiKey: import.meta.env.VITE_FIREBASE_API_KEY,
  authDomain: import.meta.env.VITE_FIREBASE_AUTH_DOMAIN,
  projectId: import.meta.env.VITE_FIREBASE_PROJECT_ID,
  storageBucket: import.meta.env.VITE_FIREBASE_STORAGE_BUCKET,
  messagingSenderId: import.meta.env.VITE_FIREBASE_MESSAGING_SENDER_ID,
  appId: import.meta.env.VITE_FIREBASE_APP_ID,
});
// The Tauri app signs in through the browser, so it leaves out Google's popup script: that one
// needs the network at startup and breaks on Linux.
export const auth = isTauri
  ? initializeAuth(app, { persistence: [indexedDBLocalPersistence, browserLocalPersistence] })
  : getAuth(app);
const emulator = import.meta.env.VITE_USE_EMULATOR === '1';
// The Tauri app is not on the site's address, so it cannot prove that and has no free AI.
// App Check proves requests come from this site; Firebase requires it for the free AI (Firebase AI Logic).
const recaptchaKey = import.meta.env.VITE_RECAPTCHA_ENTERPRISE_KEY as string | undefined;
export const appCheckReady = !emulator && !isTauri && !!recaptchaKey;
const appCheck = appCheckReady
  ? initializeAppCheck(app, { provider: new ReCaptchaEnterpriseProvider(recaptchaKey!), isTokenAutoRefreshEnabled: true })
  : null;
if (emulator) {
  // Local testing only (`npm run dev:emulator`): the Auth emulator on 9099, see firebase.json.
  connectAuthEmulator(auth, 'http://127.0.0.1:9099', { disableWarnings: true });
}

export type NoteDoc = {
  id: string;
  title: string;
  content: string;
  kind: 'note' | 'todo';
  is_done: boolean;
  is_pinned: boolean;
  due_at: string | null;
  tags: string[];
  has_audio: boolean;
  created_at: string;
  updated_at: string;
  [extra: string]: unknown;
};

export type Protection = 'loading' | 'keyRequired' | 'unlocked' | 'unavailable';

let credentials: { email: string; password: string } | null = null;
let cipher: SyncCipher | null = null;

const storedKeyName = (uid: string) => `remi.sync-key.v1.${uid}`;
const configCacheName = (uid: string) => `remi.config.v1.${uid}`;
const migratedName = (uid: string) => `remi.migrated.v1.${uid}`;
/** Sealing paths: kept from the Firestore layout. */
export const paths = {
  config: (uid: string) => `users/${uid}/encryption/config`,
  identity: (uid: string) => `users/${uid}/encryption/identity`,
  record: (uid: string, coll: string, id: string) => `users/${uid}/${coll}/${id}`,
  space: (sid: string, coll: string, id: string) => `spaces/${sid}/${coll}/${id}`,
  attachment: (uid: string, id: string) => `users/${uid}/attachments/${id}`,
  chunk: (uid: string, id: string, n: number) => `users/${uid}/attachments/${id}/chunks/${n}`,
  spaceAttachment: (sid: string, id: string) => `spaces/${sid}/attachments/${id}`,
  spaceChunk: (sid: string, id: string, n: number) => `spaces/${sid}/attachments/${id}/chunks/${n}`,
};
const usesGoogle = (user: User) => user.providerData.some((p) => p.providerId === 'google.com');

export const onUser = (cb: (user: User | null) => void) => onAuthStateChanged(auth, cb);

export async function signInEmail(email: string, password: string) {
  credentials = { email: email.trim(), password };
  try {
    await signInWithEmailAndPassword(auth, email.trim(), password);
  } catch (e) {
    credentials = null;
    throw e;
  }
}

export async function register(email: string, password: string) {
  credentials = { email: email.trim(), password };
  try {
    await createUserWithEmailAndPassword(auth, email.trim(), password);
  } catch (e) {
    credentials = null;
    throw e;
  }
}

export const resetPassword = (email: string) => sendPasswordResetEmail(auth, email.trim());

export async function signInGoogle() {
  if (isNative()) {
    const idToken = await nativeGoogleIdToken();
    if (idToken) await signInWithCredential(auth, GoogleAuthProvider.credential(idToken));
    return;
  }
  if (isTauri) {
    const { id_token } = await browserGoogle();
    if (id_token) await signInWithCredential(auth, GoogleAuthProvider.credential(id_token));
    return;
  }
  const provider = new GoogleAuthProvider();
  provider.setCustomParameters({ prompt: 'select_account' });
  await signInWithPopup(auth, provider);
}

export async function signOut() {
  await import('./push').then((m) => m.stopPush()).catch(() => {});
  await import('./widgets').then((m) => m.clearWidgets()).catch(() => {});
  // The phone would go on showing this account's reminders.
  if (isNative()) await syncNativeReminders([]).catch(() => {});
  void nativeSignOut();
  const uid = auth.currentUser?.uid;
  stopAllFeeds();
  if (uid) {
    // This device keeps nothing of the account after signing out.
    localStorage.removeItem(storedKeyName(uid));
    localStorage.removeItem(configCacheName(uid));
    localStorage.removeItem(`remi.spaces.v1.${uid}`);
    localStorage.removeItem(`remi.identity.v1.${uid}`);
    await deleteCache(uid);
  }
  cipher = null;
  credentials = null;
  await fbSignOut(auth);
}

// Account

export type Account = { uid: string; email: string | null; migrated: number; progress: number | null; admin: boolean; ai: boolean; ads?: Ads; offer?: { amount: number; currency: string } | null; /** The purchase in the Android app; null where there is none. */ play?: { product: string; offer: boolean } | null };
let account: Account | null = null;
/** What the server says about this account (AI access, admin), once known. */
export const serverAccount = () => account;

/** Asks again, for what changed on another device or at the payment page. Offline the last answer stays. */
export async function refreshAccount() {
  const uid = auth.currentUser?.uid;
  const next = uid ? await api<Account>('GET', '/api/me', undefined, 10_000).catch(() => null) : null;
  if (!next || auth.currentUser?.uid !== uid) return;
  account = next;
  window.dispatchEvent(new Event('reminote:account'));
}

/**
 * Copies the account's data over from Firestore once. The server does the copying with
 * this sign-in, under Firestore's own rules; `onProgress` gets a percentage.
 */
export async function ensureMigrated(user: User, onProgress: (percent: number) => void) {
  const flag = migratedName(user.uid);
  // Nothing the server said about the previous account holds for this one.
  account = null;
  try {
    account = await api<Account>('GET', '/api/me', undefined, 10_000);
  } catch (e) {
    if (localStorage.getItem(flag)) return; // Offline: this device already finished.
    throw e;
  }
  if (account.migrated === 1) {
    localStorage.setItem(flag, '1');
    return;
  }
  if (account.migrated !== 2) {
    const check = appCheck ? await getToken(appCheck).then((t) => t.token, () => null) : null;
    await api('POST', '/api/me/migrate', { appCheck: check });
  }
  for (;;) {
    await new Promise((r) => setTimeout(r, 1000));
    account = await api<Account>('GET', '/api/me');
    if (account.migrated === 1) break;
    if (account.migrated === -1) throw new Error('migration failed');
    onProgress(account.progress ?? 0);
  }
  localStorage.setItem(flag, '1');
}

type AccountDocs = { config: Record<string, unknown> | null; keys: Record<string, unknown> | null };

/** The account's encryption documents; the config is kept on this device so it opens offline. */
async function accountDocs(uid: string): Promise<AccountDocs & { offline: boolean }> {
  try {
    const docs = await api<AccountDocs>('GET', '/api/me/docs', undefined, 10_000);
    if (docs.config) localStorage.setItem(configCacheName(uid), JSON.stringify(docs.config));
    return { ...docs, offline: false };
  } catch (e) {
    const cached = localStorage.getItem(configCacheName(uid));
    if (!cached || (e instanceof ApiError && e.status !== 0 && e.status < 500)) throw e;
    return { config: JSON.parse(cached), keys: null, offline: true };
  }
}

/** Opens the account's encryption the way the phone does; asks for the recovery key only as a last resort. */
export async function openEncryption(user: User): Promise<Protection> {
  const uid = user.uid;
  cipher = null;
  const stored = localStorage.getItem(storedKeyName(uid));
  const docs = await accountDocs(uid);
  if (stored && docs.config) {
    if (await tryKey(uid, stored, docs.config)) return 'unlocked';
    localStorage.removeItem(storedKeyName(uid));
  }
  if (docs.config) {
    const key = await keyFromAccount(uid, docs.keys);
    if (key && (await tryKey(uid, key, docs.config))) return 'unlocked';
    return 'keyRequired';
  }
  if (usesGoogle(user) || credentials) {
    await enableEncryption(uid, generateRecoveryKey());
    return 'unlocked';
  }
  return 'keyRequired';
}

async function tryKey(uid: string, key: string, config: Record<string, unknown>): Promise<boolean> {
  let candidate: SyncCipher;
  try {
    candidate = await SyncCipher.fromRecoveryKey(key);
  } catch {
    return false;
  }
  const verifier = config.verifier as Record<string, unknown> | undefined;
  if (!verifier || !(await candidate.verify(verifier, paths.config(uid)))) return false;
  cipher = candidate;
  localStorage.setItem(storedKeyName(uid), key.trim());
  void shareKey(uid, key.trim());
  return true;
}

/** Unlocks with a recovery key typed by the user. */
export async function unlockWithRecoveryKey(key: string): Promise<boolean> {
  const uid = auth.currentUser?.uid;
  if (!uid) return false;
  const { config } = await accountDocs(uid);
  return !!config && tryKey(uid, key, config);
}

async function enableEncryption(uid: string, key: string) {
  const candidate = await SyncCipher.fromRecoveryKey(key);
  const verifier = await candidate.makeVerifier(paths.config(uid));
  try {
    await api('PUT', '/api/me/docs/config', { data: { verifier } });
  } catch (e) {
    if (e instanceof ApiError && e.status === 409) throw new Error('existing-key');
    throw e;
  }
  localStorage.setItem(configCacheName(uid), JSON.stringify({ verifier }));
  cipher = candidate;
  localStorage.setItem(storedKeyName(uid), key);
  await shareKey(uid, key);
}

async function keyFromAccount(uid: string, keys: Record<string, unknown> | null): Promise<string | null> {
  if (!keys) return null;
  if (typeof keys.account === 'string') return keys.account;
  if (credentials && keys.password && typeof keys.password === 'object') {
    return unwrapWithPassword(keys.password as never, { ...credentials, uid });
  }
  return null;
}

async function shareKey(uid: string, key: string) {
  const user = auth.currentUser;
  if (!user || user.uid !== uid) return;
  const creds = credentials;
  const google = usesGoogle(user);
  if (!creds && !google) return;
  try {
    const update: Record<string, unknown> = {};
    if (creds) update.password = await wrapWithPassword(key, { ...creds, uid });
    if (google) update.account = key;
    if (!creds) {
      const { keys } = await api<AccountDocs>('GET', '/api/me/docs');
      if (keys?.account === key) return;
    }
    await api('PUT', '/api/me/docs/keys', { data: update });
    if (credentials === creds) credentials = null;
  } catch {
    // Tried again at the next sign-in.
  }
}

export const recoveryKey = () => cipher?.recoveryKey ?? null;

export type Collection =
  | 'notes' | 'shopping' | 'fridge' | 'expenses' | 'recipes' | 'captures' | 'plans'
  | 'counters' | 'habits' | 'budgets' | 'meals' | 'templates' | 'docs' | 'trash' | 'focus' | 'comments' | 'snoozes' | 'products' | 'layouts';
export type Doc = { id: string; created_at: string; updated_at: string; [field: string]: unknown };

export const activeCipher = () => cipher;
export const currentUid = () => auth.currentUser?.uid ?? null;

// Shared spaces (filled in by spaces.ts)

/** A space this account can open: its modules and every key version it holds. */
export type SpaceAccess = {
  role?: 'view' | 'comment' | 'edit';
  id: string;
  name: string;
  modules: Partial<Record<Collection, boolean>>;
  version: number;
  ciphers: Map<number, SyncCipher>;
};
const spaceAccess = new Map<string, SpaceAccess>();

/** Whether a space shares records of `name`. Comments belong to its notes and plans. */
const shares = (s: SpaceAccess | undefined, name: Collection) =>
  !!s && (name === 'comments' ? !!(s.role || s.modules.notes || s.modules.plans) : !!s.modules[name]);
export const openSpaces = () => [...spaceAccess.values()];
export const spaceName = (id: string | null | undefined) => (id ? spaceAccess.get(id)?.name ?? '' : '');
/** Spaces a new record of `name` can go to (those that share the module and whose current key we hold). */
export const spacesFor = (name: Collection) =>
  openSpaces().filter((s) => shares(s, name) && s.ciphers.has(s.version));
// Where new records go
// Notes, tasks and plans start private; household lists (fridge, shopping, expenses, recipes) go to the
// first space that shares them. The user can pick per module; a screen showing one space (the notes
// tabs) sends new records there while it is open.
const PERSONAL_FIRST = new Set<Collection>(['notes', 'plans', 'captures', 'counters', 'habits', 'templates', 'docs', 'trash', 'focus', 'comments', 'snoozes', 'products', 'layouts']);
const placeKey = () => `remi.place.${auth.currentUser?.uid ?? ''}`;
export type Place = 'auto' | 'personal' | string;

export function placePrefs(): Partial<Record<Collection, Place>> {
  try { return JSON.parse(localStorage.getItem(placeKey()) ?? '{}'); } catch { return {}; }
}
export function setPlacePref(name: Collection, place: Place) {
  const prefs = placePrefs();
  if (place === 'auto') delete prefs[name];
  else prefs[name] = place;
  localStorage.setItem(placeKey(), JSON.stringify(prefs));
}
/** What "automatic" means for a module: private, or the first space that shares it. */
export const autoSpace = (name: Collection) => (PERSONAL_FIRST.has(name) ? null : spacesFor(name)[0]?.id ?? null);

const viewing = new Map<Collection, string | null>();
/** A screen showing one space's records of `name` (or private ones: null); undefined clears it. */
export function setViewingSpace(name: Collection, space: string | null | undefined) {
  if (space === undefined) viewing.delete(name);
  else viewing.set(name, space);
}

/** Where a new record goes by default. */
export const defaultSpace = (name: Collection): string | null => {
  const options = spacesFor(name);
  if (viewing.has(name)) {
    const v = viewing.get(name)!;
    if (v === null || options.some((s) => s.id === v)) return v;
  }
  const pref = placePrefs()[name];
  if (pref === 'personal') return null;
  if (pref && pref !== 'auto' && options.some((s) => s.id === pref)) return pref;
  return autoSpace(name);
};

export function setSpaceAccess(list: SpaceAccess[]) {
  spaceAccess.clear();
  list.forEach((s) => spaceAccess.set(s.id, s));
  // Keys may have arrived for records already here.
  if (engine) void reopenSpaces(engine).then(() => { if (engine?.pending.size) void pull(engine); });
}

const spaceListeners = new Set<() => void>();
/** Called when the server says spaces, invitations or keys changed. */
export function onSpaceNews(cb: () => void) {
  spaceListeners.add(cb);
  return () => spaceListeners.delete(cb);
}

/** The key new things in a space are sealed with. */
export function spaceSealer(space: string): SyncCipher {
  const access = spaceAccess.get(space);
  const current = access?.ciphers.get(access.version);
  if (!current) throw new Error('space locked');
  return current;
}

export async function openSpaceRecord<T = Record<string, unknown>>(space: string, sealed: Record<string, unknown>, path: string): Promise<T> {
  const access = spaceAccess.get(space);
  if (!access) throw new Error('no key');
  // Newest key first: records not yet re-sealed after a rotation open with an older one.
  const versions = [...access.ciphers.keys()].sort((a, b) => b - a);
  for (const v of versions) {
    try {
      return await access.ciphers.get(v)!.open<T>(sealed, path);
    } catch {
      // Try the next key version.
    }
  }
  throw new Error('no key opens this record');
}

/** Re-seals a space's records with its newest key (after a member was removed). */
export async function resealSpace(space: string, fresh: SyncCipher) {
  const e = engine;
  if (!e) return;
  const older = [...(spaceAccess.get(space)?.ciphers.values() ?? [])];
  const writes: Write[] = [];
  for (const r of e.sealed.get(`s:${space}`)?.values() ?? []) {
    const path = paths.space(space, r.coll, r.id);
    for (const c of older) {
      try {
        const body = await noteBody(e, r);
        const payload = await c.open(body as Record<string, unknown>, path);
        // Changed by a member meanwhile: their copy stays.
        writes.push({ scope: space, coll: r.coll, id: r.id, sealed: await fresh.seal(payload, path), base: r.sealed });
        break;
      } catch {
        // Sealed with another version.
      }
    }
  }
  for (let i = 0; i < writes.length; i += 100) await api('POST', '/api/write', { writes: writes.slice(i, i + 100).map(outgoing) });
  // Attachments have keys of their own; only what holds that key is sealed again.
  const { ids } = await api<{ ids: string[] }>('GET', `/api/spaces/${space}/att`);
  for (const id of ids) {
    const path = paths.spaceAttachment(space, id);
    const sealed = await api<Record<string, unknown>>('GET', `/api/spaces/${space}/att/${id}/meta`);
    for (const c of older) {
      const payload = await c.open(sealed, path).catch(() => null);
      if (!payload) continue;
      await api('PUT', `/api/spaces/${space}/att/${id}/meta`, { sealed: await fresh.seal(payload, path) });
      break;
    }
  }
}

// The sync engine
//
// One per signed-in account: sealed records by scope ("u:<uid>" or "s:<space>") as the
// server and the local cache hold them, and the opened documents each collection shows.

type Engine = {
  uid: string;
  cache: Cache | null;
  sealed: Map<string, Map<string, SealedRecord>>;
  cursors: Map<string, number>;
  docs: Map<Collection, Map<string, Doc>>;
  /** Records written here and not yet confirmed: a slower server page must not undo them. */
  pending: Map<string, number>;
  ready: boolean;
  stopListening: () => void;
  pulling: Promise<void> | null;
  again: boolean;
  flushing: Promise<void> | null;
  /** Settles once this device's copy is loaded (or could not be). */
  opened: Promise<void>;
  /** What the server is known to have of the notes being written: what the waiting copy was made from. */
  bases: Map<string, unknown>;
  /** Records shown here already whose sealed copy is still being made, one after the other. */
  sealing: Map<string, number>;
  writing: Promise<unknown>;
  isOpen: boolean;
  /** This window's name in the shared outbox, and how it is given up. */
  tab: string;
  release: () => void;
  /** Records the server refused, by their new place, until one is accepted there. */
  refused: Set<string>;
};
/** A blocked database must not keep the app from starting: after this long it goes on without its copy. */
const OPEN_TIMEOUT = 5000;
let engine: Engine | null = null;
const listeners = new Map<Collection, Set<(docs: Doc[]) => void>>();
const recKey = (scope: string, coll: string, id: string) => `${scope}|${coll}|${id}`;

function startEngine(uid: string): Engine {
  if (engine?.uid === uid) return engine;
  stopEngine();
  const e: Engine = {
    uid,
    cache: null,
    sealed: new Map(),
    cursors: new Map(),
    docs: new Map(),
    pending: new Map(),
    ready: false,
    stopListening: () => {},
    pulling: null,
    again: false,
    flushing: null,
    opened: Promise.resolve(),
    refused: new Set(),
    bases: new Map(),
    sealing: new Map(),
    writing: Promise.resolve(),
    isOpen: false,
    tab: newId(),
    release: () => {},
  };
  engine = e;
  e.opened = (async () => {
    try {
      const opening = openCache(uid);
      const cache = await Promise.race([opening, new Promise<null>((resolve) => setTimeout(resolve, OPEN_TIMEOUT, null))]);
      if (!cache) {
        void opening.then((late) => late.close(), () => {});
        throw new Error('timed out');
      }
      if (engine !== e) return cache.close();
      e.cache = cache;
      await announce(e);
      // Before the records: a window closing in between leaves both as they are.
      const waiting = await cache.adopt(e.tab, await openTabs());
      const cursors = await cache.cursors();
      if (engine !== e) return;
      e.cursors = cursors;
      // Writes left from last time: the server's older copies must not replace them before they are sent.
      for (const { write: w } of waiting) {
        const key = recKey(w.scope === 'me' ? `u:${uid}` : `s:${w.scope}`, w.coll, w.id);
        e.pending.set(key, (e.pending.get(key) ?? 0) + 1);
        if (w.base) e.bases.set(key, w.base);
      }
      for await (const records of cache.pages()) {
        if (engine !== e) return;
        await applyRecords(e, records, false);
      }
      // A device that has synced before shows its copy at once.
      if (cursors.get(`u:${uid}`)) markReady(e);
    } catch (err) {
      console.warn('Local copy unavailable', err);
    }
    e.isOpen = true;
    if (engine !== e) return;
    e.stopListening = listen((event) => {
      if (event === 'records') void pull(e);
      else {
        spaceListeners.forEach((l) => l());
        void pull(e);
      }
    });
    window.addEventListener('online', onlineFlush);
  })();
  return e;
}

const TAB_LOCK = 'reminote.window.';
/** Holds a lock for as long as this window has the account open, so that others know it sends its own writes. */
const announce = (e: Engine) => new Promise<void>((resolve) => {
  if (!navigator.locks) return resolve();
  navigator.locks.request(TAB_LOCK + e.tab, () => {
    resolve();
    return new Promise<void>((done) => {
      e.release = done;
      if (engine !== e) done();
    });
  }).catch(() => resolve());
});

async function openTabs(): Promise<Set<string>> {
  const held = (await navigator.locks?.query().catch(() => null))?.held ?? [];
  return new Set(held.flatMap((l) => (l.name?.startsWith(TAB_LOCK) ? [l.name.slice(TAB_LOCK.length)] : [])));
}

function onlineFlush() {
  if (engine) void pull(engine);
}

/** Pull-to-refresh: send waiting writes and fetch what changed, now. */
export const refreshNow = () => (engine ? pull(engine) : Promise.resolve());
/** Asks the server for news; true once everything it had is here, false offline. */
export async function caughtUp(): Promise<boolean> {
  const e = engine, asked = Date.now();
  if (!e) return false;
  await pull(e);
  return engine === e && (synced.get(e) ?? 0) >= asked;
}
/** When each engine last got to the end of a pull. */
const synced = new WeakMap<Engine, number>();

/** Sends what is waiting and tells how many records are still only on this device. */
export async function unsent(): Promise<number> {
  if (!engine) return 0;
  await pull(engine);
  return (await engine.cache?.pending())?.length ?? memoryOutbox(engine).length;
}

function stopEngine() {
  if (!engine) return;
  engine.stopListening();
  engine.release();
  engine.cache?.close();
  window.removeEventListener('online', onlineFlush);
  engine = null;
}

function markReady(e: Engine) {
  if (e.ready) return;
  e.ready = true;
  (Object.keys(DEFAULTS) as Collection[]).forEach((c) => emit(e, c));
}

const headPath = (path: string, nonce: string) => `${path}/head/${nonce}`;

async function sealHead(n: NoteDoc, key: SyncCipher, path: string, nonce: string) {
  const document = noteHead(n);
  const head = await key.seal({ document }, headPath(path, nonce));
  if (JSON.stringify(head).length > 65536) return {};
  const preview = document._hasPreview ? await key.seal(previewText(n.content), previewPath(path, nonce)) : undefined;
  return { head, preview };
}

const previewPath = (path: string, nonce: string) => `${path}/preview/${nonce}`;

/** An excerpt is display-only. Never use one for editing, exporting or merging. */
export async function loadPreview(n: NoteDoc): Promise<string> {
  if (!n._lazy || !n._hasPreview) return previewText((await loadNote(n)).content);
  const e = engine;
  if (!e || e.uid !== currentUid()) throw new Error('locked');
  const space = located(n);
  const scope = space ? `s:${space}` : `u:${e.uid}`;
  const path = space ? paths.space(space, 'notes', n.id) : paths.record(e.uid, 'notes', n.id);
  const nonce = String(n._lazy);
  const current = () => engine === e && nonceOf(e.sealed.get(scope)?.get(`notes|${n.id}`)?.sealed) === nonce;
  const cached = await e.cache?.preview(scope, n.id).catch(() => null);
  if (!current()) throw new Error('note changed');
  try {
    const local = cached?.nonce === nonce;
    const preview = local ? cached.preview : (await api('GET', `/api/note-preview/${space ?? 'me'}/${n.id}`)).preview;
    if (preview && current()) {
      const aad = previewPath(path, nonce);
      const text = space ? await openSpaceRecord<string>(space, preview, aad) : await cipher!.open<string>(preview, aad);
      if (typeof text === 'string' && current()) {
        if (!local) void e.cache?.rememberPreview(scope, n.id, nonce, preview).catch(() => {});
        return previewText(text);
      }
    }
  } catch {
    // Offline or older server: a complete copy may already be available locally.
  }
  return previewText((await loadNote(n)).content);
}

const reading = new WeakMap<SealedRecord, Promise<unknown>>();

async function noteBody(e: Engine, r: SealedRecord): Promise<unknown> {
  if (!(r.sealed as { head?: unknown }).head) return r.sealed;
  if (r.body) return r.body;
  const pending = reading.get(r);
  if (pending) return pending;
  const read = (async () => {
    const nonce = nonceOf(r.sealed);
    const local = await e.cache?.body(r.scope, r.id).catch(() => null);
    if (local && local.nonce === nonce) return local;
    if (engine !== e) throw new Error('locked');
    const owner = r.scope.startsWith('s:') ? r.scope.slice(2) : 'me';
    const body = await api('GET', `/api/note-body/${owner}/${r.id}`);
    if (engine !== e || body.nonce !== nonce) {
      if (engine === e) void pull(e);
      throw new Error('note changed');
    }
    await e.cache?.remember(r, body).catch(() => {});
    return body;
  })();
  reading.set(r, read);
  try { return await read; } finally { reading.delete(r); }
}

/** Resolve a specific version. A missing body must never become an empty edit. */
export async function loadNote(n: NoteDoc): Promise<NoteDoc> {
  if (!n._lazy) return n;
  const e = engine;
  if (!e || e.uid !== currentUid()) throw new Error('locked');
  const space = located(n);
  const scope = space ? `s:${space}` : `u:${e.uid}`;
  const current = () => e.sealed.get(scope)?.get(`notes|${n.id}`);
  const r = current();
  if (!r || nonceOf(r.sealed) !== n._lazy) throw new Error('note changed');
  const note = await openRecord(e, { ...r, sealed: await noteBody(e, r) });
  if (engine !== e || !note || nonceOf(current()?.sealed) !== n._lazy) throw new Error('note changed');
  return note as NoteDoc;
}

async function indexNote(e: Engine, r: SealedRecord, fromServer: boolean, heads: unknown[]) {
  const sealed = r.sealed as Record<string, unknown>;
  if (r.coll !== 'notes') return openRecord(e, r);
  const nonce = String(sealed.nonce);
  const space = r.scope.startsWith('s:') ? r.scope.slice(2) : null;
  const path = space ? paths.space(space, 'notes', r.id) : paths.record(e.uid, 'notes', r.id);
  if (sealed.head) {
    const header = await openRecord(e, { ...r, sealed: sealed.head }, headPath(path, nonce));
    if (header) return { ...header, _lazy: nonce };
    if (space && !spaceAccess.has(space)) return null;
  }
  const body = await noteBody(e, r).catch(() => null);
  if (!body) return null;
  const n = await openRecord(e, { ...r, sealed: body }) as NoteDoc | null;
  if (!n) return null;
  const access = space ? spaceAccess.get(space) : null;
  const key = space ? access?.ciphers.get(access.version) : cipher;
  if (key && e.cache && engine === e) {
    const { head, preview } = await sealHead(n, key, path, nonce);
    if (head) {
      const compact = { ...r, sealed: { nonce, head } };
      if (fromServer) r.body = body;
      else try { await e.cache.remember(compact, body); } catch { return n; }
      r.sealed = compact.sealed;
      heads.push({ scope: space ?? 'me', id: r.id, nonce, head, preview });
    }
  }
  return normalizeNote({ ...noteHead(n), id: n.id, _space: space, _from: space, _lazy: nonce });
}

/** Bound the number of plaintext records alive together, including during the first upgrade. */
async function applyRecords(e: Engine, records: SealedRecord[], fromServer: boolean, reopening = false) {
  const opened: (Doc | null)[] = [];
  const heads: unknown[] = [];
  for (let i = 0; i < records.length; i += 16) {
    if (engine !== e) return;
    opened.push(...await Promise.all(records.slice(i, i + 16).map((r) => indexNote(e, r, fromServer, heads))));
  }
  for (let i = 0; i < heads.length; i += 32) {
    if (engine === e) void api('POST', '/api/note-heads', { heads: heads.slice(i, i + 32) }).catch(() => {});
  }
  const changed = new Set<Collection>();
  records.forEach((r, i) => {
    const key = recKey(r.scope, r.coll, r.id);
    if (fromServer && e.pending.has(key)) return;
    let scope = e.sealed.get(r.scope);
    if (!scope) e.sealed.set(r.scope, (scope = new Map()));
    // Edited while it was being opened again: the newer copy stays.
    if (reopening && (scope.get(`${r.coll}|${r.id}`) !== r || e.sealing.has(key))) return;
    scope.set(`${r.coll}|${r.id}`, r);
    const coll = r.coll as Collection;
    let docs = e.docs.get(coll);
    if (!docs) e.docs.set(coll, (docs = new Map()));
    const doc = opened[i];
    const at = `${r.scope}|${r.id}`;
    if (doc) docs.set(at, doc);
    else docs.delete(at);
    changed.add(coll);
  });
  changed.forEach((c) => emit(e, c));
}

/** The opened document, or null when deleted or not (yet) openable. */
async function openRecord(e: Engine, r: SealedRecord, path?: string): Promise<Doc | null> {
  const sealed = r.sealed as Record<string, unknown>;
  const space = r.scope.startsWith('s:') ? r.scope.slice(2) : null;
  let payload: { deleted?: boolean; document?: Record<string, unknown> };
  try {
    if (space) payload = await openSpaceRecord(space, sealed, path ?? paths.space(space, r.coll, r.id));
    else if (cipher) payload = await cipher.open(sealed, path ?? paths.record(e.uid, r.coll, r.id));
    else return null;
  } catch {
    return null; // A record this key cannot open is skipped, like on the phone.
  }
  if (payload.deleted || !payload.document) return null;
  return normalizeDoc(r.coll as Collection, { ...payload.document, id: r.id, _space: space, _from: space });
}

async function reopenSpaces(e: Engine) {
  const records = [...e.sealed.entries()].filter(([s]) => s.startsWith('s:')).flatMap(([, m]) => [...m.values()]);
  await applyRecords(e, records, false, true);
  (Object.keys(DEFAULTS) as Collection[]).forEach((c) => emit(e, c));
}

function visible(e: Engine, coll: Collection): Doc[] {
  // A record moving between spaces can briefly exist in both: keep the newest copy.
  const byId = new Map<string, Doc>();
  e.docs.get(coll)?.forEach((d) => {
    const space = d._space as string | null;
    if (space && !shares(spaceAccess.get(space), coll)) return;
    const seen = byId.get(d.id);
    if (!seen || d.updated_at > seen.updated_at) byId.set(d.id, d);
  });
  return [...byId.values()];
}

function emit(e: Engine, coll: Collection) {
  if (!e.ready || engine !== e) return;
  const set = listeners.get(coll);
  if (!set?.size) return;
  const list = visible(e, coll);
  set.forEach((l) => l(list));
}

/** Sends waiting writes, then fetches everything changed since the last look. */
function pull(e: Engine): Promise<void> {
  if (e.pulling) {
    e.again = true;
    return e.pulling;
  }
  e.pulling = (async () => {
    await e.opened;
    if (engine !== e) return;
    do {
      e.again = false;
      await flush(e);
      let more = true;
      while (more && engine === e) {
        const c = [...e.cursors].map(([s, n]) => `${s}:${n}`).join(',');
        const res = await api<{ scopes: Record<string, { seq: number; more: boolean; records: Omit<SealedRecord, 'scope'>[] }> }>(
          'GET',
          `/api/sync?c=heads,${encodeURIComponent(c)}`,
        );
        if (engine !== e) return;
        more = false;
        // Spaces this account left are forgotten.
        for (const scope of new Set([...e.sealed.keys(), ...e.cursors.keys()])) {
          if (scope in res.scopes) continue;
          e.sealed.delete(scope);
          e.cursors.delete(scope);
          e.docs.forEach((docs) => docs.forEach((_, k) => k.startsWith(`${scope}|`) && docs.delete(k)));
          void e.cache?.dropScope(scope);
          (Object.keys(DEFAULTS) as Collection[]).forEach((coll) => emit(e, coll));
        }
        for (const [scope, page] of Object.entries(res.scopes)) {
          const records: SealedRecord[] = page.records.map((r) => ({ scope, coll: r.coll, id: r.id, sealed: r.sealed }));
          if (records.length) await applyRecords(e, records, true);
          if (page.seq !== (e.cursors.get(scope) ?? 0) || records.length) {
            e.cursors.set(scope, page.seq);
            const accepted = records.filter((r) => !e.pending.has(recKey(scope, r.coll, r.id)));
            await e.cache?.apply(scope, accepted, page.seq).catch(() => {
              for (const r of records) if (r.body) r.sealed = r.body;
            });
            for (const r of records) delete r.body;
          }
          if (page.more) more = true;
        }
      }
      synced.set(e, Date.now());
      markReady(e);
    } while (e.again && engine === e);
  })()
    .catch((err) => {
      // Offline or the server is away: what is here stays usable; the next event retries.
      if (!(err instanceof ApiError) || err.status >= 500) console.warn('Sync paused', err);
      markReady(e);
    })
    .finally(() => {
      e.pulling = null;
    });
  return e.pulling;
}

const MAX_BATCH_BYTES = 3_000_000;
const scopeOf = (e: Engine, w: Write) => (w.scope === 'me' ? `u:${e.uid}` : `s:${w.scope}`);

const nonceOf = (sealed: unknown) => (sealed as { nonce?: string } | undefined)?.nonce;
/** What goes to the server: `base` only as the nonce that names that copy. */
const outgoing = ({ scope, coll, id, sealed, base, forget, head, preview, text }: Write) => ({
  scope, coll, id, sealed, ...(head ? { head, preview } : {}), ...(base ? { base: nonceOf(base) } : {}), ...(forget ? { forget } : {}), ...(text ? { text } : {}),
});
/** Collections whose records are merged when two people change one at the same time. */
const merges = (coll: string) => coll === 'notes' || coll === 'docs';
type Conflict = { index: number; sealed: Record<string, unknown> };

/**
 * The writes the server handed back with its own copy (changed by somebody else meanwhile) once it took
 * the rest; null when it refused them all for good (no access any more, …). Otherwise throws, to retry later.
 */
async function sendWrites(writes: Write[]): Promise<Conflict[] | null> {
  try {
    const res = await api<{ conflicts?: Conflict[] }>('POST', '/api/write', { writes: writes.map(outgoing) });
    return res.conflicts ?? [];
  } catch (err) {
    if (!(err instanceof ApiError) || err.status >= 500 || [401, 408, 429].includes(err.status)) throw err;
    console.warn('Write refused', err);
    return null;
  }
}

type Waiting = { key: number; write: Write };
const keyOf = (e: Engine, w: Write) => recKey(scopeOf(e, w), w.coll, w.id);

/** Written in this window; the rest was left behind by one that has closed. */
const isOwn = (e: Engine, w: Write) => !w.by || w.by === e.tab;
/** What the server is expected to have: known better here once an earlier copy from this window has gone out. */
const baseOf = (e: Engine, w: Write) => (w.base === null || !isOwn(e, w) ? w.base : e.bases.get(keyOf(e, w)) ?? w.base);

/** Sends a batch and deals with what the server answered; false when it refused the batch. */
async function deliver(e: Engine, batch: Waiting[]): Promise<boolean> {
  const conflicts = await sendWrites(batch.map(({ write: w }) => ({ ...w, base: baseOf(e, w) })));
  if (!conflicts) return false;
  const clashed = new Map(conflicts.map((c) => [batch[c.index], c.sealed]));
  const taken = batch.filter((b) => !clashed.has(b));
  // What is written on top of these from now on was made from them.
  for (const { write: w } of taken) {
    e.refused.delete(recKey(w.scope, w.coll, w.id));
    if (merges(w.coll) && isOwn(e, w)) e.bases.set(keyOf(e, w), w.sealed);
  }
  await settle(e, taken);
  for (const [b, theirs] of clashed) if (engine === e) await reconcile(e, b, theirs);
  return true;
}

/** A note or file somebody else changed before this copy reached the server: both changes go into a new copy. */
async function reconcile(e: Engine, b: Waiting, theirs: Record<string, unknown>) {
  const { write: w } = b;
  const key = keyOf(e, w);
  const space = w.scope === 'me' ? null : w.scope;
  // At startup the space's key can come after this: the copy waits for it in the outbox.
  const access = space ? spaceAccess.get(space) : null;
  if (space ? !access?.ciphers.has(access.version) : !cipher) return;
  const [mine, other, base] = await Promise.all([w.sealed, theirs, baseOf(e, w)].map((sealed) =>
    sealed ? openRecord(e, { scope: scopeOf(e, w), coll: w.coll, id: w.id, sealed }) : null));
  const queue = (await e.cache?.pending()) ?? memoryOutbox(e).map((write, at) => ({ key: at, write }));
  if (engine !== e) return;
  const writing = e.sealing.has(key) || queue.some((q) => (e.cache ? q.key !== b.key : q.write !== w) && keyOf(e, q.write) === key && q.write.by === e.tab);
  // This window has its own changes on the way: what another one left behind waits for them.
  if (writing && !isOwn(e, w)) return;
  // Edited again since: that newer copy meets the same conflict and is merged instead.
  if (writing) return settle(e, [b]);
  e.bases.set(key, theirs);
  // Deleted there, or not to be opened: this copy is written again as it is.
  if (w.coll === 'docs' && mine && other && mine.attachment !== other.attachment
      && mine.attachment !== base?.attachment && other.attachment !== base?.attachment) {
    // Two new versions of a PDF or Office file cannot be merged: theirs stays, mine goes beside it.
    const now = new Date().toISOString();
    const path = String(mine.path).replace(/(\.[^./]*)?$/, (ext) => ` (${now.slice(0, 16).replace('T', ' ').replace(':', '.')})${ext}`);
    await write('docs', newId(), { deleted: false, document: stored({ ...mine, path, created_at: now, updated_at: now }) }, space);
    await settle(e, [b]);
    // Theirs may have been passed over while this copy was waiting.
    e.cursors.delete(scopeOf(e, w));
    e.again = true;
    return;
  }
  const merged = mine && other ? mergeNote(base ?? other, mine, other) : mine;
  if (merged && w.coll === 'docs') delete merged.attachments;
  if (merged) await write(w.coll as Collection, w.id, { deleted: false, document: stored({ ...merged, updated_at: new Date().toISOString() }) }, space);
  await settle(e, [b]);
}

/** Takes writes that are dealt with off the outbox. */
async function settle(e: Engine, batch: { key: number; write: Write }[]) {
  if (e.cache) await e.cache.unqueue(batch.map((b) => b.key));
  else {
    const box = memoryOutbox(e);
    for (const { write: w } of batch) if (box.includes(w)) box.splice(box.indexOf(w), 1);
  }
  for (const b of batch) {
    if (!isOwn(e, b.write)) continue;
    const key = recKey(scopeOf(e, b.write), b.write.coll, b.write.id);
    const left = (e.pending.get(key) ?? 1) - 1;
    if (left > 0) e.pending.set(key, left);
    else {
      e.pending.delete(key);
      e.bases.delete(key);
    }
  }
}

/** Drops the writes a later one replaces (a note saved while typing leaves one every second when offline). */
async function latestOnly(e: Engine, waiting: Waiting[]): Promise<Waiting[]> {
  const newer = new Set<string>();
  const old = new Set<Waiting>();
  for (const b of [...waiting].reverse()) {
    const { scope, coll, id, after, by = '' } = b.write;
    const key = `${by}|${recKey(scope, coll, id)}`;
    if (newer.has(key)) old.add(b);
    else if (after === undefined) newer.add(key);
    // The old place is only cleared once the copy written before this has arrived: that one stays.
    if (after !== undefined) newer.delete(`${by}|${recKey(after, coll, id)}`);
  }
  if (old.size) await settle(e, [...old]);
  return waiting.filter((b) => !old.has(b));
}

function flush(e: Engine): Promise<void> {
  if (e.flushing) return e.flushing;
  e.flushing = (async () => {
    const open = await openTabs();
    const all = (await e.cache?.pending()) ?? memoryOutbox(e).map((w, key) => ({ key, write: w }));
    // Every window sends what was written in it. What a closed one left goes out here, unless the same record
    // has changes of its own on the way.
    const queued = all.filter(({ write: w }) => isOwn(e, w) || (!open.has(w.by!) && !e.pending.has(keyOf(e, w))));
    // Sent by another window after all (one that cannot tell which are open): what the server has of
    // them was passed over here, so it is read again.
    const here = new Set(queued.map((b) => keyOf(e, b.write)));
    for (const key of [...e.pending.keys()]) {
      if (here.has(key) || e.sealing.has(key)) continue;
      e.pending.delete(key);
      e.bases.delete(key);
      e.cursors.delete(key.slice(0, key.indexOf('|')));
    }
    const waiting = await latestOnly(e, queued);
    let i = 0;
    while (i < waiting.length && engine === e) {
      const batch: typeof waiting = [];
      let bytes = 0;
      while (i < waiting.length && batch.length < 200) {
        const size = JSON.stringify(outgoing(waiting[i].write)).length;
        if (batch.length && bytes + size > MAX_BATCH_BYTES) break;
        batch.push(waiting[i++]);
        bytes += size;
      }
      const refusedMove = ({ write: { after, coll, id } }: (typeof waiting)[number]) =>
        after !== undefined && e.refused.has(recKey(after, coll, id));
      if (batch.some(refusedMove) || !(await deliver(e, batch))) {
        // The server takes a batch whole or not at all: one at a time, so one refusal costs only itself.
        let lost = 0;
        for (const b of batch) {
          if (engine !== e) return;
          const { scope, coll, id } = b.write;
          const moveFailed = refusedMove(b);
          if (!moveFailed && await deliver(e, [b])) continue;
          if (!moveFailed) {
            e.refused.add(recKey(scope, coll, id));
            lost++;
          }
          // What this device shows no longer matches the server: read that place again.
          e.cursors.delete(scopeOf(e, b.write));
          await settle(e, [b]);
        }
        if (lost) window.dispatchEvent(new CustomEvent('reminote:refused', { detail: lost }));
      }
    }
  })().finally(() => {
    e.flushing = null;
  });
  return e.flushing;
}

const outboxes = new WeakMap<Engine, Write[]>();
function memoryOutbox(e: Engine) {
  let box = outboxes.get(e);
  if (!box) outboxes.set(e, (box = []));
  return box;
}

export function watch<T extends Doc = Doc>(name: Collection, cb: (docs: T[]) => void): () => void {
  const uid = currentUid();
  if (!uid || !cipher) return () => {};
  const e = startEngine(uid);
  let set = listeners.get(name);
  if (!set) listeners.set(name, (set = new Set()));
  const listener = cb as (docs: Doc[]) => void;
  set.add(listener);
  if (e.ready) listener(visible(e, name));
  else void pull(e);
  return () => set!.delete(listener);
}

/** The latest known records of a collection, without subscribing. */
export const snapshot = <T extends Doc = Doc>(name: Collection): T[] => {
  const uid = currentUid();
  if (!engine || engine.uid !== uid) return [];
  return visible(engine, name) as T[];
};

/** A collection's records once this device has them (its local copy or the first sync); [] when locked. */
export function loaded<T extends Doc = Doc>(name: Collection): Promise<T[]> {
  return new Promise((resolve) => {
    let done = false;
    let stop: (() => void) | null = null;
    stop = watch<T>(name, (docs) => {
      if (done) return;
      done = true;
      // The first call can come before watch() has returned its stop function.
      queueMicrotask(() => stop?.());
      resolve(docs);
    });
    if (!currentUid() || !cipher) resolve([]);
  });
}

export function stopAllFeeds() {
  stopEngine();
  listeners.clear();
  spaceAccess.clear();
  spaceListeners.clear();
}

const epoch = new Date(0).toISOString();

function normalizeDoc(name: Collection, d: Record<string, unknown>): Doc {
  const base = {
    ...d,
    id: String(d.id),
    created_at: typeof d.created_at === 'string' ? d.created_at : epoch,
    updated_at: typeof d.updated_at === 'string' ? d.updated_at : epoch,
  };
  return name === 'notes' ? normalizeNote(base) : base;
}

function normalizeNote(d: Doc): NoteDoc {
  return {
    ...d,
    title: typeof d.title === 'string' ? d.title : '',
    content: typeof d.content === 'string' ? d.content : '',
    kind: d.kind === 'todo' ? 'todo' : 'note',
    is_done: d.is_done === true,
    is_pinned: d.is_pinned === true,
    due_at: typeof d.due_at === 'string' ? d.due_at : null,
    tags: Array.isArray(d.tags) ? d.tags.map(String) : [],
    has_audio: d.has_audio === true,
  };
}

export const newId = (bytes = 12) =>
  [...crypto.getRandomValues(new Uint8Array(bytes))].map((b) => b.toString(16).padStart(2, '0')).join('');

type WriteOptions = { movedTo?: string | null; forget?: boolean };

/** Shows a record here at once, seals it, and sends it (now, or when back online). */
async function write(
  name: Collection, id: string, payload: { deleted: boolean; document?: Record<string, unknown> },
  space: string | null = null, { movedTo, forget }: WriteOptions = {},
) {
  const uid = currentUid();
  if (!cipher || !uid) throw new Error('locked');
  let sealer: SyncCipher;
  let path: string;
  if (space) {
    const role = spaceAccess.get(space)?.role;
    if (role === 'view' || (role === 'comment' && (name !== 'comments' || payload.deleted))) {
      throw new Error('Read-only file share');
    }
    sealer = spaceSealer(space);
    path = paths.space(space, name, id);
  } else {
    sealer = cipher;
    path = paths.record(uid, name, id);
  }
  const e = startEngine(uid);
  // The copy on this device is read first: it would otherwise replace this newer one.
  if (!e.isOpen) await e.opened;
  if (engine !== e) throw new Error('locked');
  const scope = space ? `s:${space}` : `u:${uid}`;
  const key = recKey(scope, name, id);
  // Get the full merge base only when editing this record.
  if (merges(name) && !e.pending.has(key) && !e.bases.has(key)) {
    const known = e.sealed.get(scope)?.get(`${name}|${id}`);
    if (known) {
      const body = await noteBody(e, known);
      const current = e.sealed.get(scope)?.get(`${name}|${id}`);
      if (engine !== e || nonceOf(current?.sealed) !== nonceOf(known.sealed)) throw new Error('note changed');
      if (!e.bases.has(key)) e.bases.set(key, body);
    }
  }
  const base = payload.deleted && !forget ? null : e.bases.get(key);
  e.pending.set(key, (e.pending.get(key) ?? 0) + 1);
  e.sealing.set(key, (e.sealing.get(key) ?? 0) + 1);
  const text = JSON.stringify(payload);
  let docs = e.docs.get(name);
  if (!docs) e.docs.set(name, (docs = new Map()));
  if (payload.deleted) docs.delete(`${scope}|${id}`);
  else docs.set(`${scope}|${id}`, normalizeDoc(name, { ...JSON.parse(text).document, id, _space: space, _from: space }));
  emit(e, name);
  // One at a time, so that copies saved in a row are sent in that order.
  const queued = e.writing.then(async () => {
    try {
      const sealed = await sealer.seal(JSON.parse(text), path);
      if (engine !== e) throw new Error('locked');
      const { head, preview } = name === 'notes' && payload.document
        ? await sealHead(normalizeDoc(name, { ...JSON.parse(text).document, id }) as NoteDoc, sealer, path, sealed.nonce) : {};
      if (engine !== e) throw new Error('locked');
      const record: SealedRecord = { scope, coll: name, id, sealed: head && e.cache ? { nonce: sealed.nonce, head } : sealed };
      let records = e.sealed.get(scope);
      if (!records) e.sealed.set(scope, (records = new Map()));
      records.set(`${name}|${id}`, record);
      const w: Write = {
        scope: space ?? 'me', coll: name, id, sealed, head, preview, by: e.tab,
        ...(movedTo === undefined ? {} : { after: movedTo ?? 'me' }), ...(base === undefined ? {} : { base }), ...(forget ? { forget } : {}),
        ...(name === 'docs' && payload.document && !payload.document.attachment ? { text: true } : {}),
      };
      if (e.cache) {
        await e.cache.queue([w]);
        await e.cache.put([{ ...record, body: head ? sealed : undefined }]).catch(() => { record.sealed = sealed; });
      } else memoryOutbox(e).push(w);
    } finally {
      const left = (e.sealing.get(key) ?? 1) - 1;
      if (left > 0) e.sealing.set(key, left);
      else e.sealing.delete(key);
    }
  });
  e.writing = queued.catch(() => {});
  await queued;
  void pull(e);
}

/** Fields kept only on this device (`_space`, `_from`, …) never go into the sealed record. */
const stored = (record: Record<string, unknown>) =>
  Object.fromEntries(Object.entries(record).filter(([k]) => !k.startsWith('_')));

const target = (record: Doc) => (typeof record._space === 'string' && record._space ? record._space : null);
const origin = (record: Doc) => (record._from === undefined ? undefined : typeof record._from === 'string' ? record._from : null);

/**
 * Saves a record where `_space` says (null: private); it shows at once and reaches the
 * server as soon as it can. A record whose `_space` differs from where it was read is
 * moved: written at the new place, then removed at the old one.
 */
export async function save<T extends Doc>(name: Collection, record: T): Promise<void> {
  const now = new Date().toISOString();
  if (name === 'notes' && record._lazy) {
    const full = await loadNote(record as Doc as NoteDoc);
    record = { ...full, ...record, content: full.content, _lazy: undefined };
  }
  const document = stored({ ...record, created_at: record.created_at || now, updated_at: now });
  const to = target(record);
  const from = origin(record);
  await write(name, record.id, { deleted: false, document }, to);
  if (from !== undefined && from !== to) {
    await write(name, record.id, { deleted: true }, from, { movedTo: to });
    // Its comments go where it goes.
    await Promise.all(commentsAbout(name, record.id).filter((c) => target(c) !== to).map((c) => save('comments', { ...c, _space: to })));
  }
  // Saved again (an undo, a restore, an import): its trash copy would only restore a duplicate.
  if (!NOT_TRASHED.has(name)) await dropTrashCopy(name, record.id);
}

const commentsAbout = (name: Collection, id: string) =>
  name === 'notes' || name === 'plans' ? snapshot('comments').filter((c) => c.on === name && c.record_id === id) : [];

/** Where a record lives: where it was read, else where it is meant to go (private when unknown). */
const located = (record: Doc | null) => (record ? (origin(record) ?? target(record)) : null);

/** This account's current copy of a record, if it is showing. */
function currentRecord(name: Collection, id: string): Doc | null {
  const uid = currentUid();
  if (!engine || engine.uid !== uid) return null;
  return visible(engine, name).find((d) => d.id === id) ?? null;
}

/**
 * Removes a record from where it was read. A copy goes to the trash first (except for trash
 * entries themselves and quick captures), so it can be restored for TRASH_DAYS days.
 */
export async function remove(name: Collection, id: string, record: Doc | null = null): Promise<void> {
  let found = record ?? currentRecord(name, id);
  if (name === 'notes' && found?._lazy) found = await loadNote(found as NoteDoc);
  const from = located(found);
  if (found && !NOT_TRASHED.has(name)) await keepInTrash(name, found, from);
  await write(name, id, { deleted: true }, from);
}

/** Removes a record without keeping a copy in the trash. A note's earlier versions go with it. */
export async function removeForever(name: Collection, id: string, record: Doc | null = null) {
  const from = located(record ?? currentRecord(name, id));
  await write(name, id, { deleted: true }, from, { forget: name === 'notes' || name === 'docs' });
  const entry = record as TrashDoc | null;
  if (name !== 'trash' || !entry) return;
  if (entry.coll === 'notes' || entry.coll === 'docs') await forgetVersions(entry.coll, entry.record_id, entry.space);
  // Comments wait with a deleted record in case it is put back; now it cannot be.
  if (!currentRecord(entry.coll, entry.record_id)) {
    await Promise.all(commentsAbout(entry.coll, entry.record_id).map((c) => write('comments', c.id, { deleted: true }, located(c))));
  }
}

/** Has the server drop the versions of a note that is deleted there; one that was put back keeps them. */
async function forgetVersions(coll: 'notes' | 'docs', id: string, space: string | null) {
  const e = engine;
  const known = e?.sealed.get(space ? `s:${space}` : `u:${e.uid}`)?.get(`${coll}|${id}`)?.sealed as Record<string, unknown> | undefined;
  if (!e || !cipher || !known) return;
  const opening = space
    ? openSpaceRecord<{ deleted?: boolean }>(space, known, paths.space(space, coll, id))
    : cipher.open<{ deleted?: boolean }>(known, paths.record(e.uid, coll, id));
  const payload = await opening.catch(() => null);
  if (payload?.deleted) await write(coll, id, { deleted: true }, space, { forget: true });
}

// Earlier versions of a note, kept by the server (sealed, like the note)

type Version<T> = { ver: number; space: string | null; by: string; at: string; note: T };
export type NoteVersion = Version<NoteDoc>;

/** A page of a note's versions in one place, newest first; `before` is the last one of the page before. */
export const noteVersions = (id: string, space: string | null, before?: number) =>
  recordVersions<NoteDoc>('notes', id, space, before);

export async function recordVersions<T extends Doc>(coll: 'notes' | 'docs', id: string, space: string | null, before?: number) {
  const uid = currentUid();
  if (!cipher || !uid) throw new Error('locked');
  const res = await api<{ versions: { ver: number; uid: string; at: number; sealed: Record<string, unknown> }[]; more: boolean }>(
    'GET', `/api/history/${coll === 'docs' ? 'docs/' : ''}${space ?? 'me'}/${id}${before === undefined ? '' : `?c=${before}`}`);
  const e = engine;
  if (!e || e.uid !== uid) throw new Error('locked');
  const opened = await Promise.all(res.versions.map(async (v): Promise<Version<T> | null> => {
    const note = await openRecord(e, { scope: space ? `s:${space}` : `u:${uid}`, coll, id, sealed: v.sealed });
    return note && { ver: v.ver, space, by: v.uid, at: note.updated_at, note: note as T };
  }));
  // Deletions, and versions from before this account had the space's key, are left out.
  return { versions: opened.filter((v) => v !== null), last: res.versions.at(-1)?.ver, more: res.more };
}

// Trash

const NOT_TRASHED = new Set<Collection>(['trash', 'captures', 'comments', 'snoozes']);

/** A deleted record kept privately for a while; its id is derived from the original so a re-delete replaces it. */
export type TrashDoc = Doc & {
  coll: Collection;
  record_id: string;
  space: string | null;
  title: string;
  document: Record<string, unknown>;
  deleted_at: string;
};

// Server ids allow only [A-Za-z0-9_-]; collection names contain no '-', so this stays unambiguous.
export const trashId = (name: Collection, id: string) => `${name}-${id}`;

async function keepInTrash(name: Collection, record: Doc, space: string | null) {
  const now = new Date().toISOString();
  const document = stored(record);
  const entry = {
    id: trashId(name, record.id),
    created_at: now,
    updated_at: now,
    coll: name,
    record_id: record.id,
    space,
    title: trashLabel(document),
    document,
    deleted_at: now,
  };
  await write('trash', entry.id, { deleted: false, document: entry });
}

async function dropTrashCopy(name: Collection, id: string) {
  const uid = currentUid();
  const key = trashId(name, id);
  if (!uid || !engine || engine.uid !== uid || !engine.docs.get('trash')?.has(`u:${uid}|${key}`)) return;
  await write('trash', key, { deleted: true });
}

const DEFAULTS: Record<Collection, Record<string, unknown>> = {
  notes: { title: '', content: '', kind: 'note', is_done: false, is_pinned: false, due_at: null, tags: [], has_audio: false },
  shopping: { checked: false, category: 'other', quantity: null, unit: null },
  expenses: { currency: 'TRY', category: 'other', note: '' },
  recipes: { source_url: null, image_url: null, servings: null, total_time_minutes: null, instructions: [], notes: '', customized: false },
  fridge: {},
  captures: {},
  plans: {},
  counters: {},
  habits: {},
  budgets: {},
  meals: {},
  templates: {},
  docs: {},
  trash: {},
  focus: {},
  comments: {},
  snoozes: {},
  products: {},
  layouts: {},
};

/** Every collection there is. */
export const collections = Object.keys(DEFAULTS) as Collection[];

/** A new record with the phone's defaults (`LocalStore._defaults`), in the module's default space. */
export function draft<T extends Doc>(name: Collection, fields: Partial<T> = {}): T {
  const extra = name === 'expenses' ? { spent_at: new Date().toISOString() } : {};
  return { ...DEFAULTS[name], ...extra, id: newId(), created_at: '', updated_at: '', _space: defaultSpace(name), ...fields } as unknown as T;
}
