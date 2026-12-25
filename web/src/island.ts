// The File Island: a small desktop window that opens over the pointer while files are dragged anywhere
// and a key is held (rust/desktop/src/island.rs). Shift converts, Ctrl or Command has the tools, Alt the
// actions. The work is done here, and the results are saved next to the files.
import './style.css';
import './file-tools.css';
import './island.css';
import { desktop } from './desktop';
import { NOTE_CHANNEL } from './island-note';
import { INNER, RADIUS, angle, petal, point } from './file-wheel';
import { initializeLocale, locale } from './i18n';
import { icons } from './icons';
import { byMask, common, extension, items, sector, type Dropped, type Wheel } from './island-catalog';
import type { Rect } from './island-image';

const host = document.getElementById('island')!;
const shell = desktop?.island;
const L = (tr: string, en: string) => (locale() === 'tr' ? tr : en);
const esc = (s: unknown) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const images = () => import('./island-image');
const medias = () => import('./island-media');

const names = (): Record<string, [string, string]> => ({
  compress: [L('Sıkıştır', 'Compress'), icons.download], resize: [L('Boyutlandır', 'Resize'), icons.select], crop: [L('Kırp', 'Crop'), icons.layout],
  redact: [L('Sansürle', 'Redact'), icons.lock], rotate: [L('Döndür', 'Rotate'), icons.refresh], frame: [L('Çerçeve', 'Frame'), icons.image],
  gray: [L('Siyah beyaz', 'Grayscale'), icons.palette], strip: [L('Bilgileri sil', 'Metadata'), icons.trash], ocr: [L('Metni oku', 'Read text'), icons.document],
  collage: [L('Kolaj', 'Collage'), icons.grid], merge: [L('Birleştir', 'Merge'), icons.filePlus], split: [L('Böl', 'Split'), icons.columns],
  organize: [L('Düzenle', 'Organize'), icons.grip], trim: [L('Süre kes', 'Trim'), icons.timer], normalize: [L('Sesi dengele', 'Normalize'), icons.chart],
  mono: ['Mono', icons.headphones], mute: [L('Sesi sil', 'Mute'), icons.stop], snapshot: [L('Kareler', 'Snapshots'), icons.camera], extract: [L('Çıkar', 'Extract'), icons.folderOpen],
  note: [L('Nota ekle', 'New note'), icons.note], todo: [L('Görev yap', 'New task'), icons.todo], copy: [L('Kopyala', 'Copy'), icons.copy], zip: ['ZIP', icons.folderPlus],
  path: [L('Yolu kopyala', 'Copy path'), icons.clipboard], hash: ['SHA-256', icons.check], open: [L('Reminote’ta aç', 'Open here'), icons.external],
});
const label = (id: string) => names()[id]?.[0] ?? id.toUpperCase();
const wheelName = (w: Wheel) => (w === 'convert' ? L('Dönüştür', 'Convert') : w === 'tools' ? L('Araçlar', 'Tools') : L('Eylemler', 'Actions'));
const size = (n: number) => (n < 1024 ? n + ' B' : n < 1048576 ? Math.round(n / 1024) + ' KB' : (n / 1048576).toFixed(1) + ' MB');

