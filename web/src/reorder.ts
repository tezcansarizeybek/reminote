// Pointer drag-and-drop for cards. Items are `[data-id]` children of `[data-drop]`
// containers inside `root`; an item can move within its container or to another one.
// No library: the dragged card moves in the DOM as the pointer goes, a floating copy
// follows the pointer, and `onDrop` gets the final order of the container it landed in.

export type Drop = { id: string; container: HTMLElement; order: string[]; from: HTMLElement };

const THRESHOLD = 6;

export function enableReorder(
  root: HTMLElement,
  opts: { enabled: () => boolean; onDrop: (drop: Drop) => void; handle?: string },
) {
  let suppressClick = false;

  root.addEventListener('pointerdown', (down) => {
    if (down.button !== 0 || !opts.enabled()) return;
    const target = down.target as HTMLElement;
    const onHandle = !!(opts.handle && target.closest(opts.handle));
    if (target.closest('input, button, a, textarea, select, audio, video, [contenteditable]') && !onHandle) return;
    // Touch scrolls the page; it drags only from a handle (which sets touch-action: none).
    if (down.pointerType === 'touch' && !onHandle) return;
    const item = target.closest<HTMLElement>('[data-drop] > [data-id]');
    if (!item || !root.contains(item)) return;
    const from = item.parentElement!;
    const kind = from.dataset.drop ?? '';
    const startX = down.clientX, startY = down.clientY;
    let ghost: HTMLElement | null = null;
    let offsetX = 0, offsetY = 0;
    let lastPoint = { x: startX, y: startY };
    let scrollTimer = 0;

    const start = () => {
      const rect = item.getBoundingClientRect();
      offsetX = startX - rect.left;
      offsetY = startY - rect.top;
      ghost = item.cloneNode(true) as HTMLElement;
      ghost.classList.add('drag-ghost');
      ghost.removeAttribute('data-id');
      ghost.style.width = `${rect.width}px`;
      document.body.append(ghost);
      item.classList.add('drag-source');
      document.body.classList.add('dragging');
      scrollTimer = window.setInterval(autoScroll, 16);
    };

    const autoScroll = () => {
      const edge = 70;
      const y = lastPoint.y;
      if (y < edge) window.scrollBy(0, -Math.ceil((edge - y) / 5));
      else if (y > innerHeight - edge) window.scrollBy(0, Math.ceil((y - (innerHeight - edge)) / 5));
      // Wide boards scroll sideways inside their own container.
      const board = item.closest<HTMLElement>('[data-scroll-x]');
      if (board) {
        const r = board.getBoundingClientRect();
        if (lastPoint.x < r.left + edge) board.scrollLeft -= 12;
        else if (lastPoint.x > r.right - edge) board.scrollLeft += 12;
      }
    };

    const move = (e: PointerEvent) => {
      lastPoint = { x: e.clientX, y: e.clientY };
      if (!ghost) {
        if (Math.hypot(e.clientX - startX, e.clientY - startY) < THRESHOLD) return;
        start();
      }
      e.preventDefault();
      ghost!.style.transform = `translate(${e.clientX - offsetX}px, ${e.clientY - offsetY}px) rotate(1.5deg)`;
      const under = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
      // Items only move between containers of their own kind (cards to card lists, columns to the row).
      const container = under?.closest<HTMLElement>(`[data-drop="${CSS.escape(kind)}"]`);
      if (!container || !root.contains(container)) return;
      const other = [...container.children].find(
        (child): child is HTMLElement => child instanceof HTMLElement && child.dataset.id != null && child.contains(under),
      );
      if (other && other !== item && other.parentElement === container) {
        const r = other.getBoundingClientRect();
        // In a grid the neighbour in the same row is passed sideways, one in another row up or down.
        const mine = item.getBoundingClientRect();
        const horizontal = kind === 'row' || (kind === 'grid' && mine.top < r.bottom && mine.bottom > r.top);
        const after = horizontal ? e.clientX > r.left + r.width / 2 : e.clientY > r.top + r.height / 2;
        if (after) other.after(item);
        else other.before(item);
      } else if (!other && item.parentElement !== container) {
        // Empty space in another container: append at its end.
        const tail = container.querySelector(':scope > [data-drop-end]');
        if (tail) tail.before(item);
        else container.append(item);
      }
    };

    const end = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
      window.clearInterval(scrollTimer);
      if (!ghost) return;
      ghost.remove();
      item.classList.remove('drag-source');
      document.body.classList.remove('dragging');
      suppressClick = true;
      setTimeout(() => (suppressClick = false), 0);
      const container = item.parentElement!;
      opts.onDrop({
        id: item.dataset.id!,
        container,
        from,
        order: [...container.querySelectorAll<HTMLElement>(':scope > [data-id]')].map((el) => el.dataset.id!),
      });
    };

    window.addEventListener('pointermove', move, { passive: false });
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
  });

  // A drag ends with a click on the card under the pointer; it must not open it.
  root.addEventListener('click', (e) => {
    if (suppressClick) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }, { capture: true });
}

/**
 * Positions for `order` after one item moved: the moved item gets the midpoint of its
 * neighbours when both have positions; otherwise the whole list is renumbered.
 * Returns only the records whose position changes.
 */
export function positionsFor(order: string[], movedId: string, current: (id: string) => number | null): Map<string, number> {
  const out = new Map<string, number>();
  const i = order.indexOf(movedId);
  const prev = i > 0 ? current(order[i - 1]) : null;
  const next = i < order.length - 1 ? current(order[i + 1]) : null;
  const neighboursKnown = (i === 0 || prev != null) && (i === order.length - 1 || next != null);
  if (neighboursKnown) {
    const value = prev == null && next == null ? 0
      : prev == null ? next! - 1024
      : next == null ? prev + 1024
      : (prev + next) / 2;
    // Midpoints stay distinct for ~50 moves between the same two cards; renumber past that.
    if ((prev == null || value !== prev) && (next == null || value !== next) && Math.abs(value) < 1e12) {
      out.set(movedId, value);
      return out;
    }
  }
  order.forEach((id, index) => {
    const value = (index + 1) * 1024;
    if (current(id) !== value) out.set(id, value);
  });
  return out;
}

/** Sort: records never placed by hand first (newest on top), then by position. */
export function byPosition<T extends { position?: unknown; updated_at: string }>(a: T, b: T): number {
  const pa = typeof a.position === 'number' ? a.position : null;
  const pb = typeof b.position === 'number' ? b.position : null;
  if (pa == null && pb == null) return b.updated_at.localeCompare(a.updated_at);
  if (pa == null) return -1;
  if (pb == null) return 1;
  return pa - pb;
}
