// The shelf (the last ten copies) and the screen snip: two small desktop windows that work without the
// main one. rust/desktop/src/shelf.rs follows the clipboard and takes the pictures.
import './style.css';
import './shelf.css';
import { desktop, type ShelfItem } from './desktop';
import { handOver } from './island-note';
import { initializeLocale, locale } from './i18n';
import { icons } from './icons';

const host = document.getElementById('shelf')!;
const L = (tr: string, en: string) => (locale() === 'tr' ? tr : en);
const esc = (s: unknown) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
type Shell = NonNullable<NonNullable<typeof desktop>['shelf']>;

/** Reads the text of a picture on this computer. Small print is read better at twice the size. */
async function read(c: HTMLCanvasElement, progress: (s: string) => void, signal: AbortSignal) {
  const { documentText } = await import('./document-text');
  const scale = Math.max(c.width, c.height) < 2000 ? 2 : 1, big = document.createElement('canvas');
  big.width = c.width * scale;
  big.height = c.height * scale;
  const x = big.getContext('2d')!;
  x.imageSmoothingQuality = 'high';
  x.fillStyle = '#fff';
  x.fillRect(0, 0, big.width, big.height);
  x.drawImage(c, 0, 0, big.width, big.height);
  const text = (await documentText(new File([await png(big)], 'metin.png', { type: 'image/png' }), progress, signal)).trim();
  if (!text) throw Error(L('Metin bulunamadı.', 'No text found.'));
  return text;
}
const png = (c: HTMLCanvasElement) => new Promise<Blob>((ok, no) => c.toBlob((b) => (b ? ok(b) : no(Error('PNG'))), 'image/png'));
const pixels = (c: HTMLCanvasElement) => c.getContext('2d')!.getImageData(0, 0, c.width, c.height);
const fileName = (time = Date.now()) => {
  const d = new Date(time), two = (n: number) => String(n).padStart(2, '0');
  return `${L('Ekran', 'Screen')} ${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}.${two(d.getMinutes())}.${two(d.getSeconds())}.png`;
};
const signInFirst = () => L('Önce Reminote’ta oturum aç.', 'Sign in to Reminote first.');
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const textView = (text: string) => `<div class="shelf-text"><textarea spellcheck="false" aria-label="${L('Okunan metin', 'Text')}">${esc(text)}</textarea>
  <nav><button class="btn primary" data-do="copy-text">${L('Kopyala', 'Copy')}</button><button class="btn" data-do="note-text">${L('Not yap', 'Make a note')}</button><button class="btn" data-do="back">${L('Kapat', 'Close')}</button></nav></div>`;

