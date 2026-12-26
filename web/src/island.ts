// The File Island: a small desktop window that opens over the pointer while files are dragged anywhere
// and a key is held (rust/desktop/src/island.rs). Shift converts, Ctrl or Command has the tools, Alt the
// actions. Pictures and documents are worked on here, sound and video by FFmpeg (rust/desktop/src/media.rs);
// the results are saved next to the files.
import './style.css';
import './file-tools.css';
import './island.css';
import { desktop } from './desktop';
import { NOTE_CHANNEL } from './island-note';
import { INNER, RADIUS, angle, petal, point } from './file-wheel';
import { initializeLocale, locale } from './i18n';
import { icons } from './icons';
import { byFfmpeg, byKey, byOffice, common, extension, items, kindOf, PACKED, sector, setPrinters, type Dropped, type Kind, type Wheel } from './island-catalog';
import { setRescue } from './island-image';
import type { Job, MediaInfo } from './island-media-tools';
import { L, esc, stem, type Ask, type Result } from './island-shell';

const host = document.getElementById('island')!;
const shell = desktop?.island;
const images = () => import('./island-image');

const names = (): Record<string, [string, string]> => ({
  compress: [L('Sıkıştır', 'Compress'), icons.shrink], resize: [L('Boyutlandır', 'Resize'), icons.expand], crop: [L('Kırp', 'Crop'), icons.cropIcon],
  redact: [L('Sansürle', 'Redact'), icons.eyeOff], bleep: [L('Sesi gizle', 'Bleep'), icons.waves], rotate: [L('Döndür', 'Rotate'), icons.rotate], frame: [L('Çerçeve', 'Frame'), icons.image],
  gray: [L('Siyah beyaz', 'Grayscale'), icons.palette], strip: [L('Bilgileri sil', 'Metadata'), icons.shield], ocr: [L('Metni oku', 'Read text'), icons.document],
  collage: [L('Kolaj', 'Collage'), icons.grid], merge: [L('Birleştir', 'Merge'), icons.combine], join: [L('Birleştir', 'Join'), icons.combine], split: [L('Böl', 'Split'), icons.splitIcon],
  organize: [L('Düzenle', 'Organize'), icons.grip], trim: [L('Süre kes', 'Trim'), icons.scissors], normalize: [L('Dengele', 'Normalize'), icons.chart], speed: [L('Hız', 'Speed'), icons.gauge],
  mono: ['Mono', icons.headphones], mute: [L('Sesi sil', 'Mute'), icons.silent], snapshot: [L('Kareler', 'Snapshots'), icons.camera], extract: [L('Çıkar', 'Extract'), icons.folderOpen],
  note: [L('Nota ekle', 'New note'), icons.note], todo: [L('Görev yap', 'New task'), icons.todo], copy: [L('Kopyala', 'Copy'), icons.copy], zip: ['ZIP', icons.folderPlus],
  path: [L('Yolu kopyala', 'Copy path'), icons.clipboard], hash: ['SHA-256', icons.check], open: [L('Reminote’ta aç', 'Open here'), icons.external],
});
const kindIcon: Record<Kind, string> = {
  image: icons.image, audio: icons.music, video: icons.film, pdf: icons.document, document: icons.fileText, table: icons.tableIcon, subtitle: icons.captions, office: icons.fileText,
  archive: icons.archive, folder: icons.folder, other: icons.file,
};
const label = (id: string) => names()[id]?.[0] ?? id.toUpperCase();
const iconOf = (id: string) => names()[id]?.[1] ?? kindIcon[kindOf({ name: 'x.' + id, dir: false, size: 0 })];
const wheels = (): [number, Wheel, string][] => [
  [1, 'convert', 'Shift'], [4, 'tools', desktop?.platform === 'darwin' ? '⌘' : 'Ctrl'], [2, 'actions', desktop?.platform === 'darwin' ? '⌥' : 'Alt'],
];
const wheelName = (w: Wheel) => (w === 'convert' ? L('Dönüştür', 'Convert') : w === 'tools' ? L('Araçlar', 'Tools') : L('Eylemler', 'Actions'));
const size = (n: number) => (n < 1024 ? n + ' B' : n < 1048576 ? Math.round(n / 1024) + ' KB' : (n / 1048576).toFixed(1) + ' MB');
const svgIcon = (icon: string, x: number, y: number, s: number, css = '') => `<g transform="translate(${x - s / 2},${y - s / 2})" class="${css}">${icon.replace('<svg ', `<svg width="${s}" height="${s}" `)}</g>`;

