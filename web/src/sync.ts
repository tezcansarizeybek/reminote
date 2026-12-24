// Records for the web (and phone) client. Sign-in is Firebase Auth; the records live on
// Reminote's own server (rust/api), sealed here before they leave: private records under
// the account key, shared ones under their space's key. The sealing paths are the ones the
// Firestore version used (users/{uid}/{collection}/{id}, spaces/{sid}/...), so data copied
// over from Firestore opens unchanged.

import { isNative, nativeGoogleIdToken, nativeSignOut } from './native';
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

export type Account = { uid: string; email: string | null; migrated: number; progress: number | null; admin: boolean; ai: boolean };
let account: Account | null = null;
/** What the server says about this account (AI access, admin), once known. */
export const serverAccount = () => account;

/**
 * Copies the account's data over from Firestore once. The server does the copying with
 * this sign-in, under Firestore's own rules; `onProgress` gets a percentage.
 */
export async function ensureMigrated(user: User, onProgress: (percent: number) => void) {
  const flag = migratedName(user.uid);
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
  | 'counters' | 'habits' | 'budgets' | 'meals' | 'templates' | 'docs' | 'trash' | 'focus';
export type Doc = { id: string; created_at: string; updated_at: string; [field: string]: unknown };

export const activeCipher = () => cipher;
export const currentUid = () => auth.currentUser?.uid ?? null;

// Shared spaces (filled in by spaces.ts)

/** A space this account can open: its modules and every key version it holds. */
export type SpaceAccess = {
  id: string;
  name: string;
  modules: Partial<Record<Collection, boolean>>;
  version: number;
  ciphers: Map<number, SyncCipher>;
};
const spaceAccess = new Map<string, SpaceAccess>();

export const openSpaces = () => [...spaceAccess.values()];
export const spaceName = (id: string | null | undefined) => (id ? spaceAccess.get(id)?.name ?? '' : '');
/** Spaces a new record of `name` can go to (those that share the module and whose current key we hold). */
export const spacesFor = (name: Collection) =>
  openSpaces().filter((s) => s.modules[name] && s.ciphers.has(s.version));
// Where new records go
// Notes, tasks and plans start private; household lists (fridge, shopping, expenses, recipes) go to the
// first space that shares them. The user can pick per module; a screen showing one space (the notes
// tabs) sends new records there while it is open.
const PERSONAL_FIRST = new Set<Collection>(['notes', 'plans', 'captures', 'counters', 'habits', 'templates', 'docs', 'trash', 'focus']);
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
  if (engine) void reopenSpaces(engine);
}

const spaceListeners = new Set<() => void>();
/** Called when the server says spaces, invitations or keys changed. */
export function onSpaceNews(cb: () => void) {
  spaceListeners.add(cb);
  return () => spaceListeners.delete(cb);
}

