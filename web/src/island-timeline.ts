// A sound's shape over time, with the parts that are kept or hidden marked on it.
import { L, clock } from './island-shell';

export type Range = [number, number];
const LEAST = 0.05;

export function timeline(host: HTMLElement, player: HTMLMediaElement, sound: Blob, seconds: number, o: { many: boolean; change(): void }) {
  host.innerHTML = `<div class="island-timeline ${o.many ? 'many' : ''}"><canvas width="1200" height="96"></canvas><div class="parts"></div><i class="head"></i></div><div class="island-clock"><span></span><span>${clock(seconds)}</span></div>`;
  const line = host.firstElementChild as HTMLElement, canvas = host.querySelector('canvas')!, layer = host.querySelector<HTMLElement>('.parts')!, head = host.querySelector<HTMLElement>('.head')!, now = host.querySelector('.island-clock span')!;
  let ranges: Range[] = o.many ? [] : [[0, seconds]], chosen = o.many ? -1 : 0, stop = Infinity;
  const share = (t: number) => `${(t / seconds) * 100}%`;
  const time = (e: PointerEvent) => { const b = line.getBoundingClientRect(); return Math.min(Math.max((e.clientX - b.left) / b.width, 0), 1) * seconds; };

  function draw() {
    layer.innerHTML = ranges.map(([a, b], i) => `<div class="part ${i === chosen ? 'on' : ''}" data-i="${i}" style="left:${share(a)};width:${share(b - a)}"><b data-side="0"></b><b data-side="1"></b></div>`).join('');
  }
  const update = () => { draw(); o.change(); };
  line.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    e.preventDefault();
    const from = time(e), target = e.target as Element, side = target.closest<HTMLElement>('[data-side]')?.dataset.side, part = target.closest<HTMLElement>('.part');
    const at = part ? Number(part.dataset.i) : -1, old = at >= 0 ? [...ranges[at]] as Range : null, before = [...ranges];
    let moved = false;
    if (at >= 0) { chosen = at; draw(); }
    line.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => {
      const to = time(m);
      if (Math.abs(to - from) < seconds / 400 && !moved) return;
      moved = true;
      if (old && side) {
        const other = old[side === '0' ? 1 : 0], next = side === '0' ? Math.min(to, other - LEAST) : Math.max(to, other + LEAST);
        ranges[at] = side === '0' ? [Math.max(0, next), other] : [other, Math.min(seconds, next)];
        player.currentTime = ranges[at][Number(side)];
      } else if (old && o.many) {
        const by = Math.min(Math.max(to - from, -old[0]), seconds - old[1]);
        ranges[at] = [old[0] + by, old[1] + by];
      } else if (o.many) {
        ranges = [...before, [Math.min(from, to), Math.max(from, to, Math.min(from, to) + LEAST)]];
        chosen = ranges.length - 1;
      } else player.currentTime = to;
      update();
    };
    const up = () => {
      line.removeEventListener('pointermove', move);
      line.removeEventListener('pointerup', up);
      line.removeEventListener('pointercancel', up);
      if (!moved) { player.currentTime = from; if (at < 0 && o.many) chosen = -1; }
      update();
    };
    line.addEventListener('pointermove', move);
    line.addEventListener('pointerup', up);
    line.addEventListener('pointercancel', up);
  });
  const frame = () => {
    if (!line.isConnected) return;
    head.style.left = share(Math.min(player.currentTime, seconds));
    now.textContent = clock(player.currentTime);
    if (player.currentTime >= stop) { player.pause(); stop = Infinity; }
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
  void shape(sound).then((peaks) => {
    const x = canvas.getContext('2d')!, w = canvas.width / peaks.length;
    x.fillStyle = getComputedStyle(line).color;
    peaks.forEach((p, i) => { const h = Math.max(2, p * 88); x.fillRect(i * w, 48 - h / 2, Math.max(1, w - 1.5), h); });
  }).catch(() => line.classList.add('quiet'));
  draw();

  const keys = (e: KeyboardEvent) => {
    if ((e.target as Element).matches('input, textarea, select, video, audio')) return;
    const k = e.key.toLowerCase();
    if (k === ' ') { if ((e.target as Element).closest('button')) return; if (player.paused) void player.play(); else player.pause(); }
    else if (k === 'i' || k === 'ı') mark(0);
    else if (k === 'o') mark(1);
    else if (k === 'arrowleft' || k === 'arrowright') player.currentTime += (k === 'arrowleft' ? -1 : 1) * (e.shiftKey ? 0.05 : 1);
    else if ((k === 'delete' || k === 'backspace') && o.many) remove();
    else return;
    e.preventDefault();
  };
  document.addEventListener('keydown', keys);
  let opened: number | null = null;
  /** I and O: the start and end of the part, at the point being played. */
  function mark(side: 0 | 1) {
    const t = player.currentTime;
    if (o.many) {
      if (side === 0) opened = t;
      else if (opened !== null && t - opened > LEAST) { ranges.push([opened, t]); chosen = ranges.length - 1; opened = null; }
    } else ranges[0] = side === 0 ? [Math.min(t, ranges[0][1] - LEAST), ranges[0][1]] : [ranges[0][0], Math.max(t, ranges[0][0] + LEAST)];
    update();
  }
  function remove() {
    if (chosen < 0) return;
    ranges.splice(chosen, 1);
    chosen = -1;
    update();
  }
  return {
    get ranges() { return ranges; },
    get selected(): Range | undefined { return ranges[chosen]; },
    mark, remove,
    play() { const r = ranges[Math.max(0, chosen)]; if (!r) return; player.currentTime = r[0]; stop = r[1]; void player.play(); },
    stop() { document.removeEventListener('keydown', keys); player.pause(); },
    hint: L('Boşluk oynatır, oklar ilerletir; I başlangıcı, O bitişi işaretler.', 'Space plays, arrows move; I marks the start, O the end.'),
  };
}
/** The loudest moment of each of 300 slices. */
async function shape(sound: Blob) {
  if (sound.size > 80_000_000) throw Error('long');
  const heard = await new OfflineAudioContext(1, 1, 8000).decodeAudioData(await sound.arrayBuffer()), data = heard.getChannelData(0);
  const step = data.length / 300, peaks: number[] = [];
  for (let i = 0; i < 300; i++) {
    let most = 0;
    for (let k = Math.floor(i * step); k < (i + 1) * step && k < data.length; k++) most = Math.max(most, Math.abs(data[k]));
    peaks.push(most);
  }
  const top = Math.max(...peaks, 0.01);
  return peaks.map((p) => p / top);
}
