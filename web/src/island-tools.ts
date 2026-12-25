// The File Island's tools that need a look at the file first: crop, redact, resize, trim, pages, text.
import { locale } from './i18n';
import { icons } from './icons';
import { extension } from './island-catalog';
import { canvasOf, cropped, drawPages, encode, pickPages, redacted, resized, sameFormat, type Rect } from './island-image';

type Result = { name: string; blob: Blob; from: number };
type Ask = { host: HTMLElement; title: string; signal: AbortSignal; open(): Promise<void>; copy(text: string): Promise<void>; note(text: string): Promise<boolean>; progress(text: string): void };
const L = (tr: string, en: string) => (locale() === 'tr' ? tr : en);
const esc = (s: unknown) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const stem = (name: string) => name.replace(/\.[^.]+$/, '') || name;
const clock = (s: number) => `${Math.floor(s / 60)}:${(s % 60).toFixed(1).padStart(4, '0')}`;

/** Shows the tool and waits for its results; null when it was closed. */
export async function ask(item: string, files: File[], a: Ask): Promise<Result[] | null> {
  const file = files[0], suffix = a.title.toLocaleLowerCase(locale()).replace(/\s+/g, '-');
  const named = (f: File, ext: string) => `${stem(f.name)}-${suffix}.${ext}`;
  // What takes time comes before the window opens.
  const picture = ['crop', 'redact', 'resize'].includes(item) ? await canvasOf(file) : null;
  let text = '';
  if (item === 'ocr') {
    const { documentText } = await import('./document-text'), parts: string[] = [];
    for (const f of files) {
      const picture = extension(f.name) === 'pdf' ? f : new File([await encode(await canvasOf(f), 'png')], stem(f.name) + '.png', { type: 'image/png' });
      parts.push((files.length > 1 ? f.name + '\n' : '') + (await documentText(picture, a.progress, a.signal)).trim());
    }
    text = parts.join('\n\n').trim();
    if (!text) throw Error(L('Metin bulunamadı.', 'No text found.'));
  }
  if (a.signal.aborted) return null;
  a.host.innerHTML = `<section class="island-tools"><header><div><strong>${esc(a.title)}</strong><small>${esc(files.length > 1 ? `${files.length} ${L('dosya', 'files')}` : file.name)}</small></div>
      <button class="icon-btn" data-close aria-label="${L('Kapat', 'Close')}">${icons.close}</button></header>
    <div class="island-body"><div class="island-stage"></div><form class="island-side"></form></div></section>`;
  const root = a.host.firstElementChild as HTMLElement, stage = root.querySelector<HTMLElement>('.island-stage')!, side = root.querySelector('form')!;
  const urls: string[] = [];
  let end!: (r: Result[] | null) => void;
  const result = new Promise<Result[] | null>((resolve) => { end = resolve; });
  const keys = (e: KeyboardEvent) => { if (e.key === 'Escape') end(null); };
  document.addEventListener('keydown', keys);
  a.signal.addEventListener('abort', () => end(null), { once: true });
  root.querySelector<HTMLElement>('[data-close]')!.onclick = () => end(null);
  const submit = `<span class="spacer"></span><p role="alert"></p><button class="btn primary">${L('Kaydet', 'Save')}</button>`;
  const say = (s: string) => { side.querySelector('[role=alert]')!.textContent = s; };
  /** Runs the save once; a failure leaves the tool open. */
  const onSave = (make: () => Promise<Result[] | null>) => {
    side.onsubmit = async (e) => {
      e.preventDefault();
      const b = side.querySelector<HTMLButtonElement>('button.primary')!;
      b.disabled = true;
      say('');
      try { const r = await make(); if (r) end(r); } catch (error) { say((error as Error).message); }
      b.disabled = false;
    };
  };

  if (item === 'crop' || item === 'redact') {
    const c = picture!, crop = item === 'crop';
    let rects: Rect[] = [], ratio = 0;
    stage.innerHTML = `<div class="island-picture ${item}"></div>`;
    const box = stage.firstElementChild as HTMLElement;
    box.append(c);
    const show = () => {
      box.querySelectorAll('i').forEach((i) => i.remove());
      for (const r of rects) {
        const i = document.createElement('i');
        i.style.cssText = `left:${(r.x / c.width) * 100}%;top:${(r.y / c.height) * 100}%;width:${(r.width / c.width) * 100}%;height:${(r.height / c.height) * 100}%`;
        box.append(i);
      }
      const r = rects[0];
      side.querySelector('[data-size]')!.textContent = crop ? (r ? `${Math.round(r.width)} × ${Math.round(r.height)}` : `${c.width} × ${c.height}`) : `${rects.length} ${L('alan', 'areas')}`;
    };
    side.innerHTML = `<p>${crop ? L('Kalacak alanı fareyle çiz.', 'Draw the part to keep.') : L('Gizlenecek yerlerin üstünü çiz. Alanlar siyahla kapatılır ve geri açılamaz.', 'Draw over what to hide. The areas turn black for good.')}</p>
      ${crop ? `<div class="island-choices">${[['0', L('Serbest', 'Free')], ['1', '1:1'], [String(4 / 3), '4:3'], [String(3 / 4), '3:4'], [String(16 / 9), '16:9'], [String(9 / 16), '9:16']].map(([v, n], i) => `<button type="button" class="btn ${i ? '' : 'on'}" data-ratio="${v}">${n}</button>`).join('')}</div>` : `<button type="button" class="btn" data-undo>${L('Son alanı geri al', 'Undo the last area')}</button>`}
      <p data-size></p>${submit}`;
    const place = (e: PointerEvent) => {
      const b = c.getBoundingClientRect();
      return { x: Math.max(0, Math.min(c.width, ((e.clientX - b.left) * c.width) / b.width)), y: Math.max(0, Math.min(c.height, ((e.clientY - b.top) * c.height) / b.height)) };
    };
    box.onpointerdown = (e) => {
      const from = place(e), others = crop ? [] : rects;
      box.setPointerCapture(e.pointerId);
      box.onpointermove = (m) => {
        const to = place(m);
        let w = Math.abs(to.x - from.x), h = Math.abs(to.y - from.y);
        const left = to.x < from.x, up = to.y < from.y;
        if (ratio) {
          w = Math.min(Math.max(w, h * ratio), left ? from.x : c.width - from.x, (up ? from.y : c.height - from.y) * ratio);
          h = w / ratio;
        }
        rects = w > 3 && h > 3 ? [...others, { x: left ? from.x - w : from.x, y: up ? from.y - h : from.y, width: w, height: h }] : others;
        show();
      };
      box.onpointerup = box.onpointercancel = () => { box.onpointermove = null; };
    };
    side.onclick = (e) => {
      const b = (e.target as Element).closest<HTMLElement>('[data-ratio], [data-undo]');
      if (!b) return;
      if (b.dataset.ratio === undefined) rects = rects.slice(0, -1);
      else {
        ratio = Number(b.dataset.ratio);
        side.querySelectorAll('[data-ratio]').forEach((o) => o.classList.toggle('on', o === b));
        if (ratio) {
          const w = Math.min(c.width, c.height * ratio), h = w / ratio;
          rects = [{ x: (c.width - w) / 2, y: (c.height - h) / 2, width: w, height: h }];
        } else rects = [];
      }
      show();
    };
    show();
    onSave(async () => {
      if (!rects.length) { say(L('Önce bir alan çiz.', 'Draw an area first.')); return null; }
      const ext = sameFormat(file.name);
      return [{ name: named(file, ext), blob: await encode(crop ? cropped(c, rects[0]) : redacted(c, rects), ext), from: 0 }];
    });
  } else if (item === 'resize') {
    const c = picture!;
    stage.innerHTML = '<div class="island-picture" style="cursor: default"></div>';
    stage.firstElementChild!.append(c);
    side.innerHTML = `<label>${L('Genişlik (piksel)', 'Width (pixels)')}<input name="width" type="number" min="1" max="12000" required value="${Math.min(1280, c.width)}"></label>
      <div class="island-choices">${[640, 1080, 1280, 1920, 2560].map((n) => `<button type="button" class="btn" data-width="${n}">${n}</button>`).join('')}</div><p data-size></p>${submit}`;
    const input = side.querySelector('input')!;
    const show = () => { side.querySelector('[data-size]')!.textContent = `${c.width} × ${c.height} → ${input.value || '?'} × ${Math.max(1, Math.round((c.height * Number(input.value)) / c.width))}`; };
    side.oninput = show;
    side.onclick = (e) => { const b = (e.target as Element).closest<HTMLElement>('[data-width]'); if (b) { input.value = b.dataset.width!; show(); } };
    show();
    onSave(async () => {
      const out: Result[] = [], width = Number(input.value);
      for (const [from, f] of files.entries()) { const ext = sameFormat(f.name); out.push({ name: named(f, ext), blob: await encode(resized(from ? await canvasOf(f) : c, width), ext), from }); }
      return out;
    });
  } else if (item === 'trim') {
    const { isVideo, media, mediaFormat } = await import('./island-media'), ext = mediaFormat(file.name), url = URL.createObjectURL(file);
    urls.push(url);
    stage.innerHTML = `<div class="island-trim"><${isVideo(ext) ? 'video' : 'audio'} controls src="${url}"></${isVideo(ext) ? 'video' : 'audio'}>
      <div class="island-range"><input type="range" data-start min="0" step="0.05" value="0" aria-label="${L('Başlangıç', 'Start')}"><input type="range" data-end min="0" step="0.05" value="0" aria-label="${L('Bitiş', 'End')}"></div></div>`;
    side.innerHTML = `<p>${L('Kalacak bölümün başını ve sonunu seç. Oynatırken I başlangıcı, O bitişi işaretler.', 'Choose the start and end of the part to keep. While playing, I marks the start and O the end.')}</p><p data-size></p><button type="button" class="btn" data-play>${L('Seçimi oynat', 'Play selection')}</button>${submit}`;
    const player = stage.querySelector<HTMLMediaElement>('video, audio')!, from = stage.querySelector<HTMLInputElement>('[data-start]')!, to = stage.querySelector<HTMLInputElement>('[data-end]')!;
    let stop = Infinity;
    const show = () => { side.querySelector('[data-size]')!.textContent = `${clock(+from.value)} – ${clock(+to.value)} (${clock(Math.max(0, +to.value - +from.value))})`; };
    player.onloadedmetadata = () => { from.max = to.max = to.value = String(player.duration); show(); };
    player.onerror = () => say(L('Önizleme açılamadı.', 'The preview could not be opened.'));
    from.oninput = () => { if (+from.value > +to.value - 0.1) from.value = String(Math.max(0, +to.value - 0.1)); player.currentTime = +from.value; show(); };
    to.oninput = () => { if (+to.value < +from.value + 0.1) to.value = String(+from.value + 0.1); player.currentTime = +to.value; show(); };
    player.ontimeupdate = () => { if (player.currentTime >= stop) { player.pause(); stop = Infinity; } };
    side.querySelector<HTMLElement>('[data-play]')!.onclick = () => { player.currentTime = +from.value; stop = +to.value; void player.play(); };
    const mark = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === 'i' || e.key === 'ı') { from.value = String(player.currentTime); from.oninput!(e); }
      if (e.key.toLowerCase() === 'o') { to.value = String(player.currentTime); to.oninput!(e); }
    };
    root.tabIndex = -1;
    root.onkeydown = mark;
    onSave(async () => {
      if (!(+to.value > 0)) return null;
      player.pause();
      return [{ name: named(file, ext), blob: await media(file, ext, { trim: { start: +from.value, end: +to.value } }, (n) => say(Math.round(n * 100) + '%'), a.signal), from: 0 }];
    });
  } else if (item === 'organize') {
    let order: number[] = [];
    stage.innerHTML = '<div class="island-pages"></div>';
    side.innerHTML = `<p>${L('Kalacak sayfalara istediğin sırayla tıkla. Yeni belge bu sırayla oluşur.', 'Click the pages to keep, in the order you want them.')}</p>
      <div class="island-choices"><button type="button" class="btn" data-all>${L('Hepsi', 'All')}</button><button type="button" class="btn" data-none>${L('Hiçbiri', 'None')}</button><button type="button" class="btn" data-turn>${L('Ters çevir', 'Reverse')}</button></div><p data-size></p>${submit}`;
    const list = stage.firstElementChild as HTMLElement;
    const show = () => {
      list.querySelectorAll<HTMLElement>('button').forEach((b, i) => { const n = order.indexOf(i); b.classList.toggle('on', n >= 0); b.querySelector('b')!.textContent = n < 0 ? '' : String(n + 1); b.querySelector('b')!.hidden = n < 0; });
      side.querySelector('[data-size]')!.textContent = `${order.length} / ${list.childElementCount} ${L('sayfa', 'pages')}`;
    };
    list.onclick = (e) => {
      const b = (e.target as Element).closest('button');
      if (!b) return;
      const i = [...list.children].indexOf(b);
      order = order.includes(i) ? order.filter((n) => n !== i) : [...order, i];
      show();
    };
    side.onclick = (e) => {
      const b = (e.target as Element).closest<HTMLElement>('[data-all], [data-none], [data-turn]');
      if (!b) return;
      order = 'all' in b.dataset ? Array.from(list.children, (_, i) => i) : 'none' in b.dataset ? [] : order.reverse();
      show();
    };
    void drawPages(file, 220, a.signal, (c, i) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.setAttribute('aria-label', `${L('Sayfa', 'Page')} ${i + 1}`);
      b.append(c, document.createElement('b'));
      list.append(b);
      show();
    }).catch((e) => { if (!a.signal.aborted && root.isConnected) say((e as Error).message); });
    onSave(async () => {
      if (!order.length) { say(L('En az bir sayfa seç.', 'Choose at least one page.')); return null; }
      return [{ name: named(file, 'pdf'), blob: await pickPages(file, order), from: 0 }];
    });
  } else {
    stage.innerHTML = '<textarea spellcheck="false"></textarea>';
    const area = stage.querySelector('textarea')!;
    area.value = text;
    side.innerHTML = `<p>${L('Metin bu bilgisayarda okundu. Düzeltip kullanabilirsin.', 'The text was read on this computer. Correct it before using it.')}</p>
      <button type="button" class="btn" data-copy>${L('Kopyala', 'Copy')}</button><button type="button" class="btn" data-note>${L('Not yap', 'Make a note')}</button>${submit.replace(L('Kaydet', 'Save'), L('TXT olarak kaydet', 'Save as TXT'))}`;
    side.querySelector<HTMLElement>('[data-copy]')!.onclick = () => void a.copy(area.value).then(() => say(L('Kopyalandı.', 'Copied.')));
    side.querySelector<HTMLElement>('[data-note]')!.onclick = () => void a.note(area.value).then((ok) => (ok ? end(null) : say(L('Önce Reminote’ta oturum aç.', 'Sign in to Reminote first.'))));
    onSave(async () => [{ name: stem(file.name) + '.txt', blob: new Blob([area.value]), from: 0 }]);
  }
  await a.open();
  try { return await result; } finally {
    document.removeEventListener('keydown', keys);
    urls.forEach((u) => URL.revokeObjectURL(u));
  }
}
