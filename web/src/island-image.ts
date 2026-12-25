// Pictures and PDFs of the File Island, worked on in the page.
import { PDFDocument, degrees } from 'pdf-lib';
import { extension } from './island-catalog';
import type { Word } from './island-private';

export type Rect = { x: number; y: number; width: number; height: number };
const isPdf = (f: File) => extension(f.name) === 'pdf';

function blank(width: number, height: number) {
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(width));
  c.height = Math.max(1, Math.round(height));
  return { c, x: c.getContext('2d', { willReadFrequently: true })! };
}
/** Set by the island: FFmpeg opens pictures the web view cannot (TIFF, HEIC and AVIF on some systems). */
let rescue: ((file: File) => Promise<Blob>) | null = null;
export const setRescue = (open: typeof rescue) => { rescue = open; };
const open = async (file: File, most: number, blob: Blob = file) => {
  // An img turns photos the right way up and reads SVG, which createImageBitmap does not.
  const image = new Image();
  const url = URL.createObjectURL(extension(file.name) === 'svg' ? new Blob([blob], { type: 'image/svg+xml' }) : blob);
  try {
    image.src = url;
    await image.decode();
    const w = image.naturalWidth || 1024, h = image.naturalHeight || 1024;
    const scale = Math.min(1, most / w, Math.sqrt(60_000_000 / (w * h)));
    const { c, x } = blank(w * scale, h * scale);
    x.imageSmoothingQuality = 'high';
    x.drawImage(image, 0, 0, c.width, c.height);
    return c;
  } finally { URL.revokeObjectURL(url); }
};
export async function canvasOf(file: File, most = Infinity): Promise<HTMLCanvasElement> {
  try {
    const heic = extension(file.name) === 'heic';
    return await open(file, most, heic ? await (await import('heic-to/csp')).heicTo({ blob: file, type: 'image/png' }) as Blob : file);
  } catch (e) {
    const png = await rescue?.(file).catch(() => null);
    if (!png) throw e;
    return open(new File([png], 'a.png'), most);
  }
}
const flat = (from: HTMLCanvasElement) => {
  const { c, x } = blank(from.width, from.height);
  x.fillStyle = '#fff';
  x.fillRect(0, 0, c.width, c.height);
  x.drawImage(from, 0, 0);
  return c;
};
const native = (c: HTMLCanvasElement, type: string, quality?: number) => new Promise<Blob>((resolve, reject) =>
  c.toBlob((b) => (b?.type === type ? resolve(b) : reject(Error(type + '?'))), type, quality));

