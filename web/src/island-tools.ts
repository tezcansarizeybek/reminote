// The File Island's tools for pictures and PDFs that need a look first: crop, redact, resize, pages, text.
import { areaEditor, type Area } from './island-areas';
import { extension } from './island-catalog';
import { canvasOf, cropped, drawPages, encode, fitted, hidden, pickPages, redactPdf, resized, sameFormat } from './island-image';
import { centred, MODES, RATIOS } from './island-media-tools';
import { privateAreas, type Word } from './island-private';
import { choices, esc, L, stem, toolWindow, type Ask, type Result } from './island-shell';
import { locale } from './i18n';

/** Shows the tool and waits for its results; null when it was closed. */
export async function ask(item: string, files: File[], a: Ask): Promise<Result[] | null> {
  const file = files[0], suffix = a.title.toLocaleLowerCase(locale()).replace(/\s+/g, '-');
  const named = (f: File, ext: string) => `${stem(f.name)}-${suffix}.${ext}`;
  const about = files.length > 1 ? `${files.length} ${L('dosya', 'files')}` : file.name;
  if (item === 'ocr') return readText(files, about, a);
  if (item === 'organize') return organize(file, about, named(file, 'pdf'), a);
  if (item === 'redact' && extension(file.name) === 'pdf') return redactPages(file, about, named(file, 'pdf'), a);

  // What takes time comes before the window opens.
  const c = await canvasOf(file);
  if (a.signal.aborted) return null;
  if (item === 'resize' || item === 'fit') {
    const w = toolWindow<Result[]>(a, `${about} · ${c.width} × ${c.height}`);
    w.stage.innerHTML = '<div class="island-picture"></div>';
    w.stage.firstElementChild!.append(c);
    w.settings.innerHTML = `<label>${L('Genişlik (piksel)', 'Width (pixels)')}<input name="width" type="number" min="1" max="12000" value="${Math.min(1280, c.width)}"></label>
      <div class="island-choices">${[640, 1080, 1280, 1920, 2560].map((n) => `<button type="button" class="btn" data-width="${n}">${n}</button>`).join('')}${[25, 50, 75].map((n) => `<button type="button" class="btn" data-width="${Math.round((c.width * n) / 100)}">%${n}</button>`).join('')}</div>
      <p data-size></p><label>${L('En fazla boyut (KB, isteğe bağlı)', 'Largest size (KB, optional)')}<input name="size" type="number" min="5" placeholder="—"></label>`;
    const [input, most] = w.settings.querySelectorAll('input');
    const show = () => { w.settings.querySelector('[data-size]')!.textContent = `${c.width} × ${c.height} → ${input.value || '?'} × ${Math.max(1, Math.round((c.height * Number(input.value)) / c.width))}`; };
    w.settings.oninput = show;
    w.settings.addEventListener('click', (e) => { const b = (e.target as Element).closest<HTMLElement>('[data-width]'); if (b) { input.value = b.dataset.width!; show(); } });
    show();
    w.onSave(async () => {
      const out: Result[] = [], width = Number(input.value);
      if (!(width >= 1 && width <= 12000)) { w.say(L('1 ile 12000 arasında bir genişlik yaz.', 'Enter a width from 1 to 12000.')); return null; }
      for (const [from, f] of files.entries()) {
        const small = resized(from ? await canvasOf(f) : c, width), own = sameFormat(f.name);
        // Only these two can trade quality for size.
        const ext = most.value && own !== 'webp' ? 'jpg' : own;
        out.push({ name: named(f, ext), blob: most.value ? await fitted(small, ext, Number(most.value) * 1000) : await encode(small, ext), from });
      }
      return out;
    });
    return w.wait();
  }

  const crop = item === 'crop', w = toolWindow<Result[]>(a, `${about} · ${c.width} × ${c.height}`);
  w.stage.innerHTML = '<div class="island-picture"></div>';
  const box = w.stage.firstElementChild as HTMLElement;
  box.append(c);
  zoomable(w.stage, box);
  let ratio = 0, mode = 'solid';
  const editor = areaEditor(box, { one: crop, shape: () => c.width / c.height, ratio: () => ratio, change: () => show() });
  const show = () => {
    box.dataset.mode = mode;
    const r = editor.areas[0], size = w.settings.querySelector('[data-size]')!;
    size.textContent = crop ? (r ? `${Math.round(r.width * c.width)} × ${Math.round(r.height * c.height)}` : `${c.width} × ${c.height}`) : `${editor.areas.length} ${L('alan', 'areas')}`;
  };
  w.settings.innerHTML = crop
    ? `<p>${L('Kalacak alanı çiz; sonra taşıyabilir, kenarlarından büyütebilirsin.', 'Draw the part to keep; then move it or pull its edges.')}</p>${choices('ratio', RATIOS(), '0')}<p data-size></p>`
    : `${redactSettings()}<p data-size></p>`;
  w.onChoice((name, value) => {
    if (name === 'mode') mode = value;
    else { ratio = Number(value); editor.set(ratio ? [centred(ratio, c.width / c.height)] : [], ratio ? 0 : -1); }
    show();
  });
  w.settings.addEventListener('click', (e) => {
    const b = (e.target as Element).closest<HTMLElement>('[data-undo], [data-remove], [data-find]');
    if (!b) return;
    if ('undo' in b.dataset) return editor.undo();
    if ('remove' in b.dataset) return editor.remove();
    void find(b as HTMLButtonElement, w.say, a.signal, async (say) => {
      const { wordsIn } = await import('./document-text');
      return privateAreas(await wordsIn(c, say, a.signal));
    }, (list) => editor.set([...editor.areas, ...list]));
  });
  show();
  w.onSave(async () => {
    if (!editor.areas.length) { w.say(L('Önce bir alan çiz.', 'Draw an area first.')); return null; }
    const ext = sameFormat(file.name);
    return [{ name: named(file, ext), blob: await encode(crop ? cropped(c, editor.areas[0]) : hidden(c, editor.areas, mode), ext), from: 0 }];
  });
  return w.wait();
}

