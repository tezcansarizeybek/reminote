// Shared spaces: a family or a team shares chosen modules (notes and tasks, fridge,
// shopping, expenses, planning). Everything stays end-to-end encrypted: each space has
// its own key, wrapped for every member with their X25519 public key (crypto.ts).
// The server (rust/api) keeps the spaces, who belongs to them and the wrapped keys:
//   identity (sealed with the account key)  /api/me/docs
//   profiles {email -> uid, public_key}      /api/profile, /api/profiles/:email
//   spaces and invitations                   /api/state, /api/spaces/...
//   space keys {uid -> {version: wrap}}      /api/spaces/:sid/keys/:uid

import type { User } from 'firebase/auth';
import { api, ApiError } from './api';
import { SyncCipher, generateIdentity, generateRecoveryKey, unwrapSpaceKey, wrapSpaceKey, type Identity } from './crypto';
import { activeCipher, newId, onSpaceNews, paths, resealSpace, setSpaceAccess, type Collection, type SpaceAccess } from './sync';

export const SHAREABLE = ['notes', 'fridge', 'shopping', 'expenses', 'plans', 'budgets', 'meals', 'docs'] as const;
export type Shareable = (typeof SHAREABLE)[number];

export type FileRole = 'view' | 'comment' | 'edit';
export type Space = {
  roles?: Record<string, FileRole>;
  id: string;
  name: string;
  owner: string;
  members: string[];
  member_emails: string[];
  invited: string[];
  modules: Partial<Record<Shareable, boolean>>;
  key_version: number;
  /** Whether this account holds the current key (a new member waits until someone online wraps it). */
  ready: boolean;
};

let me: { uid: string; email: string } | null = null;
let identity: Identity | null = null;
let mine: Space[] = [];
let invitations: Space[] = [];
const access = new Map<string, Map<number, SyncCipher>>();
/** Unwrapped keys by the wrap they came from, so a refresh does not redo the key agreement. */
const opened = new Map<string, SyncCipher>();
let stopNews: (() => void) | null = null;
let generation = 0;
const listeners = new Set<() => void>();

export const spaces = () => mine;
export const pendingInvitations = () => invitations;
export const myUid = () => me?.uid ?? null;

export function onSpaces(cb: () => void) {
  listeners.add(cb);
  return () => listeners.delete(cb);
}
const changed = () => listeners.forEach((l) => l());

const toSpace = (s: Omit<Space, 'ready'>): Space => ({ ...s, ready: false });

/** The last answer kept on this device, so shared records open offline too (cleared at sign-out). */
export const spacesCacheName = (uid: string) => `remi.spaces.v1.${uid}`;
export const identityCacheName = (uid: string) => `remi.identity.v1.${uid}`;
async function cached<T>(name: string, load: () => Promise<T>): Promise<T> {
  try {
    const value = await load();
    localStorage.setItem(name, JSON.stringify(value));
    return value;
  } catch (e) {
    const kept = localStorage.getItem(name);
    if (!kept || (e instanceof ApiError && e.status < 500)) throw e;
    return JSON.parse(kept) as T;
  }
}

/** Starts after the account key is open: identity, profile, spaces and invitations. */
export async function startSpaces(user: User) {
  stopSpaces();
  const email = user.email?.trim().toLowerCase();
  if (!email) return;
  const run = ++generation;
  me = { uid: user.uid, email };
  // News from the server also retries a start that failed (offline at first, say).
  stopNews = onSpaceNews(() => void boot(run));
  await boot(run);
}

async function boot(run: number) {
  if (run !== generation || !me) return;
  if (!identity) {
    const uid = me.uid;
    try {
      const loaded = await loadIdentity(uid);
      if (run !== generation) return;
      identity = loaded;
    } catch (e) {
      console.warn('Shared spaces unavailable', e);
      return;
    }
    void api('PUT', '/api/profile', { public_key: identity.public }).catch(() => {});
  }
  await refresh(run);
}

export function stopSpaces() {
  generation++;
  stopNews?.();
  stopNews = null;
  access.clear();
  opened.clear();
  mine = [];
  invitations = [];
  identity = null;
  me = null;
}

async function loadIdentity(uid: string): Promise<Identity> {
  const cipher = activeCipher();
  if (!cipher) throw new Error('locked');
  const path = paths.identity(uid);
  const { identity: existing } = await cached(identityCacheName(uid), () =>
    api<{ identity: { sealed: Record<string, unknown> } | null }>('GET', '/api/me/docs').then((d) => ({ identity: d.identity })),
  );
  if (existing) return cipher.open<Identity>(existing.sealed, path);
  const fresh = await generateIdentity();
  const sealed = await cipher.seal(fresh, path);
  try {
    await api('PUT', '/api/me/docs/identity', { data: { sealed }, create: true });
    return fresh;
  } catch (e) {
    // Another device made one at the same moment: the first one wins.
    if (!(e instanceof ApiError) || e.status !== 409) throw e;
    const { identity: now } = await api<{ identity: { sealed: Record<string, unknown> } }>('GET', '/api/me/docs');
    return cipher.open<Identity>(now.sealed, path);
  }
}

