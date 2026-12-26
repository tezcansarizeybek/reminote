// The File Island's sound and video tools. What is chosen here is carried out by FFmpeg on the files themselves.
import { areaEditor } from './island-areas';
import { extension } from './island-catalog';
import { choices, clock, L, toolWindow, type Ask } from './island-shell';
import { timeline, type Range } from './island-timeline';

export type Job = {
  op: string; to?: string; start?: number; end?: number; speed?: number; height?: number; megabytes?: number; parts?: number;
  mode?: string; areas?: { x: number; y: number; width: number; height: number; start?: number; end?: number }[]; ranges?: Range[];
};
export type MediaInfo = { duration: number; width: number; height: number; fps: number; video: string | null; audio: string | null; channels: number };
export type Look = { info(n: number): Promise<MediaInfo>; preview(n: number): Promise<ArrayBuffer>; read(n: number): Promise<ArrayBuffer> };

const types: Record<string, string> = { mp4: 'video/mp4', m4v: 'video/mp4', mov: 'video/mp4', webm: 'video/webm', mp3: 'audio/mpeg', m4a: 'audio/mp4', aac: 'audio/aac', wav: 'audio/wav', flac: 'audio/flac', ogg: 'audio/ogg', opus: 'audio/ogg' };
/** Files that size are read into the page; larger ones get a small copy to edit with. */
const DIRECT = 150_000_000;

function load(blob: Blob, film: boolean) {
  const player = document.createElement(film ? 'video' : 'audio');
  player.src = URL.createObjectURL(blob);
  player.preload = 'auto';
  player.controls = !film;
  if (film) (player as HTMLVideoElement).playsInline = true;
  return new Promise<HTMLMediaElement>((resolve, reject) => {
    const bad = () => { URL.revokeObjectURL(player.src); reject(Error('play')); };
    player.onerror = bad;
    // A codec the web view does not know leaves a picture without a size.
    player.onloadeddata = () => (film && !(player as HTMLVideoElement).videoWidth ? bad() : resolve(player));
    setTimeout(bad, 15_000);
  });
}
async function open(look: Look, name: string, size: number, info: MediaInfo, a: Ask) {
  const film = !!info.video, type = types[extension(name)];
  if (type && size < DIRECT) {
    const blob = new Blob([await look.read(0)], { type });
    try { return { player: await load(blob, film), blob }; } catch { /* The copy below plays everywhere. */ }
  }
  a.progress(L('Önizleme hazırlanıyor…', 'Preparing a preview…'));
  const blob = new Blob([await look.preview(0)], { type: film ? 'video/mp4' : 'audio/mp4' });
  return { player: await load(blob, film), blob };
}