const redactSettings = () => `<p>${L('Gizlenecek yerlerin üstünü çiz. Altındaki bilgi silinir, geri açılamaz.', 'Draw over what to hide. What is underneath is removed for good.')}</p>
  ${choices('mode', MODES(), 'solid')}<p class="hint">${L('Yazılar için en güvenlisi siyahtır.', 'Black is the safest for text.')}</p>
  <button type="button" class="btn" data-find title="${L('E-posta, telefon, kart, IBAN ve T.C. kimlik numarası arar.', 'Looks for mail addresses, phone, card, IBAN and Turkish identity numbers.')}">${L('Kişisel bilgileri bul', 'Find private details')}</button>
  <div class="island-choices"><button type="button" class="btn" data-remove>${L('Seçileni sil', 'Delete selected')}</button><button type="button" class="btn" data-undo>${L('Geri al', 'Undo')}</button></div>`;

/** Looks for private details once at a time and says how it went. */
async function find(b: HTMLButtonElement, say: (s: string) => void, signal: AbortSignal, look: (say: (s: string) => void) => Promise<Area[]>, found: (list: Area[]) => void) {
  b.disabled = true;
  try {
    const list = await look(say);
    if (signal.aborted) return;
    if (list.length) found(list);
    say(list.length ? L(`${list.length} yer bulundu. Kaydetmeden önce kontrol et.`, `${list.length} found. Check them before saving.`) : L('Kişisel bilgi bulunamadı. Yine de gözden geçir.', 'Nothing was found. Look it over all the same.'));
  } catch (e) {
    if (!signal.aborted) say((e as Error).message);
  }
  b.disabled = false;
}

