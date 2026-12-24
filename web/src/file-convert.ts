// Adapted from playground.js, revision ce6011a. See public/THIRD-PARTY-NOTICES.txt.
import { PDFDocument, degrees } from 'pdf-lib';

export function parsePages(text: string, count: number) {
  if (!text.trim()) return Array.from({ length: count }, (_, i) => i);
  const indices: number[] = [];
  for (const token of text.split(',')) {
    const m = token.trim().match(/^(\d+)(?:\s*-\s*(\d+))?$/);
    if (!m) throw Error('Sayfa veya aralık gir, örn. 1, 3-5.');
    const a = Number(m[1]),
      b = Number(m[2] || m[1]);
    if (a < 1 || b < 1 || a > count || b > count) throw Error('Sayfa aralığı belgenin dışında.');
    if (indices.length + Math.abs(b - a) >= 2000) throw Error('En fazla 2000 sayfa seçebilirsin.');
    for (let i = a; b < a ? i >= b : i <= b; i += b < a ? -1 : 1) indices.push(i - 1);
  }
  return indices;
}

function canvasBlob(c: HTMLCanvasElement, type = 'image/png', quality = 0.9) {
  if (type === 'image/jpeg') {
    const flat = document.createElement('canvas');
    flat.width = c.width;
    flat.height = c.height;
    const x = flat.getContext('2d')!;
    x.fillStyle = '#fff';
    x.fillRect(0, 0, flat.width, flat.height);
    x.drawImage(c, 0, 0);
    c = flat;
  }
  return new Promise<Blob>((resolve, reject) =>
    c.toBlob(
      (b) => (b && b.type === type ? resolve(b) : reject(Error('Tarayıcın bu çıktı biçimini desteklemiyor.'))),
      type,
      quality,
    ),
  );
}

async function sourceCanvas(file: File, maxWidth: number, rotation: number) {
  const image = await createImageBitmap(file);
  try {
    if (image.width * image.height > 24000000) throw Error('24 megapikselden küçük bir görsel kullan.');
    const c = document.createElement('canvas');
    const quarter = rotation % 180 !== 0;
    const rw = quarter ? image.height : image.width;
    const rh = quarter ? image.width : image.height;
    c.width = Math.min(maxWidth || rw, rw);
    c.height = Math.max(1, Math.round((rh * c.width) / rw));
    const ctx = c.getContext('2d')!;
    ctx.translate(c.width / 2, c.height / 2);
    ctx.rotate((rotation * Math.PI) / 180);
    const w = quarter ? c.height : c.width;
    const h = quarter ? c.width : c.height;
    ctx.drawImage(image, -w / 2, -h / 2, w, h);
    return c;
  } finally {
    image.close();
  }
}

export async function convert(
  files: File[],
  format: string,
  pages: string,
  width: number,
  quality: number,
  rotation = 0,
) {
  if (!files.length || files.length > 30 || files.reduce((n, f) => n + f.size, 0) > 100_000_000)
    throw Error('1–30 dosya seç. Toplam boyut 100 MB’ı aşmamalı.');
  if (format !== 'pdf') {
    const render = async (file: File) =>
      canvasBlob(await sourceCanvas(file, width, rotation), 'image/' + format, quality);
    if (files.length === 1) return render(files[0]);
    const { zipSync } = await import('fflate');
    const entries: Record<string, Uint8Array> = {};
    let size = 0;
    for (const [i, file] of files.entries()) {
      const blob = await render(file);
      size += blob.size;
      if (size > 150_000_000) throw Error('ZIP > 150 MB');
      const name = file.name.replace(/\.[^.]+$/, '').replace(/[\\/:*?"<>|]/g, '_');
      entries[i + 1 + '-' + name + '.' + format] = new Uint8Array(await blob.arrayBuffer());
    }
    return new Blob([new Uint8Array(zipSync(entries, { level: 0 }))], { type: 'application/zip' });
  }
  const out = await PDFDocument.create();
  for (const file of files) {
    if (file.type === 'application/pdf' || /\.pdf$/i.test(file.name)) {
      const input = await PDFDocument.load(await file.arrayBuffer());
      const selected = parsePages(pages, input.getPageCount());
      if (selected.length + out.getPageCount() > 2000) throw Error('En fazla 2000 sayfa seçebilirsin.');
      for (const page of await out.copyPages(input, selected)) {
        if (rotation) page.setRotation(degrees((page.getRotation().angle + rotation) % 360));
        out.addPage(page);
      }
    } else {
      const canvas = await sourceCanvas(file, width, rotation);
      const blob = await canvasBlob(canvas);
      const im = await out.embedPng(await blob.arrayBuffer());
      const page = out.addPage([im.width, im.height]);
      page.drawImage(im, { x: 0, y: 0, width: im.width, height: im.height });
    }
  }
  return new Blob([new Uint8Array(await out.save())], { type: 'application/pdf' });
}