/** `again`: the chosen item is the one used last, taken by dropping on the middle. */
function wheelSvg(wheel: Wheel, list: string[], chosen: number, files: Dropped[], again: boolean) {
  const name = files.length > 1 ? `${files.length} ${L('dosya', 'files')}` : files[0].name;
  const what = !list.length ? L('Bu dosya için yok', 'Nothing for this') : name.length > 19 ? name.slice(0, 10) + '…' + name.slice(-8) : name;
  const middle = chosen >= 0 ? label(list[chosen]) : wheelName(wheel);
  return `<svg class="file-wheel ${wheel} ${list.length < 8 ? 'few' : list.length > 10 ? 'many' : ''}" viewBox="0 0 320 320"><circle cx="160" cy="160" r="149" class="wheel-base"/>
    ${list.map((id, i) => {
      const { x, y } = point(101, angle(list.length, i)), out = point(5, angle(list.length, i));
      // A single petal would be a ring without a gap, which an arc cannot draw.
      const shape = list.length > 1 ? `<path d="${petal(list.length, i)}"/>` : `<path fill-rule="evenodd" d="M160 ${160 - RADIUS}a${RADIUS} ${RADIUS} 0 1 1-.01 0zM160 ${160 - INNER}a${INNER} ${INNER} 0 1 0 .01 0z"/>`;
      return `<g data-mode="${id}" class="${i === chosen ? 'selected' : ''}" style="--dx:${(out.x - 160).toFixed(1)}px;--dy:${(out.y - 160).toFixed(1)}px">${shape}
        ${svgIcon(iconOf(id), x, y - 9, 18)}<text x="${x}" y="${y + 13}">${esc(label(id))}</text></g>`;
    }).join('')}
    ${svgIcon(chosen >= 0 ? iconOf(list[chosen]) : kindIcon[common(files)], 160, 131, 20, 'wheel-icon')}
    <text x="160" y="158" class="wheel-name">${esc(middle)}</text>
    <text x="160" y="171" class="wheel-files">${esc(again && chosen >= 0 ? L('Yinelemek için ortaya bırak', 'Drop here to repeat') : what)}</text>
    ${wheels().map(([, w, k], i) => `<g class="wheel-key ${w === wheel ? 'on' : ''}"><rect x="${113 + i * 32}" y="180" width="30" height="14" rx="5"/><text x="${128 + i * 32}" y="190">${k}</text></g>`).join('')}</svg>`;
}

const LAST = 'reminote.island.last';
/** What was used last, per wheel and kind of file. */
function used(): Record<string, string> {
  try { return JSON.parse(localStorage.getItem(LAST) ?? '{}') ?? {}; } catch { return {}; }
}

type Work = { progress(n: number): void; signal: AbortSignal };
const types: Record<string, string> = { jpg: 'image/jpeg', png: 'image/png', webp: 'image/webp', gif: 'image/gif', bmp: 'image/bmp', svg: 'image/svg+xml', avif: 'image/avif', pdf: 'application/pdf', mp4: 'video/mp4', mov: 'video/quicktime', mkv: 'video/x-matroska', webm: 'video/webm', mp3: 'audio/mpeg', m4a: 'audio/mp4', wav: 'audio/wav', flac: 'audio/flac', ogg: 'audio/ogg' };

