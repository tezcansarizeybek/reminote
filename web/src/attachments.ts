import { t } from './i18n';
import { api, ApiError } from './api';
import { generateRecoveryKey, SyncCipher } from './crypto';
import { attachmentIds } from './note-merge';
import { unusedAttachments, type AttachmentScan } from './attachment-scan';
import { activeCipher, unsent, currentUid, newId, openSpaceRecord, openSpaces, paths, snapshot, spaceSealer, spacesFor, watch, type Doc } from './sync';

export const CHUNK_BYTES = 512 * 1024;
export const MAX_AUDIO_SECONDS = 600;
export const MAX_ATTACHMENT_BYTES = 50 * 1024 * 1024;
const MAX_IMAGE_EDGE = 1600;

export type AttachmentMeta = {
  id: string;
  mime: string;
  size: number;
  name: string;
  chunks: number;
  duration_ms?: number | null;
  created_at: string;
};
/** In a shared space an attachment has a key of its own, kept with its details under the space's key. */
type SharedMeta = AttachmentMeta & { key: string; parts: string };
type Sealed = Record<string, unknown>;
type Loaded = { bytes: Uint8Array<ArrayBuffer>[]; meta: AttachmentMeta };

export { attachmentIds };

const cache = new Map<string, Promise<{ url: string; meta: AttachmentMeta }>>();

export function clearAttachmentCache() {
  for (const entry of cache.values()) void entry.then(({ url }) => URL.revokeObjectURL(url), () => {});
  cache.clear();
  stopSharing?.();
}

/** Uploads for the notes of `space`, or for this account's own. */
export async function uploadAttachment(blob: Blob, opts: { name?: string; durationMs?: number; space?: string | null; cache?: boolean } = {}): Promise<string> {
  const cipher = activeCipher();
  const uid = currentUid();
  if (!cipher || !uid) throw new Error(t("attachments.oturum_kilitli"));
  if (!navigator.onLine) throw new Error(t("attachments.ek_yuklemek_icin_internet_baglantisi_gerekiyor"));
  if (!blob.size || blob.size > MAX_ATTACHMENT_BYTES) throw new Error(t("attachments.ekler_en_fazla_50_mb_olabilir"));
  const id = newId();
  const bytes = new Uint8Array(await blob.arrayBuffer());
  const chunks = Math.max(1, Math.ceil(bytes.length / CHUNK_BYTES));
  const meta: AttachmentMeta = {
    id,
    mime: blob.type || 'application/octet-stream',
    size: bytes.length,
    name: opts.name ?? '',
    chunks,
    duration_ms: opts.durationMs ?? null,
    created_at: new Date().toISOString(),
  };
  await put(meta, Array.from({ length: chunks }, (_, n) => bytes.slice(n * CHUNK_BYTES, (n + 1) * CHUNK_BYTES)), opts.space ?? null);
  if (currentUid() !== uid) throw new Error(t("attachments.oturum_degisti"));
  if (opts.cache !== false) cache.set(`${uid}/${id}`, Promise.resolve({ url: URL.createObjectURL(blob), meta }));
  return id;
}

/** A full private scan only on quota pressure. Shared blobs are never discounted.
 * The server keeps even discounted files available for offline and shared readers. */
async function reclaim(uid: string, own: SyncCipher, uploading: string) {
  const ready = () => navigator.onLine && currentUid() === uid && activeCipher() === own;
  if (!ready() || await unsent() || !ready()) return false;
  const scan = await api<AttachmentScan>('GET', '/api/attachment-scan');
  if (scan.uid !== uid || !ready()) return false;
  const ids = await unusedAttachments(scan,
    (coll, id, box) => own.open(box, paths.record(uid, coll, id)),
    [uploading, ...snapshot('docs'), ...snapshot('notes'), ...snapshot('plans'), ...snapshot('trash')]);
  if (!ids.length || !ready() || await unsent() || !ready()) return false;
  const result = await api<{ credit: number }>('POST', '/api/attachment-credit', { uid, seq: scan.seq, ids });
  return ready() && result.credit > 0;
}

