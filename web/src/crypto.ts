// Envelope format shared with the earlier Flutter app (records it wrote still open):
// AES-256-GCM, 12-byte nonce, 16-byte tag stored apart from the ciphertext,
// associated data = JSON ["reminote.firestore.v1", documentPath].

export type Envelope = { v: 1; nonce: string; ciphertext: string; tag: string };
export type PasswordWrap = Envelope & { iterations: number; salt: string };

const PURPOSE = 'reminote.firestore.v1';
const WRAP_PURPOSE = 'reminote.key-wrap.v1';
const WRAP_ITERATIONS = 120000;
type Bytes = Uint8Array<ArrayBuffer>;
const enc = new TextEncoder();
const dec = new TextDecoder();

const b64 = (bytes: Bytes) => {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
};
const unb64 = (value: unknown): Bytes => {
  if (typeof value !== 'string') throw new Error('Invalid encrypted field');
  return Uint8Array.from(atob(value), (c) => c.charCodeAt(0));
};

export function generateRecoveryKey(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  return b64(bytes).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function decodeRecoveryKey(value: string): Bytes {
  const plain = value.trim();
  if (!/^[A-Za-z0-9_-]{43}$/.test(plain)) throw new Error('Invalid recovery key');
  return unb64(plain.replace(/-/g, '+').replace(/_/g, '/') + '=');
}

async function seal(key: CryptoKey, plain: Bytes, aad: Bytes): Promise<Envelope> {
  const nonce = crypto.getRandomValues(new Uint8Array(12));
  const out = new Uint8Array(
    await crypto.subtle.encrypt({ name: 'AES-GCM', iv: nonce, additionalData: aad, tagLength: 128 }, key, plain),
  );
  return {
    v: 1,
    nonce: b64(nonce),
    ciphertext: b64(out.subarray(0, out.length - 16)),
    tag: b64(out.subarray(out.length - 16)),
  };
}

/** Throws when the key or associated data does not match. */
async function open(key: CryptoKey, box: Record<string, unknown>, aad: Bytes): Promise<Bytes> {
  const nonce = unb64(box.nonce);
  const tag = unb64(box.tag);
  const ciphertext = unb64(box.ciphertext);
  if (nonce.length !== 12 || tag.length !== 16 || ciphertext.length === 0) throw new Error('Invalid encrypted record');
  const joined = new Uint8Array(ciphertext.length + 16);
  joined.set(ciphertext);
  joined.set(tag, ciphertext.length);
  return new Uint8Array(
    await crypto.subtle.decrypt({ name: 'AES-GCM', iv: nonce, additionalData: aad, tagLength: 128 }, key, joined),
  );
}

export class SyncCipher {
  private readonly key: CryptoKey;
  readonly recoveryKey: string;

  private constructor(key: CryptoKey, recoveryKey: string) {
    this.key = key;
    this.recoveryKey = recoveryKey;
  }

  static async fromRecoveryKey(recoveryKey: string): Promise<SyncCipher> {
    const raw = decodeRecoveryKey(recoveryKey);
    const key = await crypto.subtle.importKey('raw', raw, 'AES-GCM', false, ['encrypt', 'decrypt']);
    return new SyncCipher(key, recoveryKey.trim());
  }

  private aad(path: string) {
    return enc.encode(JSON.stringify([PURPOSE, path]));
  }

  seal(data: unknown, path: string): Promise<Envelope> {
    return seal(this.key, enc.encode(JSON.stringify(data)), this.aad(path));
  }

  async open<T = Record<string, unknown>>(envelope: Record<string, unknown>, path: string): Promise<T> {
    if (envelope.v !== 1) throw new Error('Unknown encrypted record version');
    return JSON.parse(dec.decode(await open(this.key, envelope, this.aad(path)))) as T;
  }

  /** Raw bytes (attachment chunks), same envelope and associated data as records. */
  sealBytes(bytes: Bytes, path: string): Promise<Envelope> {
    return seal(this.key, bytes, this.aad(path));
  }

  async openBytes(envelope: Record<string, unknown>, path: string): Promise<Bytes> {
    if (envelope.v !== 1) throw new Error('Unknown encrypted record version');
    return open(this.key, envelope, this.aad(path));
  }

  makeVerifier(path: string) {
    return this.seal({ valid: true }, path);
  }

  async verify(envelope: Record<string, unknown>, path: string): Promise<boolean> {
    try {
      return (await this.open(envelope, path)).valid === true;
    } catch {
      return false;
    }
  }
}

async function passwordKey(email: string, password: string, salt: Bytes, iterations: number) {
  const base = await crypto.subtle.importKey('raw', enc.encode(password), 'PBKDF2', false, ['deriveKey']);
  const emailBytes = enc.encode(email.trim().toLowerCase());
  const nonce = new Uint8Array(salt.length + emailBytes.length);
  nonce.set(salt);
  nonce.set(emailBytes, salt.length);
  return crypto.subtle.deriveKey(
    { name: 'PBKDF2', hash: 'SHA-256', salt: nonce, iterations },
    base,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt'],
  );
}

export async function wrapWithPassword(
  recoveryKey: string,
  { email, password, uid }: { email: string; password: string; uid: string },
): Promise<PasswordWrap> {
  decodeRecoveryKey(recoveryKey);
  const salt = crypto.getRandomValues(new Uint8Array(16));
  const box = await seal(
    await passwordKey(email, password, salt, WRAP_ITERATIONS),
    enc.encode(recoveryKey.trim()),
    enc.encode(`${WRAP_PURPOSE}:${uid}`),
  );
  return { ...box, iterations: WRAP_ITERATIONS, salt: b64(salt) };
}

/** The account key, or null when the e-mail or password no longer matches. */
export async function unwrapWithPassword(
  wrap: Record<string, unknown>,
  { email, password, uid }: { email: string; password: string; uid: string },
): Promise<string | null> {
  const iterations = wrap.iterations;
  if (wrap.v !== 1 || typeof iterations !== 'number' || iterations < 10000 || iterations > 2000000) {
    throw new Error('Unknown key wrap');
  }
  try {
    const key = await passwordKey(email, password, unb64(wrap.salt), iterations);
    const plain = dec.decode(await open(key, wrap, enc.encode(`${WRAP_PURPOSE}:${uid}`)));
    decodeRecoveryKey(plain);
    return plain;
  } catch {
    return null;
  }
}

// Shared spaces
// Every account has an X25519 identity. A space key (same format as a recovery key)
// is wrapped for each member: an ephemeral X25519 exchange with the member's public
// key, HKDF-SHA256, then AES-256-GCM. Same as the earlier Flutter app.

export type Identity = { private: string; public: string };
export type KeyWrap = Envelope & { epk: string };

const SPACE_PURPOSE = 'reminote.space-key.v1';
const b64url = (bytes: Bytes) => b64(bytes).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const fromB64url = (value: string) => unb64(value.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (value.length % 4)) % 4));