function shelf(shell: Shell) {
  let pinned = false, items: ShelfItem[] = [], reading: AbortController | undefined;
  const urls = new Map<number, string>();
  host.innerHTML = `<section class="shelf"><header><strong>${L('Askı', 'Shelf')}</strong>
      <button class="icon-btn" data-do="snip" title="${L('Ekran alıntısı', 'Screen snip')}" aria-label="${L('Ekran alıntısı', 'Screen snip')}">${icons.scissors}</button>
      <button class="icon-btn" data-do="ocr" title="${L('Ekrandan metin oku', 'Read text from the screen')}" aria-label="${L('Ekrandan metin oku', 'Read text from the screen')}">${icons.scanText}</button>
      <button class="icon-btn" data-do="pin" aria-pressed="false" title="${L('Açık tut', 'Keep open')}" aria-label="${L('Açık tut', 'Keep open')}">${icons.pin}</button>
      <button class="icon-btn" data-do="close" title="${L('Kapat', 'Close')}" aria-label="${L('Kapat', 'Close')}">${icons.close}</button></header>
    <main></main><div class="shelf-foot"><span role="status"></span><span class="shelf-switch"></span></div></section>`;
  const main = host.querySelector('main')!, status = host.querySelector('[role=status]')!, foot = host.querySelector<HTMLElement>('.shelf-switch')!;
  foot.style.flex = 'none';

  async function picture(id: number) {
    if (!urls.has(id)) urls.set(id, URL.createObjectURL(new Blob([await shell.picture(id)], { type: items.find((i) => i.id === id)?.type })));
    return urls.get(id)!;
  }
  async function canvas(id: number) {
    const image = new Image();
    image.src = await picture(id);
    await image.decode();
    const c = document.createElement('canvas');
    c.width = image.naturalWidth;
    c.height = image.naturalHeight;
    c.getContext('2d')!.drawImage(image, 0, 0);
    return c;
  }
  async function draw() {
    const now = await shell.list();
    items = now.items;
    for (const [id, url] of urls) if (!items.some((i) => i.id === id)) { URL.revokeObjectURL(url); urls.delete(id); }
    foot.innerHTML = now.on ? `${items.length ? `<button class="btn" data-do="clear">${L('Temizle', 'Clear')}</button> ` : ''}<button class="btn" data-do="off">${L('İzlemeyi durdur', 'Stop following')}</button>` : '';
    if (main.querySelector('.shelf-text')) return;
    main.className = 'shelf-list';
    const start = now.on ? '' : `<div class="shelf-empty"><p>${L('Askı açıkken kopyaladığın metinler ve görseller burada durur: en çok 10 öğe, yalnızca bellekte. Reminote kapanınca silinir. Parola yöneticilerinin işaretlediği kopyalar alınmaz, ama elle kopyaladığın parolalar alınır.', 'While the shelf is on, texts and pictures you copy stay here: up to 10, in memory only, gone when Reminote quits. Copies marked by password managers are left out, passwords you copy by hand are not.')}</p><button class="btn primary" data-do="on">${L('Askı’yı aç', 'Turn the shelf on')}</button></div>`;
    main.innerHTML = start + (now.on && !items.length ? `<p class="shelf-empty">${L('Bir metin ya da görsel kopyala, burada görünür.', 'Copy a text or a picture and it shows up here.')}</p>` : '') + items.map((i, n) => `<article class="shelf-item" data-id="${i.id}">
        <button data-do="copy" title="${L('Kopyala', 'Copy')}">${i.text === undefined ? `<img alt="${L('Görsel', 'Picture')}">` : `<pre>${esc(i.text.trim().slice(0, 600))}</pre>`}</button>
        <footer><small>${n < 9 ? n + 1 : 0} · ${new Date(i.time).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' })}</small>
          ${i.text === undefined ? `<button class="icon-btn" data-do="read" title="${L('Metni oku', 'Read text')}" aria-label="${L('Metni oku', 'Read text')}">${icons.scanText}</button><button class="icon-btn" data-do="save" title="${L('Dosyaya kaydet', 'Save as file')}" aria-label="${L('Dosyaya kaydet', 'Save as file')}">${icons.download}</button>` : `<button class="icon-btn" data-do="note" title="${L('Not yap', 'Make a note')}" aria-label="${L('Not yap', 'Make a note')}">${icons.note}</button>`}
          <button class="icon-btn" data-do="remove" title="${L('Sil', 'Remove')}" aria-label="${L('Sil', 'Remove')}">${icons.trash}</button></footer></article>`).join('');
    for (const el of main.querySelectorAll<HTMLElement>('.shelf-item')) {
      const image = el.querySelector('img');
      if (image) void picture(Number(el.dataset.id)).then((url) => { image.src = url; }, () => {});
    }
  }
  const say = (s: string) => { status.textContent = s; };
  async function copy(item: ShelfItem) {
    if (item.text !== undefined) await shell.tell('text', item.text);
    else await shell.copy(pixels(await canvas(item.id)), item.id);
    if (pinned) say(L('Kopyalandı', 'Copied'));
    else await shell.tell('close');
  }
  async function act(what: string, id: number) {
    const item = items.find((i) => i.id === id);
    say('');
    if (what === 'snip' || what === 'ocr') return shell.tell('snip', what === 'ocr' ? 'ocr' : '');
    if (what === 'close') return shell.tell('close');
    if (what === 'pin') {
      pinned = !pinned;
      const b = host.querySelector('[data-do=pin]')!;
      b.classList.toggle('on', pinned);
      b.setAttribute('aria-pressed', String(pinned));
      return shell.tell('pin', pinned);
    }
    if (what === 'on' || what === 'off') { await shell.tell('on', what === 'on'); return draw(); }
    if (what === 'clear') { await shell.tell('clear'); return draw(); }
    if (what === 'back') { main.innerHTML = ''; return draw(); }
    if (what === 'copy-text') { await shell.tell('text', main.querySelector('textarea')!.value); return say(L('Kopyalandı', 'Copied')); }
    if (what === 'note-text') { if (!(await handOver('note', L('Okunan metin', 'Text from a picture'), main.querySelector('textarea')!.value))) say(signInFirst()); return; }
    if (!item) return;
    if (what === 'copy') return copy(item);
    if (what === 'remove') { await shell.tell('remove', id); return draw(); }
    if (what === 'note') { if (!(await handOver('note', '', item.text!))) say(signInFirst()); return; }
    if (what === 'save') { say((await shell.save(fileName(item.time), await png(await canvas(id)))).split(/[\\/]/).at(-1)!); return; }
    if (what === 'read') {
      reading?.abort();
      const { signal } = reading = new AbortController();
      const text = await read(await canvas(id), say, signal);
      say('');
      main.className = 'shelf-reading';
      main.innerHTML = textView(text);
    }
  }
  host.onclick = (e) => {
    const b = (e.target as Element).closest<HTMLElement>('[data-do]');
    if (b) void act(b.dataset.do!, Number(b.closest<HTMLElement>('[data-id]')?.dataset.id)).catch((error) => say(message(error)));
  };
  document.addEventListener('keydown', (e) => {
    if (e.target instanceof HTMLTextAreaElement && e.key !== 'Escape') return;
    if (e.key === 'Escape') void act(main.querySelector('.shelf-text') ? 'back' : 'close', 0);
    const item = /^\d$/.test(e.key) && !e.ctrlKey && !e.altKey && !main.querySelector('.shelf-text') ? items[(Number(e.key) || 10) - 1] : undefined;
    if (item) void copy(item).catch((error) => say(message(error)));
  });
  shell.onChange(() => void draw());
  void draw();
}