/** Stores an attachment in a space, or (null) among this account's own. */
async function put(meta: AttachmentMeta, chunks: Uint8Array<ArrayBuffer>[], space: string | null) {
  const own = activeCipher();
  const uid = currentUid();
  if (!own || !uid) throw new Error(t("attachments.oturum_kilitli"));
  const { id } = meta;
  const root = space ? `/api/spaces/${space}/att` : '/api/att';
  // The chunks of a shared one go under a name of their own: two members sharing it at once never mix theirs.
  const key = space ? generateRecoveryKey() : '';
  const parts = space ? newId() : id;
  const cipher = space ? await SyncCipher.fromRecoveryKey(key) : own;
  let relief: Promise<boolean> | undefined;
  const send = async (path: string, sealed: unknown) => {
    const write = () => api('PUT', path, { sealed }, 60_000);
    try {
      await write();
    } catch (error) {
      if (space || !(error instanceof ApiError) || error.status !== 507) throw error;
      relief ??= reclaim(uid, own, id).catch(() => false);
      if (!await relief || currentUid() !== uid || activeCipher() !== own) throw error;
      await write();
    }
  };
  // Chunks first, a few at a time, the metadata last, so a reader never finds metadata whose chunks are missing.
  for (let start = 0; start < chunks.length; start += 4) {
    await Promise.all(
      chunks.slice(start, start + 4).map(async (bytes, i) => {
        const n = start + i;
        const sealed = await cipher.sealBytes(bytes, space ? paths.spaceChunk(space, parts, n) : paths.chunk(uid, id, n));
        await send(`${root}/${parts}/${n}`, sealed);
      }),
    );
  }
  const sealed = space
    ? await spaceSealer(space).seal({ deleted: false, document: { ...meta, key, parts } satisfies SharedMeta }, paths.spaceAttachment(space, id))
    : await own.seal({ deleted: false, document: meta }, paths.attachment(uid, id));
  await send(`${root}/${id}/meta`, sealed);
  held.get(space)?.add(id);
}

/** An attachment from one place, or null when it is not there. */
async function fetchFrom(id: string, space: string | null): Promise<Loaded | null> {
  const own = activeCipher();
  const uid = currentUid();
  if (!own || !uid) throw new Error(t("attachments.oturum_kilitli"));
  const root = space ? `/api/spaces/${space}/att` : '/api/att';
  const get = (path: string, timeout?: number) => api<Sealed>('GET', `${root}/${path}`, undefined, timeout).catch((e) => {
    if (e instanceof ApiError && (e.status === 404 || e.status === 403)) return null;
    throw e;
  });
  const sealedMeta = await get(`${id}/meta`);
  if (!sealedMeta) return null;
  type Payload = { deleted?: boolean; document?: AttachmentMeta & Partial<SharedMeta> };
  const payload = space
    ? await openSpaceRecord<Payload>(space, sealedMeta, paths.spaceAttachment(space, id))
    : await own.open<Payload>(sealedMeta, paths.attachment(uid, id));
  if (payload.deleted || !payload.document) return null;
  const { key, parts = id, ...meta } = payload.document;
  const cipher = space ? await SyncCipher.fromRecoveryKey(key ?? '') : own;
  // A few at a time: a large file has a hundred.
  const bytes: Uint8Array<ArrayBuffer>[] = [];
  let next = 0;
  let missing = false;
  await Promise.all(Array.from({ length: 6 }, async () => {
    while (next < meta.chunks && !missing) {
      const n = next++;
      const sealed = await get(`${parts}/${n}`, 60_000);
      if (sealed) bytes[n] = await cipher.openBytes(sealed, space ? paths.spaceChunk(space, parts, n) : paths.chunk(uid, id, n));
      else missing = true;
    }
  }));
  return missing ? null : { bytes, meta };
}

/** Files always read from their own scope, even when another space has the same id. */
export async function fileBlob(id: string, space: string | null): Promise<Blob> {
  const uid = currentUid();
  const data = /^[a-zA-Z0-9_-]{1,128}$/.test(id) && await fetchFrom(id, space);
  if (!data || uid !== currentUid()) throw new Error(t('attachments.ek_acilamadi_henuz_telefondan_yuklenmemis_olabilir'));
  return new Blob(data.bytes, { type: 'application/octet-stream' });
}

/** An attachment as it goes into a backup, or null when it is nowhere to be found. */
export const attachmentData = async (id: string, space: string | null): Promise<Loaded | null> =>
  await fetchFrom(id, space) ?? await fetchAny(id);

/** Which attachments a place has. */
export const attachmentsIn = async (space: string | null) =>
  new Set((await api<{ ids: string[] }>('GET', space ? `/api/spaces/${space}/att` : '/api/att')).ids);

/** Puts an attachment from a backup back under its own id. */
export async function restoreAttachment(meta: AttachmentMeta, bytes: Uint8Array<ArrayBuffer>, space: string | null) {
  if (!/^[0-9a-f]{24}$/.test(meta.id) || !bytes.length || bytes.length > MAX_ATTACHMENT_BYTES) throw new Error('attachment');
  const chunks = Math.ceil(bytes.length / CHUNK_BYTES);
  await put({
    id: meta.id, mime: String(meta.mime || 'application/octet-stream'), size: bytes.length, name: String(meta.name ?? ''), chunks,
    duration_ms: typeof meta.duration_ms === 'number' ? meta.duration_ms : null, created_at: String(meta.created_at || new Date().toISOString()),
  }, Array.from({ length: chunks }, (_, n) => bytes.slice(n * CHUNK_BYTES, (n + 1) * CHUNK_BYTES)), space);
}