export async function generateIdentity(): Promise<Identity> {
  const pair = (await crypto.subtle.generateKey({ name: 'X25519' }, true, ['deriveBits'])) as CryptoKeyPair;
  const jwk = await crypto.subtle.exportKey('jwk', pair.privateKey);
  return { private: b64(fromB64url(jwk.d!)), public: b64(fromB64url(jwk.x!)) };
}

const importPublic = (raw: Bytes) => crypto.subtle.importKey('raw', raw, { name: 'X25519' }, false, []);
const importPrivate = (identity: Identity) =>
  crypto.subtle.importKey(
    'jwk',
    { kty: 'OKP', crv: 'X25519', d: b64url(unb64(identity.private)), x: b64url(unb64(identity.public)) },
    { name: 'X25519' },
    false,
    ['deriveBits'],
  );

async function wrapKey(shared: ArrayBuffer, context: string) {
  const ikm = await crypto.subtle.importKey('raw', shared, 'HKDF', false, ['deriveKey']);
  return crypto.subtle.deriveKey(
    { name: 'HKDF', hash: 'SHA-256', salt: enc.encode(SPACE_PURPOSE), info: enc.encode(context) },
    ikm,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt'],
  );
}

const wrapContext = (space: string, uid: string, version: number) => `${space}:${uid}:${version}`;

/** Wraps a space key for one member (their `public_key` from `profiles`). */
export async function wrapSpaceKey(
  spaceKey: string,
  recipientPublic: string,
  { space, uid, version }: { space: string; uid: string; version: number },
): Promise<KeyWrap> {
  decodeRecoveryKey(spaceKey);
  const recipient = unb64(recipientPublic);
  if (recipient.length !== 32) throw new Error('Invalid public key');
  const eph = (await crypto.subtle.generateKey({ name: 'X25519' }, true, ['deriveBits'])) as CryptoKeyPair;
  const shared = await crypto.subtle.deriveBits({ name: 'X25519', public: await importPublic(recipient) }, eph.privateKey, 256);
  const context = wrapContext(space, uid, version);
  const box = await seal(await wrapKey(shared, context), enc.encode(spaceKey), enc.encode(`${SPACE_PURPOSE}:${context}`));
  const epk = new Uint8Array(await crypto.subtle.exportKey('raw', eph.publicKey));
  return { ...box, epk: b64(epk) };
}

/** The space key, or null when the wrap was not made for this identity. */
export async function unwrapSpaceKey(
  wrap: Record<string, unknown>,
  identity: Identity,
  { space, uid, version }: { space: string; uid: string; version: number },
): Promise<string | null> {
  try {
    if (wrap.v !== 1) return null;
    const shared = await crypto.subtle.deriveBits(
      { name: 'X25519', public: await importPublic(unb64(wrap.epk)) },
      await importPrivate(identity),
      256,
    );
    const context = wrapContext(space, uid, version);
    const plain = dec.decode(await open(await wrapKey(shared, context), wrap, enc.encode(`${SPACE_PURPOSE}:${context}`)));
    decodeRecoveryKey(plain);
    return plain;
  } catch {
    return null;
  }
}