function bmp(c: HTMLCanvasElement): Blob {
  const { data } = flat(c).getContext('2d')!.getImageData(0, 0, c.width, c.height);
  const row = Math.ceil((c.width * 3) / 4) * 4, size = 54 + row * c.height, out = new Uint8Array(size), v = new DataView(out.buffer);
  out.set([66, 77]);
  for (const [at, n] of [[2, size], [10, 54], [14, 40], [18, c.width], [22, c.height], [34, row * c.height], [38, 3780], [42, 3780]]) v.setUint32(at, n, true);
  v.setUint16(26, 1, true);
  v.setUint16(28, 24, true);
  for (let y = 0; y < c.height; y++) for (let x = 0, to = 54 + row * (c.height - 1 - y), from = y * c.width * 4; x < c.width; x++, to += 3, from += 4) {
    out[to] = data[from + 2]; out[to + 1] = data[from + 1]; out[to + 2] = data[from];
  }
  return new Blob([out], { type: 'image/bmp' });
}
function tiff(c: HTMLCanvasElement): Blob {
  const { data } = c.getContext('2d')!.getImageData(0, 0, c.width, c.height);
  // Header, 12 fields, then the values that do not fit into a field, then the pixels.
  const tags = 12, extra = 8 + 2 + tags * 12 + 4, start = extra + 24, out = new Uint8Array(start + data.length), v = new DataView(out.buffer);
  out.set([73, 73, 42, 0, 8, 0, 0, 0]);
  v.setUint16(8, tags, true);
  const fields = [[256, 4, 1, c.width], [257, 4, 1, c.height], [258, 3, 4, extra], [259, 3, 1, 1], [262, 3, 1, 2], [273, 4, 1, start], [277, 3, 1, 4], [278, 4, 1, c.height], [279, 4, 1, data.length], [282, 5, 1, extra + 8], [283, 5, 1, extra + 16], [338, 3, 1, 2]];
  fields.forEach(([tag, type, count, value], i) => {
    const at = 10 + i * 12;
    v.setUint16(at, tag, true); v.setUint16(at + 2, type, true); v.setUint32(at + 4, count, true); v.setUint32(at + 8, value, true);
  });
  for (let i = 0; i < 4; i++) v.setUint16(extra + i * 2, 8, true);
  for (const at of [extra + 8, extra + 16]) { v.setUint32(at, 96, true); v.setUint32(at + 4, 1, true); }
  out.set(data, start);
  return new Blob([out], { type: 'image/tiff' });
}
async function ico(c: HTMLCanvasElement): Promise<Blob> {
  const parts: Uint8Array[] = [], sizes = [16, 32, 48, 256];
  for (const s of sizes) {
    const { c: to, x } = blank(s, s), scale = Math.min(s / c.width, s / c.height);
    x.imageSmoothingQuality = 'high';
    x.drawImage(c, (s - c.width * scale) / 2, (s - c.height * scale) / 2, c.width * scale, c.height * scale);
    parts.push(new Uint8Array(await (await native(to, 'image/png')).arrayBuffer()));
  }
  const head = new Uint8Array(6 + 16 * sizes.length), v = new DataView(head.buffer);
  v.setUint16(2, 1, true);
  v.setUint16(4, sizes.length, true);
  let at = head.length;
  sizes.forEach((s, i) => {
    head.set([s % 256, s % 256, 0, 0, 1, 0, 32, 0], 6 + i * 16);
    v.setUint32(14 + i * 16, parts[i].length, true);
    v.setUint32(18 + i * 16, at, true);
    at += parts[i].length;
  });
  return new Blob([head, ...parts as BlobPart[]], { type: 'image/x-icon' });
}
export async function encode(c: HTMLCanvasElement, format: string, quality = 0.92): Promise<Blob> {
  if (format === 'jpg') return native(flat(c), 'image/jpeg', quality);
  if (format === 'png' || format === 'webp') return native(c, 'image/' + format, quality);
  return format === 'bmp' ? bmp(c) : format === 'tiff' ? tiff(c) : ico(c);
}
/** Pictures the app can write itself keep their format; the rest become PNG. */
export const sameFormat = (name: string) => (['jpg', 'png', 'webp', 'bmp', 'ico'].includes(extension(name)) ? extension(name) : 'png');

export const turned = (from: HTMLCanvasElement) => {
  const { c, x } = blank(from.height, from.width);
  x.translate(c.width, 0);
  x.rotate(Math.PI / 2);
  x.drawImage(from, 0, 0);
  return c;
};
export const gray = (from: HTMLCanvasElement) => {
  const { c, x } = blank(from.width, from.height);
  x.drawImage(from, 0, 0);
  const image = x.getImageData(0, 0, c.width, c.height), d = image.data;
  for (let i = 0; i < d.length; i += 4) d[i] = d[i + 1] = d[i + 2] = 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2];
  x.putImageData(image, 0, 0);
  return c;
};
export const resized = (from: HTMLCanvasElement, width: number) => {
  const { c, x } = blank(width, (from.height * width) / from.width);
  x.imageSmoothingQuality = 'high';
  x.drawImage(from, 0, 0, c.width, c.height);
  return c;
};
/** `r` in parts of the picture. */
export const cropped = (from: HTMLCanvasElement, r: Rect) => {
  const x0 = Math.round(r.x * from.width), y0 = Math.round(r.y * from.height);
  const { c, x } = blank(Math.min(from.width - x0, Math.round(r.width * from.width)), Math.min(from.height - y0, Math.round(r.height * from.height)));
  x.drawImage(from, -x0, -y0);
  return c;
};
/**
 * Hides areas (in parts of the picture) for good: black, or so few colours that nothing can be read back.
 * The pixels under them are replaced, not covered.
 */