/** An attachment from wherever it is: first where a record shows it, then this account's own, then the other spaces. */
async function fetchAny(id: string): Promise<Loaded | null> {
  const showing = SHOWN_IN.flatMap((coll) => snapshot(coll)).filter((d) => d._lazy && Array.isArray(d.attachments) ? d.attachments.includes(id) : textOf(d).includes(`(att:${id}`)).map(placeOf);
  let failure: unknown;
  for (const place of new Set([...showing, null, ...openSpaces().map((s) => s.id)])) {
    try {
      const found = await fetchFrom(id, place);
      if (found) return found;
    } catch (e) {
      failure = e;
    }
  }
  if (failure) throw failure;
  return null;
}

// Sharing what shared notes and plans show
//
// An attachment starts where its note is. Notes move, and older ones were shared before attachments could
// be: whoever can open an attachment that a note's place does not have yet puts a copy there.

const SHOWN_IN = ['notes', 'plans'] as const;
const placeOf = (d: Doc) => (typeof d._space === 'string' && d._space ? d._space : null);
const textOf = (d: Doc) => (typeof d.content === 'string' ? d.content : '');
/** What each place is known to have. */
const held = new Map<string | null, Set<string>>();
let stopSharing: (() => void) | null = null;

/** Keeps every note's attachments where everyone who reads the note can open them. Runs until sign-out. */
export function shareAttachments() {
  if (stopSharing) return;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const docs: Record<(typeof SHOWN_IN)[number], Doc[]> = { notes: [], plans: [] };
  let changed = false;
  let running = false;
  let stopped = false;
  /** Not to be found by this account: another member may still bring them. */
  const missing = new Set<string>();
  const later = (ms: number) => {
    clearTimeout(timer);
    if (!stopped) timer = setTimeout(() => void run(), ms);
  };
  const run = async () => {
    if (running || stopped) return;
    if (!navigator.onLine) return later(60_000);
    running = true;
    changed = false;
    try {
      const wanted = new Map<string | null, Set<string>>();
      for (const coll of SHOWN_IN) for (const d of docs[coll]) {
        const place = placeOf(d);
        if (place && !spacesFor(coll).some((s) => s.id === place)) continue;
        for (const id of d._lazy && Array.isArray(d.attachments) ? d.attachments : attachmentIds(textOf(d))) wanted.set(place, (wanted.get(place) ?? new Set()).add(id));
      }
      for (const [place, ids] of wanted) {
        const lacking = () => [...ids].filter((id) => !held.get(place)?.has(id) && !missing.has(`${place}/${id}`));
        if (!lacking().length) continue;
        const { ids: there } = await api<{ ids: string[] }>('GET', place ? `/api/spaces/${place}/att` : '/api/att');
        held.set(place, new Set(there));
        for (const id of lacking()) {
          if (stopped) return;
          const found = await fetchAny(id);
          if (found && !stopped) await put(found.meta, found.bytes, place);
          else missing.add(`${place}/${id}`);
        }
      }
    } catch (e) {
      console.warn('Sharing attachments paused', e);
      later(60_000);
    } finally {
      running = false;
      if (changed) later(2_000);
    }
  };
  const stops = SHOWN_IN.map((coll) => watch(coll, (list) => {
    docs[coll] = list;
    changed = true;
    later(2_000);
  }));
  stopSharing = () => {
    stopped = true;
    clearTimeout(timer);
    stops.forEach((stop) => stop());
    held.clear();
    stopSharing = null;
  };
}

// Keep visible media alive, but don't retain every picture scrolled past.
let trimTimer: number | undefined;
export function trimAttachmentCache() {
  if (trimTimer !== undefined || !cache.size) return;
  trimTimer = window.setTimeout(async () => {
    trimTimer = undefined;
    const entries = [...cache].reverse();
    const used = new Set(Array.from(document.querySelectorAll<HTMLMediaElement | HTMLImageElement>('audio[src],img[src]'), (el) => el.src));
    let bytes = 0;
    for (const [key, entry] of entries) {
      const result = await entry.catch(() => null);
      if (!result || cache.get(key) !== entry || used.has(result.url)) continue;
      bytes += result.meta.size;
      if (bytes <= 16 * 1024 * 1024) continue;
      if (document.querySelector(`[src="${result.url}"]`)) continue;
      URL.revokeObjectURL(result.url);
      cache.delete(key);
    }
  }, 500);
}