/** Ctrl and the wheel come closer; long screenshots start at a readable width. */
function zoomable(stage: HTMLElement, box: HTMLElement) {
  let zoom = 1;
  stage.addEventListener('wheel', (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    const b = box.getBoundingClientRect(), x = (e.clientX - b.left) / b.width, y = (e.clientY - b.top) / b.height;
    zoom = Math.min(8, Math.max(1, zoom * (e.deltaY < 0 ? 1.2 : 1 / 1.2)));
    box.style.setProperty('--zoom', String(zoom));
    const after = box.getBoundingClientRect();
    stage.scrollBy((x * after.width + after.left) - e.clientX, (y * after.height + after.top) - e.clientY);
  }, { passive: false });
}

async function redactPages(file: File, about: string, name: string, a: Ask): Promise<Result[] | null> {
  const w = toolWindow<Result[]>(a, about), pages: { editor: ReturnType<typeof areaEditor>; words(): Promise<Word[][]> }[] = [];
  w.stage.innerHTML = '<div class="island-sheets"></div>';
  const list = w.stage.firstElementChild as HTMLElement;
  let mode = 'solid', active = 0, ready = false;
  const show = () => {
    list.dataset.mode = mode;
    const areas = pages.reduce((n, p) => n + p.editor.areas.length, 0), sheets = pages.filter((p) => p.editor.areas.length).length;
    w.settings.querySelector('[data-size]')!.textContent = areas ? `${areas} ${L('alan', 'areas')} · ${sheets} ${L('sayfa', 'pages')}` : L('Henüz alan yok', 'No areas yet');
  };
  w.settings.innerHTML = `${redactSettings()}<p data-size></p><p class="hint">${L('Alan çizilen sayfalar resme dönüşür; böylece alttaki yazı kopyalanamaz.', 'Pages with areas become pictures, so that the text underneath cannot be copied.')}</p>`;
  w.onChoice((_, value) => { mode = value; show(); });
  w.settings.addEventListener('click', (e) => {
    const b = (e.target as Element).closest<HTMLElement>('[data-undo], [data-remove], [data-find]');
    if (!b) return;
    if ('undo' in b.dataset) return pages[active]?.editor.undo();
    if ('remove' in b.dataset) return pages[active]?.editor.remove();
    void find(b as HTMLButtonElement, w.say, a.signal, async (say) => {
      const all: Area[] = [];
      for (const [i, p] of pages.entries()) {
        let lines = await p.words();
        if (!lines.length) {
          // A scan has no text of its own.
          const { wordsIn } = await import('./document-text');
          lines = await wordsIn(list.children[i].querySelector('canvas')!, (s) => say(`${i + 1}/${pages.length} · ${s}`), a.signal);
        }
        const found = privateAreas(lines);
        if (found.length) p.editor.set([...p.editor.areas, ...found]);
        all.push(...found);
      }
      return all;
    }, () => show());
  });
  show();
  void drawPages(file, 1500, a.signal, async (c, i, count, words) => {
    const box = document.createElement('div');
    box.className = 'island-picture sheet';
    box.append(c);
    list.append(box);
    // Read now: the page is closed after this.
    const text = await words().catch(() => []);
    pages.push({ words: async () => text, editor: areaEditor(box, { shape: () => c.width / c.height, change: () => show() }) });
    box.addEventListener('pointerdown', () => { active = i; }, true);
    w.say(i + 1 < count ? `${i + 1} / ${count}` : '');
    if (i + 1 === count) ready = true;
  }).catch((e) => { if (!a.signal.aborted && w.root.isConnected) w.say((e as Error).message); });
  w.onSave(async () => {
    if (!ready) { w.say(L('Sayfalar daha açılıyor.', 'The pages are still opening.')); return null; }
    const areas = new Map(pages.map((p, i) => [i, p.editor.areas]));
    if (![...areas.values()].some((l) => l.length)) { w.say(L('Önce bir alan çiz.', 'Draw an area first.')); return null; }
    return [{ name, blob: await redactPdf(file, areas, mode, (n) => w.say(`%${Math.round(n * 100)}`), a.signal), from: 0 }];
  });
  return w.wait();
}