/** One result as it is, several in a ZIP. */
async function bundle(list: { name: string; blob: Blob }[], name: string): Promise<Result[]> {
  if (list.length === 1) return [{ ...list[0], from: 0 }];
  const { zipSync } = await import('fflate'), entries: Record<string, Uint8Array> = {};
  for (const { name, blob } of list) {
    let free = name;
    for (let n = 2; entries[free]; n++) free = name.replace(/(\.[^.]*)?$/, (e) => ` (${n})${e}`);
    entries[free] = new Uint8Array(await blob.arrayBuffer());
  }
  return [{ name: name + '.zip', blob: new Blob([zipSync(entries, { level: 6 }) as BlobPart]), from: 0 }];
}
const suffixOf = (item: string) => label(item).toLocaleLowerCase(locale()).replace(/\s+/g, '-');

/** Pictures, documents and archives that need no more questions. */
async function work(wheel: Wheel, item: string, files: File[], job: Work): Promise<Result[]> {
  const kind = common(files.map((f) => ({ name: f.name, dir: false, size: f.size }))), suffix = suffixOf(item);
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
  if (item === 'zip') {
    if (files.length > 1) return bundle(files.map((f) => ({ name: f.name, blob: f })), stem(files[0].name));
    const { zipSync } = await import('fflate');
    return [{ name: stem(files[0].name) + '.zip', blob: new Blob([zipSync({ [files[0].name]: new Uint8Array(await files[0].arrayBuffer()) }) as BlobPart]), from: 0 }];
  }
  if (['document', 'table', 'subtitle', 'office'].includes(kind)) {
    const { convertText, printableHtml, sheetFiles } = await import('./island-text');
    const bytes = async (f: File) => new Uint8Array(await f.arrayBuffer());
    if (item === 'pdf') return each(async (file) => {
      const pdf = byOffice(file.name) ? await shell!.office(files.indexOf(file)) : await shell!.print(await printableHtml(file.name, await bytes(file), extension(file.name), locale()));
      return { ext: 'pdf', blob: new Blob([pdf]) };
    });
    // Every sheet becomes a file of its own.
    if ((item === 'csv' || item === 'tsv') && files.length === 1 && extension(files[0].name) === 'xlsx') {
      return bundle(sheetFiles(files[0].name, await bytes(files[0]), item, locale()).map((s) => ({ name: s.name, blob: new Blob([s.data as BlobPart]) })), stem(files[0].name));
    }
    return each(async (file) => ({ ext: item, blob: new Blob([convertText(file.name, await bytes(file), extension(file.name), item, locale()) as BlobPart]) }));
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
      return bundle(pages, stem(files[0].name));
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
    return bundle(pages, `${stem(files[0].name)}-${suffix}`);
  }
  if (item === 'collage') return [{ name: `${stem(files[0].name)}-${suffix}.jpg`, blob: await im.encode(im.collage(await Promise.all(files.slice(0, 30).map((f) => im.canvasOf(f, 1600)))), 'jpg'), from: 0 }];
  return each(async (file) => {
    if (extension(file.name) === 'pdf') return { ext: 'pdf', add: suffix, blob: item === 'rotate' ? await im.turnPdf(file) : await im.stripPdf(file) };
    const c = await im.canvasOf(file);
    if (wheel === 'convert') return { ext: item, blob: await im.encode(c, item) };
    const own = im.sameFormat(file.name);
    if (item === 'compress') {
      const ext = own === 'jpg' ? 'jpg' : 'webp';
      return { ext, add: suffix, blob: await im.encode(c, ext, 0.72) };
    }
    return { ext: own, add: suffix, blob: await im.encode(item === 'rotate' ? im.turned(c) : item === 'gray' ? im.gray(c) : item === 'frame' ? im.framed(c) : c, own) };
  });
}