let refreshing: Promise<void> | null = null;
let refreshAgain = false;

/** Fetches spaces, invitations and this account's keys, and opens the keys. */
function refresh(run: number): Promise<void> {
  if (refreshing) {
    refreshAgain = true;
    return refreshing;
  }
  refreshing = (async () => {
    do {
      refreshAgain = false;
      if (!me) return;
      const state = await cached(spacesCacheName(me.uid), () =>
        api<{
          spaces: Omit<Space, 'ready'>[];
          invitations: Omit<Space, 'ready'>[];
          keys: Record<string, Record<string, Record<string, unknown>>>;
        }>('GET', '/api/state'),
      );
      if (run !== generation || !me || !identity) return;
      const uid = me.uid;
      access.clear();
      for (const s of state.spaces) {
        const ciphers = new Map<number, SyncCipher>();
        for (const [v, wrap] of Object.entries(state.keys[s.id] ?? {})) {
          const id = `${s.id}|${v}|${JSON.stringify(wrap)}`;
          let c = opened.get(id);
          if (!c) {
            const key = await unwrapSpaceKey(wrap, identity, { space: s.id, uid, version: Number(v) }).catch(() => null);
            if (!key) continue;
            c = await SyncCipher.fromRecoveryKey(key);
            opened.set(id, c);
          }
          ciphers.set(Number(v), c);
        }
        if (ciphers.size) access.set(s.id, ciphers);
      }
      mine = state.spaces.map(toSpace).sort((a, b) => a.name.localeCompare(b.name));
      invitations = state.invitations.map(toSpace);
      publish();
    } while (refreshAgain && run === generation);
  })()
    .catch((e) => console.warn('Shared spaces unavailable', e))
    .finally(() => {
      refreshing = null;
    });
  return refreshing;
}

export function fileRole(s: Space): FileRole | undefined {
  if (!s.roles) return undefined;
  if (s.owner === me?.uid) return 'edit';
  const index = s.members.indexOf(me?.uid ?? '');
  return s.roles[s.member_emails[index]] ?? 'view';
}

function publish() {
  mine = mine.map((s) => ({ ...s, ready: access.get(s.id)?.has(s.key_version) ?? false }));
  const list: SpaceAccess[] = mine
    .filter((s) => access.get(s.id)?.size)
    .map((s) => ({ id: s.id, name: s.name, role: fileRole(s), modules: s.modules, version: s.key_version, ciphers: access.get(s.id)! }));
  setSpaceAccess(list);
  changed();
  // Whoever holds the current key wraps it for members (and invited people) still waiting.
  for (const s of mine) if (s.ready) void wrapForWaiting(s).catch(() => {});
}

const busy = new Set<string>();

type Profile = { uid: string; public_key: string };
const profile = (email: string) =>
  api<Profile>('GET', `/api/profiles/${encodeURIComponent(email)}`).catch(() => null);

const putKey = (space: string, uid: string, email: string, version: number, wrap: unknown) =>
  api('PUT', `/api/spaces/${space}/keys/${uid}`, { email, versions: { [version]: wrap } });

async function wrapForWaiting(space: Space) {
  if (space.roles && space.owner !== me?.uid) return;
  if (busy.has(space.id)) return;
  busy.add(space.id);
  try {
    const keys = access.get(space.id);
    if (!keys?.has(space.key_version)) return;
    // Binary metadata and version history can still be sealed with a previous key.
    // A rotation being prepared must never reach the member about to be removed.
    const versions = space.roles ? [...keys.keys()].filter((v) => v <= space.key_version) : [space.key_version];
    const have = await api<Record<string, number[]>>('GET', `/api/spaces/${space.id}/keys`);
    const people = [
      ...space.members.map((uid, i) => ({ uid, email: space.member_emails[i] })),
      ...(space.roles ? [] : space.invited).map((email) => ({ uid: '', email })),
    ];
    for (const person of people) {
      if (!person.email) continue;
      if (person.uid && versions.every((v) => have[person.uid]?.includes(v))) continue;
      const p = await profile(person.email);
      if (!p || typeof p.public_key !== 'string') continue;
      const uid = person.uid || p.uid;
      if (person.uid && p.uid !== person.uid) continue;
      for (const version of versions) {
        if (have[uid]?.includes(version)) continue;
        const wrap = await wrapSpaceKey(keys.get(version)!.recoveryKey, p.public_key, { space: space.id, uid, version });
        await putKey(space.id, uid, person.email, version, wrap);
      }
    }
  } finally {
    busy.delete(space.id);
    // Acceptance can arrive during the previous key lookup.
    const latest = mine.find((s) => s.id === space.id);
    if (latest?.roles && latest.ready && latest.members.some((uid) => !space.members.includes(uid))) {
      void wrapForWaiting(latest).catch(() => {});
    }
  }
}