async function organize(file: File, about: string, name: string, a: Ask): Promise<Result[] | null> {
  const w = toolWindow<Result[]>(a, about);
  let order: number[] = [];
  w.stage.innerHTML = '<div class="island-pages"></div>';
  w.settings.innerHTML = `<p>${L('Kalacak sayfalara istediğin sırayla tıkla. Yeni belge bu sırayla oluşur.', 'Click the pages to keep, in the order you want them.')}</p>
    <div class="island-choices"><button type="button" class="btn" data-all>${L('Hepsi', 'All')}</button><button type="button" class="btn" data-none>${L('Hiçbiri', 'None')}</button><button type="button" class="btn" data-turn>${L('Ters çevir', 'Reverse')}</button></div><p data-size></p>`;
  const list = w.stage.firstElementChild as HTMLElement;
  const show = () => {
    list.querySelectorAll<HTMLElement>('button').forEach((b, i) => { const n = order.indexOf(i); b.classList.toggle('on', n >= 0); b.querySelector('b')!.textContent = n < 0 ? '' : String(n + 1); b.querySelector('b')!.hidden = n < 0; });
    w.settings.querySelector('[data-size]')!.textContent = `${order.length} / ${list.childElementCount} ${L('sayfa', 'pages')}`;
  };
  list.onclick = (e) => {
    const b = (e.target as Element).closest('button');
    if (!b) return;
    const i = [...list.children].indexOf(b);
    order = order.includes(i) ? order.filter((n) => n !== i) : [...order, i];
    show();
  };
  w.settings.onclick = (e) => {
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
  }).catch((e) => { if (!a.signal.aborted && w.root.isConnected) w.say((e as Error).message); });
  w.onSave(async () => {
    if (!order.length) { w.say(L('En az bir sayfa seç.', 'Choose at least one page.')); return null; }
    return [{ name, blob: await pickPages(file, order), from: 0 }];
  });
  return w.wait();
}

async function readText(files: File[], about: string, a: Ask): Promise<Result[] | null> {
  const { documentText } = await import('./document-text'), parts: string[] = [];
  for (const f of files) {
    const picture = extension(f.name) === 'pdf' ? f : new File([await encode(await canvasOf(f), 'png')], stem(f.name) + '.png', { type: 'image/png' });
    parts.push((files.length > 1 ? f.name + '\n' : '') + (await documentText(picture, a.progress, a.signal)).trim());
  }
  const text = parts.join('\n\n').trim();
  if (!text) throw Error(L('Metin bulunamadı.', 'No text found.'));
  if (a.signal.aborted) return null;
  const w = toolWindow<Result[]>(a, about, L('TXT olarak kaydet', 'Save as TXT'));
  w.stage.innerHTML = `<textarea spellcheck="false">${esc(text)}</textarea>`;
  const area = w.stage.querySelector('textarea')!;
  w.settings.innerHTML = `<p>${L('Metin bu bilgisayarda okundu. Düzeltip kullanabilirsin.', 'The text was read on this computer. Correct it before using it.')}</p>
    <button type="button" class="btn" data-copy>${L('Kopyala', 'Copy')}</button><button type="button" class="btn" data-note>${L('Not yap', 'Make a note')}</button>`;
  w.settings.querySelector<HTMLElement>('[data-copy]')!.onclick = () => void a.copy(area.value).then(() => w.say(L('Kopyalandı.', 'Copied.')));
  w.settings.querySelector<HTMLElement>('[data-note]')!.onclick = () => void a.note(area.value).then((ok) => (ok ? w.end(null) : w.say(L('Önce Reminote’ta oturum aç.', 'Sign in to Reminote first.'))));
  w.onSave(async () => [{ name: stem(files[0].name) + '.txt', blob: new Blob([area.value]), from: 0 }]);
  return w.wait();
}