function reason(e: unknown): string {
  if (e instanceof Error && 'tr' in e) return L(String(e.tr), e.message);
  const text = e instanceof Error ? e.message : String(e);
  const said: [RegExp, string][] = [
    [/^setup$/, L('Ses ve video için FFmpeg gerekiyor.', 'Sound and video need FFmpeg.')],
    [/^no sound$/, L('Bu dosyada ses yok.', 'The file has no sound.')],
    [/^no picture$/, L('Bu dosyada görüntü yok.', 'The file has no picture.')],
    [/^small already$/, L('Dosya zaten küçük, yenisi kaydedilmedi.', 'Already small, so nothing was saved.')],
    [/^size$/, L('Bu boyuta indirilemiyor. Daha büyük bir boyut seç.', 'It cannot be made that small. Choose a larger size.')],
    [/^(range|area)$/, L('Seçilen bölüm dosyanın dışında kalıyor.', 'The chosen part is outside the file.')],
    [/^download: checksum/, L('İndirilen dosya doğrulanamadı, kurulmadı.', 'The download could not be verified and was not installed.')],
    [/^download|error sending request/, L('İndirilemedi. Bağlantını kontrol edip yeniden dene.', 'The download failed. Check your connection and try again.')],
    [/encrypted/i, L('Dosya parolayla korunuyor.', 'The file has a password.')],
    [/^archive$/, L('Arşiv açılamadı.', 'The archive could not be opened.')],
    [/Too large/, L('Dosya en fazla 1 GB olabilir.', 'Files can be up to 1 GB.')],
    [/^print: no/, L('PDF oluşturacak bir tarayıcı ya da LibreOffice bulunamadı.', 'No browser or LibreOffice was found to make the PDF.')],
    [/^print:/, L('PDF oluşturulamadı. Dosya çok büyük ya da bozuk olabilir.', 'The PDF could not be made. The file may be too large or damaged.')],
    [/No space left|os error 112|not enough space/i, L('Diskte yer kalmadı.', 'The disk is full.')],
    [/^unreadable$|^ffmpeg:|^play$|decode|EncodingError|unrecognizable|invalid zip|Failed to parse|No PDF header|Invalid PDF/i, L('Dosya okunamadı ya da bozuk.', 'The file could not be read, or is damaged.')],
  ];
  return said.find(([pattern]) => pattern.test(text))?.[1] ?? text;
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
  let key = 0, over: Dropped[] = [], at: [number, number] | null = null, anchor: [number, number] | null = null;
  let chosen = -1, drawn = '';
  let abort = new AbortController(), leaving = 0;
  let progress: (n: number) => void = () => {};
  void island.printers().then(setPrinters, () => {});
  island.onProgress((n) => progress(n));

  function draw() {
    const wheel = byKey(key);
    // Until files come in this may be a drag of something else, so nothing shows.
    if (!wheel || !over.length) { if (drawn) { drawn = ''; host.innerHTML = ''; } return; }
    const list = items(wheel, over);
    const box = Math.min(440, innerWidth * 0.96, innerHeight * 0.96);
    const moved = at && anchor && Math.hypot(at[0] - anchor[0], at[1] - anchor[1]) > 14;
    chosen = moved ? sector(list.length, ((at![0] - innerWidth / 2) * 320) / box + 160, ((at![1] - innerHeight / 2) * 320) / box + 160, INNER, RADIUS + 12) : -1;
    const again = chosen < 0;
    if (again) chosen = list.indexOf(used()[`${wheel}.${common(over)}`]);
    const shape = `${key}/${over.map((f) => f.name).join('/')}`, next = `${shape}/${chosen}/${again}`;
    if (next === drawn) return;
    const fresh = !drawn.startsWith(shape + '/');
    drawn = next;
    const markup = wheelSvg(wheel, list, chosen, over, again);
    if (fresh) { host.innerHTML = markup; return; }
    // The petals stay the same elements, so that they can move from one state to the other.
    const now = document.createElement('div'), old = host.firstElementChild!;
    now.innerHTML = markup;
    const from = [...now.firstElementChild!.children];
    [...old.children].forEach((el, i) => {
      if ((el as HTMLElement).dataset.mode) el.setAttribute('class', from[i].getAttribute('class') ?? '');
      else if (el.outerHTML !== from[i].outerHTML) el.replaceWith(from[i].cloneNode(true));
    });
  }
  island.onKeys((next) => {
    if (next && !key) { clearTimeout(leaving); abort.abort(); anchor = at = null; over = []; host.innerHTML = drawn = ''; }
    key = next;
    draw();
  });
  void island.keys().then((now) => { if (!key) { key = now; draw(); } });
  island.onDrag((drag) => {
    if (drag.leave) { over = []; at = anchor = null; return draw(); }
    if (drag.files) over = drag.files;
    if (drag.at) { at = drag.at; anchor ??= at; }
    draw();
    if (!drag.drop) return;
    const wheel = byKey(key), files = over, item = wheel && chosen >= 0 ? items(wheel, files)[chosen] : undefined;
    key = 0;
    over = [];
    draw();
    if (wheel && item) void run(wheel, item, files);
  });

  function card(title: string, detail: string, more = '') {
    host.innerHTML = `<section class="island-card" role="status"><div><strong>${esc(title)}</strong><small title="${esc(detail)}">${esc(detail)}</small></div><nav>${more}</nav></section>`;
    return host.firstElementChild as HTMLElement;
  }
  /** The result stays for a while, longer under the pointer. */
  function finish(title: string, detail: string, saved: boolean, failed = false) {
    const el = card(title, detail, `${saved ? `<button class="btn" data-undo>${L('Geri al', 'Undo')}</button><button class="btn primary" data-reveal>${L('Klasörde göster', 'Show in folder')}</button>` : ''}<button class="icon-btn" data-close aria-label="${L('Kapat', 'Close')}">${icons.close}</button>`);
    el.classList.toggle('failed', failed);
    el.classList.toggle('good', saved);
    void island.tell('card').then(() => island.tell('done'));
    const close = () => { if (el.isConnected) { host.innerHTML = ''; void island.tell('close'); } };
    const wait = () => { clearTimeout(leaving); leaving = window.setTimeout(close, failed ? 9000 : 6000); };
    wait();
    el.onpointerenter = () => clearTimeout(leaving);
    el.onpointerleave = wait;
    el.querySelector<HTMLElement>('[data-close]')!.onclick = close;
    const undo = el.querySelector<HTMLElement>('[data-undo]');
    if (undo) undo.onclick = () => {
      clearTimeout(leaving);
      island.tell('undo').then(() => finish(L('Geri alındı', 'Undone'), L('Oluşan dosya çöp kutusuna taşındı.', 'The new file is in the trash.'), false),
        (e) => finish(L('Geri alınamadı', 'Could not undo'), reason(e), false, true));
    };
    const reveal = el.querySelector<HTMLElement>('[data-reveal]');
    if (reveal) reveal.onclick = () => { void island.tell('reveal'); close(); };
  }
  const nameOf = (path: string) => path.split(/[\\/]/).at(-1)!;
  const made = (paths: string[], bytes = 0) => finish(L('Hazır', 'Done'), [paths.length > 1 ? `${paths.length} ${L('dosya', 'files')}` : nameOf(paths[0]), ...(bytes ? [size(bytes)] : [])].join(' · '), true);
  async function keep(results: Result[]) {
    const paths: string[] = [];
    for (const r of results) paths.push(await island.save(r.from, r.name, r.blob));
    made(paths, results.reduce((n, r) => n + r.blob.size, 0));
  }

  /** A card with a bar and a way out, for as long as the work takes. */
  function busy(title: string, detail: string) {
    const el = card(title, detail, `<button class="btn" data-stop>${L('Vazgeç', 'Cancel')}</button>`);
    el.insertAdjacentHTML('beforeend', '<progress></progress>');
    const bar = el.querySelector('progress')!, small = el.querySelector('small')!, own = abort;
    el.querySelector<HTMLElement>('[data-stop]')!.onclick = () => { own.abort(); void island.tell('stop'); host.innerHTML = ''; void island.tell('close'); };
    return { say: (text: string) => { small.textContent = text; }, step: (n: number) => { if (n > 0) bar.value = Math.min(1, n); } };
  }
  /** FFmpeg, fetched once with the user's consent. False when they would rather not. */
  async function ready(signal: AbortSignal): Promise<boolean> {
    const has = await island.setup(false);
    if (has.ready) return true;
    if (!has.megabytes) throw Error(L('Ses ve video için FFmpeg gerekiyor. Sistemine kurup yeniden dene.', 'Sound and video need FFmpeg. Install it on your system and try again.'));
    const yes = await new Promise<boolean>((resolve) => {
      const el = card(L('Ses ve video için bir kez kurulum', 'One setup for sound and video'), L(`Açık kaynaklı FFmpeg indirilecek (${has.megabytes} MB). Dosyaların bilgisayarında kalır.`, `The open-source FFmpeg will be downloaded (${has.megabytes} MB). Your files stay on this computer.`),
        `<button class="btn" data-no>${L('Vazgeç', 'Cancel')}</button><button class="btn primary" data-yes>${L('İndir ve devam et', 'Download and continue')}</button>`);
      el.classList.add('ask');
      el.querySelector<HTMLElement>('[data-no]')!.onclick = () => resolve(false);
      el.querySelector<HTMLElement>('[data-yes]')!.onclick = () => resolve(true);
      signal.addEventListener('abort', () => resolve(false), { once: true });
      void island.tell('card');
    });
    if (!yes) return false;
    const b = busy(L('FFmpeg indiriliyor', 'Downloading FFmpeg'), `${has.megabytes} MB`);
    progress = b.step;
    const now = await island.setup(true);
    if (!now.ready) throw Error('download');
    return true;
  }
  const info = async (n: number): Promise<MediaInfo> => JSON.parse(new TextDecoder().decode(await island.look(n, 'info')));

  async function media(wheel: Wheel, item: string, dropped: Dropped[], signal: AbortSignal) {
    if (!(await ready(signal))) { host.innerHTML = ''; return void island.tell('close'); }
    const title = wheel === 'convert' ? label(item) : names()[item][0], detail = dropped.length > 1 ? `${dropped.length} ${L('dosya', 'files')}` : dropped[0].name;
    let b = busy(title, detail);
    await island.tell('card');
    if (item === 'snapshot') {
      const shots: { name: string; blob: Blob }[] = [];
      for (const [n, f] of dropped.entries()) {
        const { duration } = await info(n);
        for (let i = 0; i < 6; i++) {
          signal.throwIfAborted();
          shots.push({ name: `${stem(f.name)}-${i + 1}.jpg`, blob: new Blob([await island.look(n, 'frame', (duration * (i + 0.5)) / 6)]) });
          b.step(shots.length / (6 * dropped.length));
        }
      }
      return keep(await bundle(shots, `${stem(dropped[0].name)}-${suffixOf(item)}`));
    }
    let job: Job = wheel === 'convert' ? { op: 'convert', to: item } : { op: item };
    if (['compress', 'trim', 'crop', 'redact', 'bleep', 'resize', 'speed', 'split'].includes(item) && wheel === 'tools') {
      const { askMedia } = await import('./island-media-tools');
      progress = b.step;
      const wanted = await askMedia(item, dropped, { info, preview: (n) => island.look(n, 'preview'), read: (n) => island.read(n) }, asker(title, dropped, signal, b.say));
      if (signal.aborted) return;
      if (!wanted) { host.innerHTML = ''; return void island.tell('close'); }
      job = wanted;
      b = busy(title, detail);
      await island.tell('card');
    }
    const suffix = wheel === 'convert' ? '' : suffixOf(item), count = job.op === 'join' ? 1 : dropped.length, paths: string[] = [], problems: string[] = [];
    for (let n = 0; n < count; n++) {
      if (count > 1) b.say(`${n + 1}/${count} · ${dropped[n].name}`);
      progress = (part) => b.step((n + part) / count);
      // One damaged file does not stop the others.
      try { paths.push(...await island.media(n, job, suffix)); } catch (e) {
        if (signal.aborted || count === 1) throw e;
        problems.push(`${dropped[n].name}: ${reason(e)}`);
      }
    }
    if (!paths.length) throw Error(problems[0]);
    if (problems.length) return finish(L(`${paths.length} hazır, ${problems.length} olmadı`, `${paths.length} done, ${problems.length} failed`), problems.join(' · '), true);
    made(paths);
  }
  const asker = (title: string, dropped: Dropped[], signal: AbortSignal, say: (s: string) => void): Ask => ({
    host, title, signal, open: () => island.tell('tools'), copy: (s) => island.tell('text', s), note: (s) => handOver('note', stem(dropped[0].name), s), progress: say,
  });

  async function run(wheel: Wheel, item: string, dropped: Dropped[]) {
    abort = new AbortController();
    const { signal } = abort, title = label(item), kind = common(dropped);
    localStorage.setItem(LAST, JSON.stringify({ ...used(), [`${wheel}.${kind}`]: item }));
    await island.tell('take');
    try {
      if (item === 'path') { await island.tell('paths'); return finish(L('Yol kopyalandı', 'Path copied'), dropped.map((f) => f.name).join(', '), false); }
      if (item === 'open') { await island.tell('files'); return void island.tell('close'); }
      if (byFfmpeg(kind, wheel, item)) return await media(wheel, item, dropped, signal);
      const b = busy(title, dropped.length > 1 ? `${dropped.length} ${L('dosya', 'files')}` : dropped[0].name);
      await island.tell('card');
      if (item === 'extract') {
        const folders: string[] = [];
        for (const n of dropped.keys()) { folders.push(await island.unpack(n)); b.step((n + 1) / dropped.length); }
        return made(folders);
      }
      const files: File[] = [];
      for (const [i, f] of dropped.entries()) files.push(new File([await island.read(i)], f.name, { type: types[extension(f.name)] ?? '' }));
      signal.throwIfAborted();
      setRescue(async (file) => new Blob([await island.look(files.indexOf(file), 'picture')]));

      if (item === 'note' || item === 'todo') {
        const { decode } = await import('./island-text');
        const readable = ['document', 'table', 'subtitle'].includes(kind);
        const parts = await Promise.all(files.map(async (f) => (readable && f.size < 1_000_000 && !PACKED.includes(extension(f.name)) ? decode(new Uint8Array(await f.arrayBuffer())) : f.name)));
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
        const lines = await Promise.all(files.map(async (f) => [...new Uint8Array(await crypto.subtle.digest('SHA-256', await f.arrayBuffer()))].map((x) => x.toString(16).padStart(2, '0')).join('')));
        await island.tell('text', lines.length > 1 ? lines.map((h, i) => `${h}  ${files[i].name}`).join('\n') : lines[0]);
        return finish(L('SHA-256 kopyalandı', 'SHA-256 copied'), lines[0], false);
      }
      if (wheel === 'tools' && ['crop', 'redact', 'organize', 'ocr', 'resize'].includes(item)) {
        const ui = await import('./island-tools');
        const results = await ui.ask(item, files, asker(title, dropped, signal, b.say));
        if (signal.aborted) return;
        if (!results) { host.innerHTML = ''; return void island.tell('close'); }
        return await keep(results);
      }
      const results = await work(wheel, item, files, { signal, progress: b.step });
      signal.throwIfAborted();
      const smaller = results.filter((r) => r.blob.size < files[r.from].size);
      if (item === 'compress' && !smaller.length) return finish(title, reason('small already'), false);
      await keep(item === 'compress' ? smaller : results);
    } catch (e) {
      if (signal.aborted) return;
      console.error(e);
      finish(`${title}: ${L('olmadı', 'failed')}`, reason(e), false, true);
    } finally {
      progress = () => {};
    }
  }
  island.onClosed(() => { abort.abort(); void island.tell('stop'); host.innerHTML = ''; });
  // The language is chosen in the main window.
  window.addEventListener('storage', (e) => { if (e.key === 'reminote.locale') location.reload(); });
}

void initializeLocale().then(() => { if (shell) start(shell); });