// Actions

function requireMe() {
  if (!me || !identity) throw new Error('signed-out');
  return { ...me, identity };
}

const again = () => void refresh(generation);

export async function createSpace(name: string, modules: Partial<Record<Shareable, boolean>>) {
  const { uid, identity: id } = requireMe();
  const sid = newId();
  const key = generateRecoveryKey();
  const wrap = await wrapSpaceKey(key, id.public, { space: sid, uid, version: 1 });
  await api('POST', '/api/spaces', { id: sid, name: name.trim(), modules, versions: { 1: wrap } });
  again();
  return sid;
}

export async function createFileShare(): Promise<Space> {
  const { uid, identity: id } = requireMe();
  const sid = newId();
  const key = generateRecoveryKey();
  const wrap = await wrapSpaceKey(key, id.public, { space: sid, uid, version: 1 });
  // Space names are public to the service. Keep the actual path inside the sealed records.
  const created = await api<Space>('POST', '/api/spaces', {
    id: sid, name: 'Files · ' + sid.slice(0, 6), file_share: true, versions: { 1: wrap },
  });
  if (!created.roles) throw new Error('File sharing unavailable');
  await refresh(generation);
  const space = mine.find((s) => s.id === sid && s.ready && s.roles);
  if (!space || me?.uid !== uid) throw new Error('Space locked');
  return space;
}

export async function renameSpace(space: Space, name: string) {
  await api('PATCH', `/api/spaces/${space.id}`, { name: name.trim() });
  again();
}

export async function setModules(space: Space, modules: Partial<Record<Shareable, boolean>>) {
  await api('PATCH', `/api/spaces/${space.id}`, { modules });
  again();
}

export async function invite(space: Space, address: string, role: FileRole = 'view') {
  const email = address.trim().toLowerCase();
  if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) throw new Error('invalid-email');
  if (space.member_emails.includes(email) || space.invited.includes(email)) return;
  await api('POST', `/api/spaces/${space.id}/invite`, { email, role });
  await wrapForWaiting({ ...space, invited: [...space.invited, email] }).catch(() => {});
  again();
}

export async function withdrawInvite(space: Space, email: string) {
  await api('POST', `/api/spaces/${space.id}/withdraw`, { email });
  again();
}

export async function acceptInvitation(space: Space) {
  requireMe();
  await api('POST', `/api/spaces/${space.id}/accept`);
  again();
}

export async function declineInvitation(space: Space) {
  requireMe();
  await api('POST', `/api/spaces/${space.id}/decline`);
  again();
}

export async function leaveSpace(space: Space) {
  requireMe();
  await api('POST', `/api/spaces/${space.id}/leave`);
  again();
}

/** Removes a member (owner only) and rotates the key so later records are sealed with a new one. */
export async function removeMember(space: Space, uid: string) {
  requireMe();
  const old = access.get(space.id)?.get(space.key_version);
  if (!old) throw new Error('space locked');
  const index = space.members.indexOf(uid);
  if (index < 0 || uid === space.owner) return;
  const members = space.members.filter((_, i) => i !== index);
  const emails = space.member_emails.filter((_, i) => i !== index);
  const version = space.key_version + 1;
  const key = generateRecoveryKey();
  for (let i = 0; i < members.length; i++) {
    const p = await profile(emails[i]);
    if (!p || p.uid !== members[i]) continue;
    const wrap = await wrapSpaceKey(key, p.public_key, { space: space.id, uid: members[i], version });
    await putKey(space.id, members[i], emails[i], version, wrap);
  }
  await api('POST', `/api/spaces/${space.id}/remove`, { uid, key_version: version });
  const fresh = await SyncCipher.fromRecoveryKey(key);
  void resealSpace(space.id, fresh).catch((e) => console.warn('Re-sealing paused', e));
  again();
}

/** Deletes a space (owner only). Members lose access to its records. */
export async function deleteSpace(space: Space) {
  requireMe();
  await api('DELETE', `/api/spaces/${space.id}`);
  again();
}

export const isShareable = (name: Collection): name is Shareable => (SHAREABLE as readonly string[]).includes(name);