/** Shows the tool and waits for what to do; null when it was closed. */
export async function askMedia(item: string, files: { name: string; size: number }[], look: Look, a: Ask): Promise<Job | null> {
  const info = await look.info(0), film = !!info.video, seconds = info.duration;
  const about = files.length > 1 ? `${files.length} ${L('dosya', 'files')}` : `${files[0].name} · ${clock(seconds)}${film ? ` · ${info.width} × ${info.height}` : ''}`;

  // Tools that only need a choice.
  if (['compress', 'resize', 'speed', 'split'].includes(item)) {
    const w = toolWindow<Job>(a, about, L('Başla', 'Start'));
    w.root.classList.add('simple');
    const own = files.length > 1 ? Infinity : files[0].size / 1e6;
    if (item === 'compress') {
      const sizes = [8, 16, 25, 50, 100].filter((m) => m < own * 0.95);
      w.settings.innerHTML = `<p>${L('Kendiliğinden, kaliteyi koruyarak küçültür. Bir boyut seçersen dosya onu geçmez.', 'Automatic makes it smaller and keeps the quality. With a size, the file stays under it.')}</p>
        ${choices('size', [['0', L('Kendiliğinden', 'Automatic')], ...sizes.map((m): [string, string] => [String(m), `${m} MB`])], '0')}
        <label>${L('Başka bir boyut (MB)', 'Another size (MB)')}<input name="size" type="number" min="0.1" step="0.1" placeholder="${Number.isFinite(own) ? (own / 2).toFixed(1) : '10'}"></label>`;
      const input = w.settings.querySelector('input')!;
      w.onChoice(() => { input.value = ''; });
      w.onSave(() => {
        const wanted = Number(input.value || w.value('size'));
        if (wanted >= own) { w.say(L('Dosya zaten bu boyuttan küçük.', 'The file is already smaller than that.')); return null; }
        return wanted ? { op: 'fit', megabytes: wanted } : { op: 'compress' };
      });
    } else if (item === 'resize') {
      const list = [2160, 1440, 1080, 720, 480, 360].filter((h) => h < info.height);
      if (!list.length) list.push(Math.max(120, Math.round(info.height / 2)));
      w.settings.innerHTML = `<p>${L('Yükseklik. Genişlik kendiliğinden uyar.', 'The height; the width follows.')}</p>${choices('height', list.map((h) => [String(h), `${h}p`]), String(list[0]))}`;
      w.onChoice(() => {});
      w.onSave(() => ({ op: 'resize', height: Number(w.value('height')) }));
    } else if (item === 'speed') {
      w.settings.innerHTML = `<p>${L('Sesin tonu değişmez.', 'The pitch stays the same.')}</p>${choices('speed', ['0.25', '0.5', '0.75', '1.25', '1.5', '2', '4', '8'].map((s) => [s, `${s}×`]), '1.5')}<p data-size></p>`;
      const show = () => { w.settings.querySelector('[data-size]')!.textContent = `${clock(seconds)} → ${clock(seconds / Number(w.value('speed')))}`; };
      w.onChoice(show);
      show();
      w.onSave(() => ({ op: 'speed', speed: Number(w.value('speed')) }));
    } else {
      w.settings.innerHTML = `<p>${L('Eşit parçalara böler.', 'Cuts into equal parts.')}</p>${choices('parts', ['2', '3', '4', '5', '10'].map((n) => [n, n]), '2')}
        <label>${L('Başka bir sayı', 'Another number')}<input name="parts" type="number" min="2" max="100"></label><p data-size></p>`;
      const input = w.settings.querySelector('input')!, count = () => Number(input.value || w.value('parts'));
      const show = () => { w.settings.querySelector('[data-size]')!.textContent = `${count()} × ${clock(seconds / count())}`; };
      w.onChoice(() => { input.value = ''; show(); });
      input.oninput = show;
      show();
      w.onSave(() => (count() >= 2 && count() <= 100 && seconds / count() >= 0.1 ? { op: 'split', parts: Math.round(count()) } : (w.say(L('2 ile 100 arasında bir sayı yaz.', 'Enter a number from 2 to 100.')), null)));
    }
    return w.wait();
  }

  const { player, blob } = await open(look, files[0].name, files[0].size, info, a);
  if (a.signal.aborted) return null;
  const clean = () => { player.pause(); URL.revokeObjectURL(player.src); };
  const toggle = () => { if (player.paused) void player.play(); else player.pause(); };
  const w = toolWindow<Job>(a, about);
  w.stage.innerHTML = '<div class="island-watch"></div><div data-line></div>';
  const watch = w.stage.firstElementChild as HTMLElement, below = w.stage.querySelector<HTMLElement>('[data-line]')!;
  watch.append(player);
  watch.classList.toggle('sound', !film);

  if (item === 'trim' || item === 'bleep') {
    const many = item === 'bleep';
    if (film) player.onclick = toggle;
    const show = () => {
      const size = w.settings.querySelector<HTMLElement>('[data-size]')!;
      size.innerHTML = many
        ? (line.ranges.length ? line.ranges.map(([x, y]) => `<span>${clock(x)} – ${clock(y)}</span>`).join('') : `<span>${L('Henüz yer seçilmedi', 'Nothing chosen yet')}</span>`)
        : `<span>${clock(line.ranges[0][0])} – ${clock(line.ranges[0][1])} (${clock(line.ranges[0][1] - line.ranges[0][0])})</span>`;
    };
    const line = timeline(below, player, blob, seconds, { many, change: () => show() });
    w.settings.innerHTML = `<p>${many ? L('Gizlenecek yerleri dalganın üstünde sürükleyerek seç.', 'Drag over the wave to choose what to hide.') : L('Uçları sürükleyerek kalacak bölümü seç.', 'Drag the ends to choose what to keep.')}</p><p class="hint">${line.hint}</p>
      <div class="island-choices"><button type="button" class="btn" data-play>${L('Seçimi oynat', 'Play selection')}</button>${many ? `<button type="button" class="btn" data-remove>${L('Seçileni kaldır', 'Remove selected')}</button>` : ''}</div>
      ${many ? choices('mode', [['beep', L('Bip sesi', 'Beep')], ['mute', L('Sessiz', 'Silence')]], 'beep') : ''}<div data-size class="island-list"></div>`;
    w.onChoice(() => {});
    w.settings.querySelector<HTMLElement>('[data-play]')!.onclick = () => line.play();
    w.settings.querySelector<HTMLElement>('[data-remove]')?.addEventListener('click', () => line.remove());
    show();
    w.onSave(() => {
      if (!many) return { op: 'trim', start: line.ranges[0][0], end: Math.min(line.ranges[0][1], seconds) };
      if (!line.ranges.length) { w.say(L('Önce gizlenecek bir yer seç.', 'Choose something to hide first.')); return null; }
      return { op: 'bleep', mode: w.value('mode'), ranges: line.ranges };
    });
    return w.wait(() => { line.stop(); clean(); });
  }

  // Crop and redact: areas over the picture.
  const crop = item === 'crop';
  const seek = document.createElement('input');
  Object.assign(seek, { type: 'range', min: '0', max: String(seconds), step: '0.01', value: '0' });
  seek.setAttribute('aria-label', L('Zaman', 'Time'));
  below.className = 'island-seek';
  below.innerHTML = `<button type="button" class="icon-btn" data-toggle aria-label="${L('Oynat', 'Play')}">▶</button>`;
  below.append(seek, Object.assign(document.createElement('span'), { textContent: clock(0) }));
  let mode = 'solid', ratio = 0;
  const shows = (x: { start?: number; end?: number }) => player.currentTime >= (x.start ?? 0) - 0.01 && player.currentTime <= (x.end ?? seconds) + 0.01;
  const editor = areaEditor(watch, {
    one: crop, shape: () => info.width / info.height, ratio: () => ratio, faint: (x) => !shows(x), change: () => show(),
  });
  const show = () => {
    watch.dataset.mode = mode;
    const x = crop ? editor.areas[0] : editor.selected, size = w.settings.querySelector<HTMLElement>('[data-size]')!;
    if (crop) size.textContent = x ? `${Math.round(x.width * info.width)} × ${Math.round(x.height * info.height)}` : `${info.width} × ${info.height}`;
    else {
      size.textContent = editor.areas.length ? `${editor.areas.length} ${L('alan', 'areas')}` : L('Henüz alan yok', 'No areas yet');
      const times = w.settings.querySelector<HTMLElement>('[data-times]')!;
      times.hidden = !x;
      if (x) times.querySelector('span')!.textContent = `${clock(x.start ?? 0)} – ${clock(x.end ?? seconds)}`;
    }
  };
  w.settings.innerHTML = crop
    ? `<p>${L('Kalacak alanı çiz; sonra taşıyabilir, kenarlarından büyütebilirsin.', 'Draw the part to keep; then move it or pull its edges.')}</p>${choices('ratio', RATIOS(), '0')}<p data-size></p>`
    : `<p>${L('Gizlenecek yerlerin üstünü çiz. Alanı seçince ne zaman görüneceğini de ayarlayabilirsin.', 'Draw over what to hide. Select an area to set when it applies.')}</p>
      ${choices('mode', MODES(), 'solid')}<p data-size></p>
      <div data-times class="island-times" hidden><strong>${L('Bu alan', 'This area')}: <span></span></strong><div class="island-choices">
        <button type="button" class="btn" data-from>${L('Buradan başlasın', 'Starts here')}</button><button type="button" class="btn" data-to>${L('Burada bitsin', 'Ends here')}</button>
        <button type="button" class="btn" data-whole>${L('Hep', 'Always')}</button><button type="button" class="btn danger" data-remove>${L('Kaldır', 'Remove')}</button></div></div>
      <button type="button" class="btn" data-undo>${L('Geri al', 'Undo')}</button>`;
  w.onChoice((name, value) => {
    if (name === 'mode') mode = value;
    else { ratio = Number(value); editor.set(ratio ? [centred(ratio, info.width / info.height)] : [], ratio ? 0 : -1); }
    show();
  });
  w.root.addEventListener('click', (e) => {
    const b = (e.target as Element).closest<HTMLElement>('[data-toggle], [data-from], [data-to], [data-whole], [data-remove], [data-undo]'), x = editor.selected;
    if (!b) return;
    if ('toggle' in b.dataset) return toggle();
    if ('undo' in b.dataset) return editor.undo();
    if (!x) return;
    if ('remove' in b.dataset) return editor.remove();
    const t = player.currentTime;
    if ('from' in b.dataset) { x.start = t; if ((x.end ?? seconds) - t < 0.05) delete x.end; }
    if ('to' in b.dataset) { x.end = t; if (t - (x.start ?? 0) < 0.05) delete x.start; }
    if ('whole' in b.dataset) { delete x.start; delete x.end; }
    editor.draw();
    show();
  });
  seek.oninput = () => { player.pause(); player.currentTime = Number(seek.value); };
  const frame = () => {
    if (!seek.isConnected) return;
    if (!player.paused || document.activeElement !== seek) seek.value = String(player.currentTime);
    below.querySelector('span')!.textContent = clock(player.currentTime);
    below.querySelector('button')!.textContent = player.paused ? '▶' : '❚❚';
    if (!crop) watch.querySelectorAll<HTMLElement>('.area').forEach((el) => el.classList.toggle('faint', !shows(editor.areas[Number(el.dataset.i)] ?? {})));
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
  show();
  w.onSave(() => {
    if (!editor.areas.length) { w.say(L('Önce bir alan çiz.', 'Draw an area first.')); return null; }
    return crop ? { op: 'crop', areas: [editor.areas[0]] } : { op: 'redact', mode, areas: editor.areas };
  });
  return w.wait(clean);
}
export const RATIOS = (): [string, string][] => [['0', L('Serbest', 'Free')], ['1', '1:1'], [String(4 / 3), '4:3'], [String(3 / 4), '3:4'], [String(16 / 9), '16:9'], [String(9 / 16), '9:16']];
export const MODES = (): [string, string][] => [['solid', L('Siyah', 'Black')], ['blur', L('Bulanık', 'Blur')], ['pixels', L('Piksel', 'Pixels')]];
/** The largest area of a shape, in the middle. Both are width over height. */
export function centred(ratio: number, shape: number) {
  const width = Math.min(1, ratio / shape), height = (width * shape) / ratio;
  return { x: (1 - width) / 2, y: (1 - height) / 2, width, height };
}