export function hidden(from: HTMLCanvasElement, areas: Rect[], mode = 'solid') {
  const { c, x } = blank(from.width, from.height);
  x.drawImage(from, 0, 0);
  for (const r of areas) {
    const left = Math.max(0, Math.floor(r.x * c.width)), top = Math.max(0, Math.floor(r.y * c.height));
    const width = Math.min(c.width, Math.ceil((r.x + r.width) * c.width)) - left, height = Math.min(c.height, Math.ceil((r.y + r.height) * c.height)) - top;
    if (width < 1 || height < 1) continue;
    if (mode === 'solid') {
      x.fillStyle = '#000';
      x.fillRect(left, top, width, height);
      continue;
    }
    const block = Math.max(12, Math.min(width, height) / (mode === 'blur' ? 4 : 3)), few = blank(Math.max(1, width / block), Math.max(1, height / block));
    // Halved again and again, so that every pixel counts towards its block.
    let part = blank(width, height);
    part.x.drawImage(c, left, top, width, height, 0, 0, width, height);
    while (part.c.width > few.c.width * 2 && part.c.height > few.c.height * 2) {
      const half = blank(part.c.width / 2, part.c.height / 2);
      half.x.drawImage(part.c, 0, 0, half.c.width, half.c.height);
      part = half;
    }
    few.x.drawImage(part.c, 0, 0, few.c.width, few.c.height);
    x.save();
    x.beginPath();
    x.rect(left, top, width, height);
    x.clip();
    x.clearRect(left, top, width, height);
    x.imageSmoothingEnabled = mode === 'blur';
    x.imageSmoothingQuality = 'high';
    x.drawImage(few.c, left, top, width, height);
    x.restore();
  }
  return c;
}
/** The picture as JPEG or WebP of at most `bytes`: first with less quality, then smaller. */
export async function fitted(from: HTMLCanvasElement, format: string, bytes: number): Promise<Blob> {
  for (const scale of [1, 0.85, 0.7, 0.55, 0.4, 0.3, 0.2, 0.12, 0.08]) {
    const c = scale === 1 ? from : resized(from, from.width * scale);
    let best: Blob | null = null, low = 30, high = 92;
    while (low <= high) {
      const middle = Math.ceil((low + high) / 2), blob = await encode(c, format, middle / 100);
      if (blob.size <= bytes) { best = blob; low = middle + 1; } else high = middle - 1;
    }
    if (best) return best;
  }
  throw Error('size');
}
/** The picture with round corners and a shadow on a soft background, for screenshots. */
export const framed = (from: HTMLCanvasElement) => {
  const gap = Math.round(Math.max(from.width, from.height) * 0.07), { c, x } = blank(from.width + gap * 2, from.height + gap * 2);
  const back = x.createLinearGradient(0, 0, c.width, c.height);
  back.addColorStop(0, '#7cc4a0');
  back.addColorStop(1, '#2f6b4f');
  x.fillStyle = back;
  x.fillRect(0, 0, c.width, c.height);
  const shape = new Path2D();
  shape.roundRect(gap, gap, from.width, from.height, gap / 4);
  x.save();
  x.shadowColor = 'rgb(0 0 0 / .4)';
  x.shadowBlur = gap * 0.6;
  x.shadowOffsetY = gap * 0.15;
  x.fillStyle = '#fff';
  x.fill(shape);
  x.restore();
  x.clip(shape);
  x.drawImage(from, gap, gap);
  return c;
};
export const collage = (list: HTMLCanvasElement[]) => {
  const columns = Math.ceil(Math.sqrt(list.length)), side = list.length > 9 ? 480 : 800, gap = 16, rows = Math.ceil(list.length / columns);
  const { c, x } = blank(columns * (side + gap) + gap, rows * (side + gap) + gap);
  x.fillStyle = '#fff';
  x.fillRect(0, 0, c.width, c.height);
  x.imageSmoothingQuality = 'high';
  list.forEach((from, i) => {
    // The last row stretches over the whole width.
    const row = Math.floor(i / columns), inRow = row === rows - 1 ? list.length - row * columns : columns;
    const w = (c.width - gap * (inRow + 1)) / inRow, cut = Math.min(from.width / w, from.height / side);
    x.drawImage(from, (from.width - w * cut) / 2, (from.height - side * cut) / 2, w * cut, side * cut, gap + (i - row * columns) * (w + gap), gap + row * (side + gap), w, side);
  });
  return c;
};

const pdfBlob = async (doc: PDFDocument) => new Blob([await doc.save() as BlobPart], { type: 'application/pdf' });
export async function toPdf(files: File[], progress: (n: number) => void) {
  const out = await PDFDocument.create();
  for (const [i, file] of files.entries()) {
    if (isPdf(file)) {
      const from = await PDFDocument.load(await file.arrayBuffer());
      for (const page of await out.copyPages(from, from.getPageIndices())) out.addPage(page);
    } else {
      // Photos stay JPEG: as PNG the document would be many times larger.
      const jpg = extension(file.name) === 'jpg', c = await canvasOf(file);
      const image = jpg ? await out.embedJpg(await (await encode(c, 'jpg', 0.92)).arrayBuffer()) : await out.embedPng(await (await encode(c, 'png')).arrayBuffer());
      const scale = Math.min(1, 842 / Math.max(c.width, c.height)), page = out.addPage([c.width * scale, c.height * scale]);
      page.drawImage(image, { x: 0, y: 0, width: c.width * scale, height: c.height * scale });
    }
    progress((i + 1) / files.length);
  }
  return pdfBlob(out);
}
export async function pickPages(file: File, pages: number[]) {
  const from = await PDFDocument.load(await file.arrayBuffer()), out = await PDFDocument.create();
  for (const page of await out.copyPages(from, pages)) out.addPage(page);
  return pdfBlob(out);
}
export const pageCount = async (file: File) => (await PDFDocument.load(await file.arrayBuffer())).getPageCount();
export async function turnPdf(file: File) {
  const doc = await PDFDocument.load(await file.arrayBuffer());
  for (const page of doc.getPages()) page.setRotation(degrees((page.getRotation().angle + 90) % 360));
  return pdfBlob(doc);
}
/** A new document with the same pages has neither the author nor the other details. */
export const stripPdf = async (file: File) => pickPages(file, Array.from({ length: await pageCount(file) }, (_, i) => i));