function snip(shell: Shell) {
  let end: AbortController | undefined;
  const close = () => { end?.abort(); host.innerHTML = ''; void shell.tell('close'); };
  async function start() {
    const mode = await shell.mode();
    if (mode === null) return;
    end?.abort();
    const { signal } = end = new AbortController();
    const data = await shell.screen(), head = new DataView(data);
    if (signal.aborted) return;
    host.innerHTML = `<div class="snip"><canvas></canvas><div class="snip-shade"></div>
      <p class="snip-hint">${mode === 'ocr' ? L('Metni okunacak alanı çiz', 'Draw around the text to read') : L('Alanı çiz', 'Draw an area')} · ${L('Enter: tüm ekran · Esc: vazgeç', 'Enter: whole screen · Esc: cancel')}</p></div>`;
    const root = host.firstElementChild as HTMLElement, screen = root.querySelector('canvas')!;
    screen.width = head.getUint32(0, true);
    screen.height = head.getUint32(4, true);
    screen.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(data, 8), screen.width, screen.height), 0, 0);
    let area = { x: 0, y: 0, width: 0, height: 0 }, busy = false;
    const say = (s: string) => { const el = root.querySelector('.snip-bar [role=status]'); if (el) el.textContent = s; };
    const show = () => {
      root.querySelector('.snip-shade')?.remove();
      let el = root.querySelector<HTMLElement>('.snip-area');
      if (!el) { el = document.createElement('div'); el.className = 'snip-area'; root.append(el); }
      el.style.cssText = `left:${area.x}px;top:${area.y}px;width:${area.width}px;height:${area.height}px`;
      el.innerHTML = `<small>${Math.round((area.width * screen.width) / innerWidth)} × ${Math.round((area.height * screen.height) / innerHeight)}</small>`;
    };
    const cut = () => {
      const kx = screen.width / innerWidth, ky = screen.height / innerHeight, c = document.createElement('canvas');
      c.width = Math.max(1, Math.round(area.width * kx));
      c.height = Math.max(1, Math.round(area.height * ky));
      c.getContext('2d')!.drawImage(screen, -Math.round(area.x * kx), -Math.round(area.y * ky));
      return c;
    };
    async function act(what: string) {
      if (what === 'close' || what === 'back') return close();
      if (busy) return;
      busy = true;
      try {
        const area = root.querySelector('textarea');
        if (what === 'copy-text') { await shell.tell('text', area!.value); return close(); }
        if (what === 'note-text') {
          if (await handOver('note', L('Okunan metin', 'Text from the screen'), area!.value)) return close();
          root.querySelector('.snip-text nav')!.insertAdjacentHTML('beforeend', `<small role="alert">${esc(signInFirst())}</small>`);
          return;
        }
        const c = cut();
        if (what === 'copy') { await shell.copy(pixels(c)); return close(); }
        if (what === 'save') { await shell.save(fileName(), await png(c)); return close(); }
        say(L('Okunuyor…', 'Reading…'));
        const text = await read(c, say, signal);
        if (signal.aborted) return;
        root.querySelector('.snip-bar')?.remove();
        root.insertAdjacentHTML('beforeend', textView(text).replace('shelf-text', 'shelf-text snip-text'));
        root.querySelector('textarea')!.focus();
      } catch (e) {
        if (!signal.aborted) say(message(e));
      } finally { busy = false; }
    }
    const chosen = () => {
      root.querySelector('.snip-hint')?.remove();
      root.querySelector('.snip-bar')?.remove();
      const bar = document.createElement('div');
      bar.className = 'snip-bar';
      bar.innerHTML = `<button class="btn primary" data-do="copy">${L('Kopyala', 'Copy')}</button><button class="btn" data-do="save">${L('Kaydet', 'Save')}</button><button class="btn" data-do="read">${L('Metni oku', 'Read text')}</button><span role="status"></span><button class="icon-btn" data-do="close" aria-label="${L('Kapat', 'Close')}">${icons.close}</button>`;
      root.append(bar);
      // Under the area, or inside it at the bottom of the screen.
      const { offsetWidth: w, offsetHeight: h } = bar, below = area.y + area.height + 10;
      bar.style.left = Math.max(8, Math.min(innerWidth - w - 8, area.x + area.width - w)) + 'px';
      bar.style.top = (below + h + 8 < innerHeight ? below : area.y - h - 10 > 8 ? area.y - h - 10 : innerHeight - h - 60) + 'px';
      if (mode === 'ocr') void act('read');
    };
    root.onpointerdown = (e) => {
      if (e.button || busy || (e.target as Element).closest('.snip-bar, .snip-text') || root.querySelector('.snip-text')) return;
      const from = { x: e.clientX, y: e.clientY };
      root.querySelector('.snip-bar')?.remove();
      root.setPointerCapture(e.pointerId);
      root.onpointermove = (m) => {
        const x = Math.max(0, Math.min(innerWidth, m.clientX)), y = Math.max(0, Math.min(innerHeight, m.clientY));
        area = { x: Math.min(x, from.x), y: Math.min(y, from.y), width: Math.abs(x - from.x), height: Math.abs(y - from.y) };
        show();
      };
      root.onpointerup = root.onpointercancel = () => {
        root.onpointermove = root.onpointerup = root.onpointercancel = null;
        if (area.width > 4 && area.height > 4) chosen();
      };
    };
    root.onclick = (e) => { const b = (e.target as Element).closest<HTMLElement>('[data-do]'); if (b) void act(b.dataset.do!); };
    root.oncontextmenu = (e) => { e.preventDefault(); close(); };
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') return close();
      if (e.target instanceof HTMLTextAreaElement || (e.target as Element).closest?.('button')) return;
      const whole = !root.querySelector('.snip-bar');
      if (e.key === 'Enter' && whole) { area = { x: 0, y: 0, width: innerWidth, height: innerHeight }; show(); chosen(); }
      else if (!whole && (e.key === 'Enter' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'c'))) void act('copy');
    }, { signal });
    await shell.tell('ready');
  }
  shell.onSnip(() => void start().catch((e) => { console.error(e); close(); }));
  void start().catch(() => close());
}

void initializeLocale().then(() => {
  if (desktop?.shelf) (desktop.kind === 'snip' ? snip : shelf)(desktop.shelf);
  window.addEventListener('storage', (e) => { if (e.key === 'reminote.locale') location.reload(); });
});