/** A blob: URL shared by views of the same attachment. */
export function attachmentUrl(id: string): Promise<{ url: string; meta: AttachmentMeta }> {
  const key = `${currentUid()}/${id}`;
  let entry = cache.get(key);
  if (!entry) {
    entry = load(id);
    const pending = entry;
    void pending.catch(() => { if (cache.get(key) === pending) cache.delete(key); });
    cache.set(key, pending);
  }
  return entry;
}

async function load(id: string) {
  const found = await fetchAny(id);
  if (!found) throw new Error('missing');
  return { url: URL.createObjectURL(new Blob(found.bytes, { type: found.meta.mime })), meta: found.meta };
}

async function decodeImage(file: Blob) {
  const bitmap = typeof createImageBitmap === 'function' ? await createImageBitmap(file).catch(() => null) : null;
  if (bitmap) return { image: bitmap, width: bitmap.width, height: bitmap.height, close: () => bitmap.close() };
  const url = URL.createObjectURL(file);
  const image = new Image();
  try {
    await new Promise<void>((resolve, reject) => {
      image.onload = () => resolve();
      image.onerror = reject;
      image.src = url;
    });
    return { image, width: image.naturalWidth, height: image.naturalHeight, close: () => URL.revokeObjectURL(url) };
  } catch {
    URL.revokeObjectURL(url);
    return null;
  }
}

/** Decodes camera formats when needed and shrinks photos to a web-playable image. */
export async function prepareImage(file: File): Promise<Blob> {
  let decoded = await decodeImage(file);
  if (!decoded && (/hei[cf]/i.test(file.type) || /\.hei[cf]$/i.test(file.name))) {
    try {
      const { heicTo } = await import('heic-to/csp');
      const converted = await heicTo({ blob: file, type: 'image/jpeg', quality: 0.85 });
      decoded = await decodeImage(converted);
    } catch {
      // The message below also covers damaged and unsupported HEIF images.
    }
  }
  if (!decoded) throw new Error(t("attachments.gorsel_acilamadi_jpeg_png_veya_webp"));
  const { image, width, height, close } = decoded;
  const scale = Math.min(1, MAX_IMAGE_EDGE / Math.max(width, height));
  try {
    if (scale === 1 && file.size < 400 * 1024 && /image\/(jpeg|png|webp|gif)/.test(file.type)) return file;
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(width * scale));
    canvas.height = Math.max(1, Math.round(height * scale));
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error(t("attachments.gorsel_acilamadi_jpeg_png_veya_webp"));
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
    return await new Promise<Blob>((resolve, reject) => canvas.toBlob(
      (blob) => blob ? resolve(blob) : reject(new Error(t("attachments.gorsel_acilamadi_jpeg_png_veya_webp"))),
      'image/jpeg', 0.85,
    ));
  } finally {
    close();
  }
}

/** Fills an element with the attachment's image or audio player, once decrypted. */
export function renderAttachment(el: HTMLElement, src: string, alt: string, title: string | null, tries = 0) {
  el.replaceChildren();
  const id = /^att:([0-9a-f]{24})$/.exec(src ?? '')?.[1];
  if (!id) {
    const img = document.createElement('img');
    img.src = src;
    img.alt = alt;
    img.loading = 'lazy';
    el.append(img);
    return;
  }
  el.classList.add('loading');
  el.textContent = title === 'audio' ? t("attachments.ses_yukleniyor") : t("attachments.gorsel_yukleniyor");
  attachmentUrl(id)
    .then(({ url, meta }) => {
      trimAttachmentCache();
      el.classList.remove('loading');
      el.replaceChildren();
      if (title === 'audio' || meta.mime.startsWith('audio/')) {
        const audio = document.createElement('audio');
        audio.controls = true;
        audio.preload = 'metadata';
        audio.src = url;
        el.append(audio);
      } else {
        const img = document.createElement('img');
        img.src = url;
        img.alt = alt;
        img.loading = 'lazy';
        el.append(img);
      }
      if (alt && title === 'audio') {
        const cap = document.createElement('figcaption');
        cap.textContent = alt;
        el.append(cap);
      }
    })
    .catch(() => {
      el.classList.remove('loading');
      el.textContent = t("attachments.ek_acilamadi_henuz_telefondan_yuklenmemis_olabilir");
      // Another member's device may still be bringing it.
      if (tries < 4) setTimeout(() => el.isConnected && renderAttachment(el, src, alt, title, tries + 1), 5_000 * 3 ** tries);
    });
}