async function openSpaceRecord(space: string, sealed: Record<string, unknown>, path: string) {
  const access = spaceAccess.get(space);
  if (!access) throw new Error('no key');
  // Newest key first: records not yet re-sealed after a rotation open with an older one.
  const versions = [...access.ciphers.keys()].sort((a, b) => b - a);
  for (const v of versions) {
    try {
      return await access.ciphers.get(v)!.open(sealed, path);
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
        const payload = await c.open(r.sealed as Record<string, unknown>, path);
        writes.push({ scope: space, coll: r.coll, id: r.id, sealed: await fresh.seal(payload, path) });
        break;
      } catch {
        // Sealed with another version.
      }
    }
  }
  for (let i = 0; i < writes.length; i += 100) await api('POST', '/api/write', { writes: writes.slice(i, i + 100) });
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
};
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
  };
  engine = e;
  void (async () => {
    try {
      e.cache = await openCache(uid);
      const { records, cursors } = await e.cache.load();
      if (engine !== e) return;
      e.cursors = cursors;
      await applyRecords(e, records, false);
      // A device that has synced before shows its copy at once.
      if (cursors.get(`u:${uid}`)) markReady(e);
    } catch (err) {
      console.warn('Local copy unavailable', err);
    }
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

function onlineFlush() {
  if (engine) void pull(engine);
}

/** Pull-to-refresh: send waiting writes and fetch what changed, now. */
export const refreshNow = () => (engine ? pull(engine) : Promise.resolve());

/** Sends what is waiting and tells how many records are still only on this device. */
export async function unsent(): Promise<number> {
  if (!engine) return 0;
  await pull(engine);
  return (await engine.cache?.pending())?.length ?? memoryOutbox(engine).length;
}

function stopEngine() {
  if (!engine) return;
  engine.stopListening();
  engine.cache?.close();
  window.removeEventListener('online', onlineFlush);
  engine = null;
}

function markReady(e: Engine) {
  if (e.ready) return;
  e.ready = true;
  (Object.keys(DEFAULTS) as Collection[]).forEach((c) => emit(e, c));
}

/** Opens records and files them under their collection; returns the collections that changed. */
async function applyRecords(e: Engine, records: SealedRecord[], fromServer: boolean) {
  const opened = await Promise.all(records.map((r) => openRecord(e, r)));
  const changed = new Set<Collection>();
  records.forEach((r, i) => {
    const key = recKey(r.scope, r.coll, r.id);
    if (fromServer && e.pending.has(key)) return;
    let scope = e.sealed.get(r.scope);
    if (!scope) e.sealed.set(r.scope, (scope = new Map()));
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
async function openRecord(e: Engine, r: SealedRecord): Promise<Doc | null> {
  const sealed = r.sealed as Record<string, unknown>;
  const space = r.scope.startsWith('s:') ? r.scope.slice(2) : null;
  let payload: { deleted?: boolean; document?: Record<string, unknown> };
  try {
    if (space) payload = await openSpaceRecord(space, sealed, paths.space(space, r.coll, r.id));
    else if (cipher) payload = await cipher.open(sealed, paths.record(e.uid, r.coll, r.id));
    else return null;
  } catch {
    return null; // A record this key cannot open is skipped, like on the phone.
  }
  if (payload.deleted || !payload.document) return null;
  return normalizeDoc(r.coll as Collection, { ...payload.document, id: r.id, _space: space, _from: space });
}

async function reopenSpaces(e: Engine) {
  const records = [...e.sealed.entries()].filter(([s]) => s.startsWith('s:')).flatMap(([, m]) => [...m.values()]);
  await applyRecords(e, records, false);
  (Object.keys(DEFAULTS) as Collection[]).forEach((c) => emit(e, c));
}

function visible(e: Engine, coll: Collection): Doc[] {
  // A record moving between spaces can briefly exist in both: keep the newest copy.
  const byId = new Map<string, Doc>();
  e.docs.get(coll)?.forEach((d) => {
    const space = d._space as string | null;
    if (space && !spaceAccess.get(space)?.modules[coll]) return;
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
    do {
      e.again = false;
      await flush(e);
      let more = true;
      while (more && engine === e) {
        const c = [...e.cursors].map(([s, n]) => `${s}:${n}`).join(',');
        const res = await api<{ scopes: Record<string, { seq: number; more: boolean; records: Omit<SealedRecord, 'scope'>[] }> }>(
          'GET',
          `/api/sync?c=${encodeURIComponent(c)}`,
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
          const records = page.records.map((r) => ({ scope, coll: r.coll, id: r.id, sealed: r.sealed }));
          if (records.length) await applyRecords(e, records, true);
          if (page.seq !== (e.cursors.get(scope) ?? 0) || records.length) {
            e.cursors.set(scope, page.seq);
            await e.cache?.apply(scope, records, page.seq).catch(() => {});
          }
          if (page.more) more = true;
        }
      }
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

function flush(e: Engine): Promise<void> {
  if (e.flushing) return e.flushing;
  e.flushing = (async () => {
    const waiting = (await e.cache?.pending()) ?? memoryOutbox(e).map((w, key) => ({ key, write: w }));
    let i = 0;
    while (i < waiting.length && engine === e) {
      const batch: typeof waiting = [];
      let bytes = 0;
      while (i < waiting.length && batch.length < 200) {
        const size = JSON.stringify(waiting[i].write.sealed).length;
        if (batch.length && bytes + size > MAX_BATCH_BYTES) break;
        batch.push(waiting[i++]);
        bytes += size;
      }
      try {
        await api('POST', '/api/write', { writes: batch.map((b) => b.write) });
      } catch (err) {
        // Kept for later unless the server refused them for good (no access any more, …).
        if (!(err instanceof ApiError) || err.status >= 500 || [401, 408, 429].includes(err.status)) throw err;
        console.warn('Write refused', err);
      }
      if (e.cache) await e.cache.unqueue(batch.map((b) => b.key));
      else memoryOutbox(e).splice(0, batch.length);
      for (const b of batch) {
        const key = recKey(b.write.scope === 'me' ? `u:${e.uid}` : `s:${b.write.scope}`, b.write.coll, b.write.id);
        const left = (e.pending.get(key) ?? 1) - 1;
        if (left > 0) e.pending.set(key, left);
        else e.pending.delete(key);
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

/** Seals a record, shows it here at once, and sends it (now, or when back online). */
async function write(name: Collection, id: string, payload: unknown, space: string | null = null) {
  const uid = currentUid();
  if (!cipher || !uid) throw new Error('locked');
  let sealer: SyncCipher;
  let path: string;
  if (space) {
    const access = spaceAccess.get(space);
    const current = access?.ciphers.get(access.version);
    if (!current) throw new Error('space locked');
    sealer = current;
    path = paths.space(space, name, id);
  } else {
    sealer = cipher;
    path = paths.record(uid, name, id);
  }
  const sealed = await sealer.seal(payload, path);
  const e = startEngine(uid);
  const scope = space ? `s:${space}` : `u:${uid}`;
  const record: SealedRecord = { scope, coll: name, id, sealed };
  const key = recKey(scope, name, id);
  e.pending.set(key, (e.pending.get(key) ?? 0) + 1);
  await applyRecords(e, [record], false);
  const w: Write = { scope: space ?? 'me', coll: name, id, sealed };
  if (e.cache) {
    await e.cache.queue([w]);
    void e.cache.put([record]).catch(() => {});
  } else memoryOutbox(e).push(w);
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
  const document = stored({ ...record, created_at: record.created_at || now, updated_at: now });
  const to = target(record);
  const from = origin(record);
  await write(name, record.id, { deleted: false, document }, to);
  if (from !== undefined && from !== to) await write(name, record.id, { deleted: true }, from);
  // Saved again (an undo, a restore, an import): its trash copy would only restore a duplicate.
  if (!NOT_TRASHED.has(name)) await dropTrashCopy(name, record.id);
}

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
  const found = record ?? currentRecord(name, id);
  const from = located(found);
  if (found && !NOT_TRASHED.has(name)) await keepInTrash(name, found, from);
  await write(name, id, { deleted: true }, from);
}

/** Removes a record without keeping a copy in the trash. */
export const removeForever = (name: Collection, id: string, record: Doc | null = null) =>
  write(name, id, { deleted: true }, located(record ?? currentRecord(name, id)));

// Trash

const NOT_TRASHED = new Set<Collection>(['trash', 'captures']);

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
  await write('trash', entry.id, { deleted: false, document: entry }, null);
}

async function dropTrashCopy(name: Collection, id: string) {
  const uid = currentUid();
  const key = trashId(name, id);
  if (!uid || !engine || engine.uid !== uid || !engine.docs.get('trash')?.has(`u:${uid}|${key}`)) return;
  await write('trash', key, { deleted: true }, null);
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
};

/** Every collection there is. */
export const collections = Object.keys(DEFAULTS) as Collection[];

/** A new record with the phone's defaults (`LocalStore._defaults`), in the module's default space. */
export function draft<T extends Doc>(name: Collection, fields: Partial<T> = {}): T {
  const extra = name === 'expenses' ? { spent_at: new Date().toISOString() } : {};
  return { ...DEFAULTS[name], ...extra, id: newId(), created_at: '', updated_at: '', _space: defaultSpace(name), ...fields } as unknown as T;
}