function wheelSvg(wheel: Wheel, list: string[], chosen: number, files: Dropped[]) {
  const middle = chosen >= 0 ? label(list[chosen]) : wheelName(wheel);
  const what = !list.length ? L('Bu dosya için yok', 'Nothing for this file') : files.length > 1 ? `${files.length} ${L('dosya', 'files')}` : files[0].name.length > 17 ? files[0].name.slice(0, 9) + '…' + files[0].name.slice(-7) : files[0].name;
  return `<svg class="file-wheel ${list.length < 8 ? 'few' : ''}" viewBox="0 0 320 320"><circle cx="160" cy="160" r="149" class="wheel-base"/>
    ${list.map((id, i) => {
      const { x, y } = point(101, angle(list.length, i)), icon = names()[id]?.[1];
      // A single petal would be a ring without a gap, which an arc cannot draw.
      const shape = list.length > 1 ? `<path d="${petal(list.length, i)}"/>` : `<path fill-rule="evenodd" d="M160 ${160 - RADIUS}a${RADIUS} ${RADIUS} 0 1 1-.01 0zM160 ${160 - INNER}a${INNER} ${INNER} 0 1 0 .01 0z"/>`;
      return `<g data-mode="${id}" class="${i === chosen ? 'selected' : ''}">${shape}
        ${icon ? `<g transform="translate(${x - 9},${y - 19})">${icon.replace('<svg ', '<svg width="18" height="18" ')}</g>` : ''}
        <text x="${x}" y="${y + (icon ? 13 : 4)}">${esc(label(id))}</text></g>`;
    }).join('')}
    <text x="160" y="158" class="wheel-name">${esc(middle)}</text><text x="160" y="174" class="wheel-files">${esc(what)}</text></svg>`;
}

type Result = { name: string; blob: Blob; from: number };
type Job = { progress(n: number): void; signal: AbortSignal };
const stem = (name: string) => name.replace(/\.[^.]+$/, '') || name;
const types: Record<string, string> = { jpg: 'image/jpeg', png: 'image/png', webp: 'image/webp', gif: 'image/gif', bmp: 'image/bmp', svg: 'image/svg+xml', pdf: 'application/pdf', mp4: 'video/mp4', mov: 'video/quicktime', mkv: 'video/x-matroska', webm: 'video/webm', mp3: 'audio/mpeg', m4a: 'audio/mp4', wav: 'audio/wav', flac: 'audio/flac', ogg: 'audio/ogg' };

