import { t } from './i18n';
import { api } from './api';
import { activeCipher, currentUid, newId, paths } from './sync';

export const CHUNK_BYTES = 512 * 1024;
export const MAX_AUDIO_SECONDS = 600;
export const MAX_ATTACHMENT_BYTES = 12 * 1024 * 1024;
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

const cache = new Map<string, Promise<{ url: string; meta: AttachmentMeta }>>();

export function clearAttachmentCache() {
  for (const entry of cache.values()) void entry.then(({ url }) => URL.revokeObjectURL(url), () => {});
  cache.clear();
}

export async function uploadAttachment(blob: Blob, opts: { name?: string; durationMs?: number } = {}): Promise<string> {
  const cipher = activeCipher();
  const uid = currentUid();
  if (!cipher || !uid) throw new Error(t("attachments.oturum_kilitli"));
  if (!navigator.onLine) throw new Error(t("attachments.ek_yuklemek_icin_internet_baglantisi_gerekiyor"));
  if (!blob.size || blob.size > MAX_ATTACHMENT_BYTES) throw new Error(t("attachments.ekler_en_fazla_12_mb_olabilir"));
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
  // Chunks first, a few at a time, the metadata last, so a reader never finds metadata whose chunks are missing.
  const parts = Array.from({ length: chunks }, (_, n) => n);
  for (let start = 0; start < chunks; start += 4) {
    await Promise.all(
      parts.slice(start, start + 4).map(async (n) => {
        const sealed = await cipher.sealBytes(bytes.slice(n * CHUNK_BYTES, (n + 1) * CHUNK_BYTES), paths.chunk(uid, id, n));
        await api('PUT', `/api/att/${id}/${n}`, { sealed }, 60_000);
      }),
    );
  }
  const sealed = await cipher.seal({ deleted: false, document: meta }, paths.attachment(uid, id));
  await api('PUT', `/api/att/${id}/meta`, { sealed });
  if (currentUid() !== uid) throw new Error(t("attachments.oturum_degisti"));
  cache.set(`${uid}/${id}`, Promise.resolve({ url: URL.createObjectURL(blob), meta }));
  return id;
}

/** A blob: URL for the attachment, decrypted once per session. */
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
  const cipher = activeCipher();
  const uid = currentUid();
  if (!cipher || !uid) throw new Error(t("attachments.oturum_kilitli"));
  const sealedMeta = await api<Record<string, unknown>>('GET', `/api/att/${id}/meta`).catch(() => null);
  if (!sealedMeta) throw new Error('missing');
  const payload = await cipher.open<{ deleted?: boolean; document?: AttachmentMeta }>(sealedMeta, paths.attachment(uid, id));
  const meta = payload.document;
  if (payload.deleted || !meta) throw new Error('deleted');
  const parts = await Promise.all(
    Array.from({ length: meta.chunks }, async (_, n) => {
      const sealed = await api<Record<string, unknown>>('GET', `/api/att/${id}/${n}`, undefined, 60_000).catch(() => null);
      return sealed ? cipher.openBytes(sealed, paths.chunk(uid, id, n)) : null;
    }),
  );
  if (parts.some((p) => !p)) throw new Error('incomplete');
  return { url: URL.createObjectURL(new Blob(parts.filter((part) => part !== null), { type: meta.mime })), meta };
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

export const attachmentIds = (markdown: string) =>
  [...new Set([...markdown.matchAll(/\]\(att:([0-9a-f]{24})/g)].map((m) => m[1]))];

/** Fills an element with the attachment's image or audio player, once decrypted. */
export function renderAttachment(el: HTMLElement, src: string, alt: string, title: string | null) {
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
    });
}