/** Draws pages one after another; `width` in pixels, or `sharp` pixels per point. `words` reads the page's own text. */
export async function drawPages(file: File, width: number | null, signal: AbortSignal, each: (c: HTMLCanvasElement, index: number, count: number, words: () => Promise<Word[][]>) => Promise<void> | void, wanted: (index: number) => boolean = () => true, sharp = 2) {
  const [pdf, { default: worker }] = await Promise.all([import('pdfjs-dist/legacy/build/pdf.mjs'), import('pdfjs-dist/legacy/build/pdf.worker.min.mjs?url')]);
  pdf.GlobalWorkerOptions.workerSrc = worker;
  const task = pdf.getDocument({ data: await file.arrayBuffer() });
  try {
    const doc = await task.promise;
    for (let i = 0; i < doc.numPages; i++) {
      signal.throwIfAborted();
      if (!wanted(i)) continue;
      const page = await doc.getPage(i + 1), size = page.getViewport({ scale: 1 });
      const viewport = page.getViewport({ scale: width ? width / size.width : Math.min(sharp, 5000 / Math.max(size.width, size.height)) });
      const { c } = blank(viewport.width, viewport.height);
      await page.render({ viewport, canvas: c }).promise;
      const words = async () => {
        const { items } = await page.getTextContent(), lines = new Map<number, Word[]>();
        for (const item of items) {
          if (!('str' in item) || !item.str.trim() || !item.width) continue;
          // Text that runs across the page only; the corners go through the page's own turn.
          const [x, y] = viewport.convertToViewportPoint(item.transform[4], item.transform[5]), [x2] = viewport.convertToViewportPoint(item.transform[4] + item.width, item.transform[5]);
          const height = (Math.hypot(item.transform[2], item.transform[3]) || item.height) * viewport.scale, whole = x2 - x;
          if (whole <= 0) continue;
          const key = Math.round(y / Math.max(2, height * 0.4));
          for (const m of item.str.matchAll(/\S+/g)) {
            const word = { text: m[0], x: (x + (whole * m.index) / item.str.length) / c.width, y: (y - height) / c.height, width: (whole * m[0].length) / item.str.length / c.width, height: (height * 1.25) / c.height };
            lines.set(key, [...(lines.get(key) ?? []), word]);
          }
        }
        return [...lines.values()].map((line) => line.sort((a, b) => a.x - b.x));
      };
      await each(c, i, doc.numPages, words);
      page.cleanup();
    }
  } finally { await task.destroy(); }
}

/**
 * A new document in which the pages with areas are pictures: a black box over the text would leave the text
 * underneath to be copied. The other pages stay as they are, and the author and title do not come along.
 */
export async function redactPdf(file: File, areas: Map<number, Rect[]>, mode: string, progress: (n: number) => void, signal: AbortSignal): Promise<Blob> {
  const from = await PDFDocument.load(await file.arrayBuffer()), out = await PDFDocument.create(), pictures = new Map<number, { bytes: ArrayBuffer; width: number; height: number }>();
  await drawPages(file, null, signal, async (c, i, count) => {
    const list = areas.get(i);
    if (list?.length) pictures.set(i, { bytes: await (await encode(hidden(c, list, mode), 'jpg', 0.93)).arrayBuffer(), width: c.width, height: c.height });
    progress(((i + 1) / count) * 0.9);
  }, (i) => !!areas.get(i)?.length, 2.8);
  for (let i = 0; i < from.getPageCount(); i++) {
    const picture = pictures.get(i);
    if (picture) {
      const { width, height } = picture, page = from.getPage(i), turned = page.getRotation().angle % 180 !== 0, size = page.getCropBox();
      const w = turned ? size.height : size.width, image = await out.embedJpg(picture.bytes);
      out.addPage([w, (w * height) / width]).drawImage(image, { x: 0, y: 0, width: w, height: (w * height) / width });
    } else out.addPage((await out.copyPages(from, [i]))[0]);
  }
  return pdfBlob(out);
}
