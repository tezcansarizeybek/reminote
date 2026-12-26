// Areas drawn over a picture, a page or a video: made by dragging, then moved, resized and removed.
// They are parts of the picture (0 to 1), so that they fit it at every size.

export type Area = { x: number; y: number; width: number; height: number; start?: number; end?: number };
type Options = {
  /** One area only, shown as what is kept (crop). */
  one?: boolean;
  /** Width over height of the picture's pixels. */
  shape(): number;
  /** Width over height an area must keep, in pixels; 0: free. */
  ratio?(): number;
  /** Areas that do not count right now are shown faintly. */
  faint?(a: Area): boolean;
  change(): void;
};
const HANDLES = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];
const LEAST = 0.006;
const between = (v: number, low: number, high: number) => Math.min(Math.max(v, low), high);

/** The rectangle between two corners, inside the picture and in the wanted shape. `ratio` is in parts of it. */
export function rectangle(from: { x: number; y: number }, to: { x: number; y: number }, ratio = 0): Area {
  const left = to.x < from.x, up = to.y < from.y, roomX = left ? from.x : 1 - from.x, roomY = up ? from.y : 1 - from.y;
  let width = Math.min(Math.abs(to.x - from.x), roomX), height = Math.min(Math.abs(to.y - from.y), roomY);
  if (ratio) {
    width = Math.min(Math.max(width, height * ratio), roomX, roomY * ratio);
    height = width / ratio;
  }
  return { x: left ? from.x - width : from.x, y: up ? from.y - height : from.y, width, height };
}
/** An area after pulling one of its handles. */
export function pulled(a: Area, handle: string, to: { x: number; y: number }, ratio = 0): Area {
  const x = handle.includes('w') ? a.x + a.width : a.x, y = handle.includes('n') ? a.y + a.height : a.y;
  const point = { x: between(to.x, 0, 1), y: between(to.y, 0, 1) };
  if (handle === 'n' || handle === 's') {
    if (ratio) point.x = x + Math.abs(point.y - y) * ratio;
    else point.x = a.x + a.width;
  }
  if (handle === 'e' || handle === 'w') {
    if (ratio) point.y = y + Math.abs(point.x - x) / ratio;
    else point.y = a.y + a.height;
  }
  const r = rectangle({ x, y }, point, ratio);
  return { ...a, ...r, width: Math.max(r.width, LEAST), height: Math.max(r.height, LEAST) };
}

export function areaEditor(box: HTMLElement, o: Options) {
  let areas: Area[] = [], chosen = -1;
  const past: string[] = [];
  box.classList.add('areas');
  box.tabIndex = 0;
  const remember = () => { past.push(JSON.stringify(areas)); if (past.length > 100) past.shift(); };
  const ratio = () => (o.ratio?.() ?? 0) / o.shape();
  const place = (e: PointerEvent) => {
    const b = box.getBoundingClientRect();
    return { x: between((e.clientX - b.left) / b.width, 0, 1), y: between((e.clientY - b.top) / b.height, 0, 1) };
  };
  function draw() {
    box.querySelectorAll(':scope > .area').forEach((el) => el.remove());
    areas.forEach((a, i) => {
      const el = document.createElement('div');
      el.className = `area ${o.one ? 'keep' : ''} ${i === chosen ? 'on' : ''} ${o.faint?.(a) ? 'faint' : ''}`;
      el.dataset.i = String(i);
      el.style.cssText = `left:${a.x * 100}%;top:${a.y * 100}%;width:${a.width * 100}%;height:${a.height * 100}%`;
      if (i === chosen) el.innerHTML = HANDLES.map((h) => `<b data-h="${h}"></b>`).join('');
      box.append(el);
    });
  }
  const update = () => { draw(); o.change(); };

  box.addEventListener('pointerdown', (e) => {
    if (e.button || !(e.target instanceof Element) || e.target.closest('button, input, video[controls]')) return;
    e.preventDefault();
    box.focus({ preventScroll: true });
    const from = place(e), handle = e.target.closest<HTMLElement>('[data-h]')?.dataset.h, hit = e.target.closest<HTMLElement>('.area');
    const at = hit ? Number(hit.dataset.i) : -1, before = JSON.stringify(areas), old = at >= 0 ? { ...areas[at] } : null;
    const others = o.one ? [] : [...areas];
    let moved = false;
    if (at >= 0) { chosen = at; draw(); }
    box.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => {
      const to = place(m);
      if (old && handle) areas[at] = pulled(old, handle, to, ratio());
      else if (old) areas[at] = { ...old, x: between(old.x + to.x - from.x, 0, 1 - old.width), y: between(old.y + to.y - from.y, 0, 1 - old.height) };
      else {
        const r = rectangle(from, to, ratio());
        const real = r.width > LEAST && r.height > LEAST;
        areas = real ? [...others, r] : o.one ? JSON.parse(before) : others;
        chosen = real ? areas.length - 1 : -1;
      }
      moved = true;
      update();
    };
    const up = () => {
      box.removeEventListener('pointermove', move);
      box.removeEventListener('pointerup', up);
      box.removeEventListener('pointercancel', up);
      if (moved && JSON.stringify(areas) !== before) { past.push(before); }
      else if (at < 0) chosen = -1;
      update();
    };
    box.addEventListener('pointermove', move);
    box.addEventListener('pointerup', up);
    box.addEventListener('pointercancel', up);
  });
  box.addEventListener('keydown', (e) => {
    const a = areas[chosen];
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') { e.preventDefault(); return undo(); }
    if (!a) return;
    if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); return remove(); }
    const step = e.shiftKey ? 0.02 : 0.002, by = ({ ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] } as Record<string, number[]>)[e.key];
    if (!by) return;
    e.preventDefault();
    remember();
    a.x = between(a.x + by[0], 0, 1 - a.width);
    a.y = between(a.y + by[1], 0, 1 - a.height);
    update();
  });
  function undo() {
    const last = past.pop();
    if (last === undefined) return;
    areas = JSON.parse(last);
    chosen = -1;
    update();
  }
  function remove() {
    if (chosen < 0) return;
    remember();
    areas.splice(chosen, 1);
    chosen = -1;
    update();
  }
  return {
    get areas() { return areas; },
    get selected(): Area | undefined { return areas[chosen]; },
    set(list: Area[], select = -1) { remember(); areas = list; chosen = select; update(); },
    /** Draws again without asking for anything, when time moves on. */
    draw, undo, remove,
  };
}