/** Everything that needs no more questions. */
async function work(wheel: Wheel, item: string, files: File[], job: Job): Promise<Result[]> {
  const kind = common(files.map((f) => ({ name: f.name, dir: false, size: f.size })));
  const each = async (run: (file: File, part: (n: number) => void) => Promise<{ blob: Blob; ext: string; add?: string }>) => {
    const out: Result[] = [];
    for (const [i, file] of files.entries()) {
      job.signal.throwIfAborted();
      const { blob, ext, add } = await run(file, (n) => job.progress((i + n) / files.length));
      out.push({ name: stem(file.name) + (add ? '-' + add : '') + '.' + ext, blob, from: i });
      job.progress((i + 1) / files.length);
    }
    return out;
  };
  const suffix = label(item).toLocaleLowerCase(locale()).replace(/\s+/g, '-');
  const sheet = async (list: { name: string; blob: Blob }[], name: string): Promise<Result[]> => {
    if (list.length === 1) return [{ ...list[0], from: 0 }];
    const { zipSync } = await import('fflate'), entries: Record<string, Uint8Array> = {};
    for (const { name, blob } of list) {
      let free = name;
      for (let n = 2; entries[free]; n++) free = name.replace(/(\.[^.]*)?$/, (e) => ` (${n})${e}`);
      entries[free] = new Uint8Array(await blob.arrayBuffer());
    }
    return [{ name: name + '.zip', blob: new Blob([zipSync(entries, { level: 6 }) as BlobPart]), from: 0 }];
  };

  if (item === 'zip') return sheet(files.length > 1 ? files.map((f) => ({ name: f.name, blob: f })) : [], stem(files[0].name)).then(async (r) => {
    if (r.length && files.length > 1) return r;
    const { zipSync } = await import('fflate');
    return [{ name: stem(files[0].name) + '.zip', blob: new Blob([zipSync({ [files[0].name]: new Uint8Array(await files[0].arrayBuffer()) }) as BlobPart]), from: 0 }];
  });
  if (item === 'extract') {
    const { unzipSync } = await import('fflate'), out: Result[] = [];
    let total = 0;
    for (const [from, file] of files.entries()) {
      const list = unzipSync(new Uint8Array(await file.arrayBuffer()), { filter: (f) => {
        total += f.originalSize;
        // A small archive can hold a huge one.
        if (total > 1_000_000_000 || out.length > 500) throw Error(L('Arşiv çok büyük.', 'The archive is too large.'));
        return !f.name.endsWith('/') && !/(^|\/)(__MACOSX|\.DS_Store)/.test(f.name);
      } });
      // Folder names become part of the file name, so that nothing lands outside.
      for (const [name, data] of Object.entries(list)) out.push({ name: name.replace(/^[./\\]+/, '').replace(/[<>:"|?*/\\\0]+/g, '_') || 'dosya', blob: new Blob([data as BlobPart]), from });
    }
    if (!out.length) throw Error(L('Arşiv boş.', 'The archive is empty.'));
    if (out.length > 500) throw Error(L('Arşivde 500’den fazla dosya var.', 'The archive has more than 500 files.'));
    return out;
  }
  if (kind === 'audio' || kind === 'video') {
    const m = await medias();
    if (item === 'snapshot') {
      const { encode } = await images(), shots: { name: string; blob: Blob }[] = [];
      for (const file of files) await m.snapshots(file, async (c, i) => { shots.push({ name: `${stem(file.name)}-${i + 1}.jpg`, blob: await encode(c, 'jpg') }); job.progress(shots.length / (6 * files.length)); });
      return sheet(shots, stem(files[0].name) + '-' + suffix);
    }
    return each(async (file, part) => {
      if (wheel === 'convert') return { ext: item, blob: item === 'gif' ? await m.gif(file, part, job.signal) : await m.media(file, item, {}, part, job.signal) };
      const own = m.mediaFormat(file.name), ext = item === 'compress' ? (kind === 'video' ? 'mp4' : own === 'wav' || own === 'flac' ? 'm4a' : own) : own;
      if (item === 'normalize') return { ext, add: suffix, blob: await m.normalize(file, ext) };
      const options = item === 'compress' ? { video: { width: undefined, quality: m.low(), forceTranscode: true }, audio: { quality: m.low(), forceTranscode: true } }
        : item === 'resize' ? { height: 720 } : item === 'mute' ? { audio: { discard: true } } : item === 'rotate' ? { video: { rotate: 90 as const } }
        : item === 'mono' ? { audio: { numberOfChannels: 1 } } : { strip: true };
      return { ext, add: suffix, blob: await m.media(file, ext, options, part, job.signal) };
    });
  }
  if (kind === 'document' || kind === 'table' || kind === 'subtitle') {
    const { convertText } = await import('./island-text');
    return each(async (file) => ({ ext: item, blob: new Blob([convertText(file.name, new Uint8Array(await file.arrayBuffer()), extension(file.name), item) as BlobPart]) }));
  }
  const im = await images();
  if (item === 'pdf' && wheel === 'convert' && files.length === 1) return [{ name: stem(files[0].name) + '.pdf', blob: await im.toPdf(files, job.progress), from: 0 }];
  if (item === 'pdf' || item === 'merge') return [{ name: `${stem(files[0].name)}-${L('birleşik', 'merged')}.pdf`, blob: await im.toPdf(files, job.progress), from: 0 }];
  if (kind === 'pdf' && wheel === 'convert') {
    if (['jpg', 'png', 'webp'].includes(item)) {
      const pages: { name: string; blob: Blob }[] = [];
      for (const file of files) await im.drawPages(file, null, job.signal, async (c, i, count) => {
        pages.push({ name: `${stem(file.name)}${count > 1 ? '-' + (i + 1) : ''}.${item}`, blob: await im.encode(c, item) });
        job.progress((i + 1) / count);
      });
      return sheet(pages, stem(files[0].name));
    }
    const { documentText } = await import('./document-text'), { convertText } = await import('./island-text');
    return each(async (file) => {
      const text = await documentText(file, () => {}, job.signal);
      return { ext: item, blob: new Blob([convertText(file.name, new TextEncoder().encode(text), 'txt', item) as BlobPart]) };
    });
  }
  if (item === 'split') {
    const pages: { name: string; blob: Blob }[] = [];
    for (const file of files) {
      const count = await im.pageCount(file);
      for (let i = 0; i < count; i++) {
        job.signal.throwIfAborted();
        pages.push({ name: `${stem(file.name)}-${i + 1}.pdf`, blob: await im.pickPages(file, [i]) });
        job.progress((i + 1) / count);
      }
    }
    return sheet(pages, `${stem(files[0].name)}-${suffix}`);
  }
  if (item === 'collage') return [{ name: `${stem(files[0].name)}-${suffix}.jpg`, blob: await im.encode(im.collage(await Promise.all(files.slice(0, 30).map((f) => im.canvasOf(f, 1600)))), 'jpg'), from: 0 }];
  return each(async (file) => {
    if (extension(file.name) === 'pdf') return { ext: 'pdf', add: suffix, blob: item === 'rotate' ? await im.turnPdf(file) : await im.stripPdf(file) };
    const c = await im.canvasOf(file);
    if (wheel === 'convert') return { ext: item, blob: await im.encode(c, item) };
    const own = im.sameFormat(file.name);
    if (item === 'compress') {
      const ext = own === 'jpg' ? 'jpg' : 'webp';
      return { ext, add: suffix, blob: await im.encode(c, ext, 0.6) };
    }
    return { ext: own, add: suffix, blob: await im.encode(item === 'rotate' ? im.turned(c) : item === 'gray' ? im.gray(c) : item === 'frame' ? im.framed(c) : c, own) };
  });
}

function reason(e: unknown): string {
  const text = e instanceof Error ? e.message : String(e);
  if (/undecodable_source|unknown_source/.test(text)) return L('Bu dosyanın kodlaması bu bilgisayarda açılamıyor.', 'This computer cannot decode the file.');
  if (/no_encodable|max_track|cannot_copy|^format$/.test(text)) return L('Bu biçim bu dosyadan oluşturulamıyor.', 'This format cannot be made from the file.');
  if (/encrypted/i.test(text)) return L('Belge parolayla korunuyor.', 'The document has a password.');
  if (/Too large/.test(text)) return L('Dosya en fazla 1 GB olabilir.', 'Files can be up to 1 GB.');
  if (/decode|EncodingError|unrecognizable|invalid zip|Failed to parse|No PDF header/i.test(text)) return L('Dosya okunamadı.', 'The file could not be read.');
  return text;
}

/** The main window opens the note, when someone is signed in there. */
const handOver = (kind: string, title: string, content: string) => new Promise<boolean>((resolve) => {
  const channel = new BroadcastChannel(NOTE_CHANNEL), id = crypto.randomUUID();
  const done = (taken: boolean) => { clearTimeout(timer); channel.close(); resolve(taken); };
  const timer = setTimeout(() => done(false), 2500);
  channel.onmessage = ({ data }) => { if (data?.taken === id) done(true); };
  channel.postMessage({ id, kind, title, content });
});

function start(island: NonNullable<typeof shell>) {
  let mask = 0, over: Dropped[] = [], at: [number, number] | null = null, anchor: [number, number] | null = null;
  let chosen = -1, drawn = '';
  let abort = new AbortController(), leaving = 0;

  function draw() {
    const which = byMask(mask);
    // Until files come in this may be a drag of something else, so nothing shows.
    if (!which || !over.length) { if (drawn) { drawn = ''; host.innerHTML = ''; } return; }
    const list = items(which.wheel, over);
    const box = Math.min(440, innerWidth * 0.96, innerHeight * 0.96);
    const moved = at && anchor && Math.hypot(at[0] - anchor[0], at[1] - anchor[1]) > 14;
    chosen = moved ? sector(list.length, ((at![0] - innerWidth / 2) * 320) / box + 160, ((at![1] - innerHeight / 2) * 320) / box + 160, INNER, RADIUS + 12) : -1;
    if (chosen < 0 && which.item) chosen = list.indexOf(which.item);
    const next = `${mask}/${chosen}/${over.map((f) => f.name).join('/')}`;
    if (next === drawn) return;
    const fresh = !drawn;
    drawn = next;
    host.innerHTML = wheelSvg(which.wheel, list, chosen, over);
    if (!fresh) host.firstElementChild!.setAttribute('style', 'animation: none');
  }
  island.onKeys((keys) => {
    if (keys && !mask) { clearTimeout(leaving); abort.abort(); anchor = at = null; over = []; host.innerHTML = drawn = ''; }
    mask = keys;
    draw();
  });
  void island.keys().then((keys) => { if (!mask) { mask = keys; draw(); } });
  island.onDrag((drag) => {
    if (drag.leave) { over = []; at = anchor = null; return draw(); }
    if (drag.files) over = drag.files;
    if (drag.at) { at = drag.at; anchor ??= at; }
    draw();
    if (!drag.drop) return;
    const which = byMask(mask), files = over, item = which && chosen >= 0 ? items(which.wheel, files)[chosen] : undefined;
    mask = 0;
    over = [];
    draw();
    if (which && item) void run(which.wheel, item, files);
  });

  function card(title: string, detail: string, more = '') {
    host.innerHTML = `<section class="island-card" role="status"><div><strong>${esc(title)}</strong><small title="${esc(detail)}">${esc(detail)}</small></div><nav>${more}</nav></section>`;
    return host.firstElementChild as HTMLElement;
  }
  /** The result stays for a while, longer under the pointer. */
  function finish(title: string, detail: string, saved: boolean, failed = false) {
    const el = card(title, detail, `${saved ? `<button class="btn primary" data-reveal>${L('Klasörde göster', 'Show in folder')}</button>` : ''}<button class="icon-btn" data-close aria-label="${L('Kapat', 'Close')}">${icons.close}</button>`);
    el.classList.toggle('failed', failed);
    void island.tell('card').then(() => island.tell('done'));
    const close = () => { if (el.isConnected) { host.innerHTML = ''; void island.tell('close'); } };
    const wait = () => { clearTimeout(leaving); leaving = window.setTimeout(close, failed ? 9000 : 6000); };
    wait();
    el.onpointerenter = () => clearTimeout(leaving);
    el.onpointerleave = wait;
    el.querySelector<HTMLElement>('[data-close]')!.onclick = close;
    const reveal = el.querySelector<HTMLElement>('[data-reveal]');
    if (reveal) reveal.onclick = () => { void island.tell('reveal'); close(); };
  }
  async function keep(results: Result[]) {
    let last = '';
    for (const r of results) last = await island.save(r.from, r.name, r.blob);
    const total = results.reduce((n, r) => n + r.blob.size, 0), name = last.split(/[\\/]/).at(-1)!;
    finish(L('Hazır', 'Done'), results.length > 1 ? `${results.length} ${L('dosya', 'files')} · ${size(total)}` : `${name} · ${size(total)}`, true);
  }

  async function run(wheel: Wheel, item: string, dropped: Dropped[]) {
    abort = new AbortController();
    const { signal } = abort, title = label(item);
    await island.tell('take');
    try {
      if (item === 'path') { await island.tell('paths'); return finish(L('Yol kopyalandı', 'Path copied'), dropped.map((f) => f.name).join(', '), false); }
      if (item === 'open') { await island.tell('files'); return void island.tell('close'); }
      const el = card(title, dropped.length > 1 ? `${dropped.length} ${L('dosya', 'files')}` : dropped[0].name, `<button class="btn" data-stop>${L('Vazgeç', 'Cancel')}</button>`);
      el.insertAdjacentHTML('beforeend', '<progress></progress>');
      const bar = el.querySelector('progress')!;
      el.querySelector<HTMLElement>('[data-stop]')!.onclick = () => { abort.abort(); host.innerHTML = ''; void island.tell('close'); };
      await island.tell('card');
      const job: Job = { signal, progress: (n) => { if (n > 0) bar.value = Math.min(1, n); } };
      const files: File[] = [];
      for (const [i, f] of dropped.entries()) files.push(new File([await island.read(i)], f.name, { type: types[extension(f.name)] ?? '' }));
      signal.throwIfAborted();
      const kind = common(dropped);

      if (item === 'note' || item === 'todo') {
        const { decode } = await import('./island-text');
        const readable = ['document', 'table', 'subtitle'].includes(kind);
        const parts = await Promise.all(files.map(async (f) => (readable && f.size < 1_000_000 && !['docx', 'xlsx'].includes(extension(f.name)) ? decode(new Uint8Array(await f.arrayBuffer())) : f.name)));
        const taken = await handOver(item, stem(files[0].name), parts.join('\n\n'));
        if (taken) { host.innerHTML = ''; return void island.tell('close'); }
        return finish(title, L('Önce Reminote’ta oturum aç.', 'Sign in to Reminote first.'), false, true);
      }
      if (item === 'copy') {
        if (kind === 'image') {
          const c = await (await images()).canvasOf(files[0]);
          await island.copyPicture(c.getContext('2d')!.getImageData(0, 0, c.width, c.height));
        } else await island.tell('text', (await import('./island-text')).decode(new Uint8Array(await files[0].arrayBuffer())));
        return finish(L('Panoya kopyalandı', 'Copied'), files[0].name, false);
      }
      if (item === 'hash') {
        const lines = await Promise.all(files.map(async (f) => [...new Uint8Array(await crypto.subtle.digest('SHA-256', await f.arrayBuffer()))].map((b) => b.toString(16).padStart(2, '0')).join('')));
        await island.tell('text', lines.length > 1 ? lines.map((h, i) => `${h}  ${files[i].name}`).join('\n') : lines[0]);
        return finish(L('SHA-256 kopyalandı', 'SHA-256 copied'), lines[0], false);
      }
      const asks = wheel === 'tools' && (['crop', 'redact', 'trim', 'organize', 'ocr'].includes(item) || (item === 'resize' && kind === 'image'));
      if (asks) {
        const ui = await import('./island-tools');
        const results = await ui.ask(item, files, { host, title, signal, open: () => island.tell('tools'), copy: (s) => island.tell('text', s), note: (s) => handOver('note', stem(files[0].name), s), progress: (s) => { el.querySelector('small')!.textContent = s; } });
        if (signal.aborted) return;
        if (!results) { host.innerHTML = ''; return void island.tell('close'); }
        return await keep(results);
      }
      const results = await work(wheel, item, files, job);
      signal.throwIfAborted();
      const smaller = results.filter((r) => r.blob.size < files[r.from].size);
      if (item === 'compress' && !smaller.length) return finish(title, L('Dosya zaten küçük, yenisi kaydedilmedi.', 'Already small, so nothing was saved.'), false);
      await keep(item === 'compress' ? smaller : results);
    } catch (e) {
      if (signal.aborted) return;
      console.error(e);
      finish(`${title}: ${L('olmadı', 'failed')}`, reason(e), false, true);
    }
  }
  island.onClosed(() => { abort.abort(); host.innerHTML = ''; });
  // The language is chosen in the main window.
  window.addEventListener('storage', (e) => { if (e.key === 'reminote.locale') location.reload(); });
}
export type { Result, Rect };

void initializeLocale().then(() => { if (shell) start(shell); });
