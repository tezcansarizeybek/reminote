// Touch feel for the phone app and small touch screens: page transitions, pull to refresh, taps that answer.
import { haptic } from './native';
import { refreshNow } from './sync';
import { t } from './i18n';

const touch = () => matchMedia('(pointer: coarse)').matches && matchMedia('(max-width: 760px)').matches;
// Tabs (home included) are one level; a board inside Planning is two.
const depth = (hash: string) => Math.max(1, hash.replace(/^#\/?/, '').split('/').filter(Boolean).length);
let lastHash = location.hash;
const scrolls = new Map<string, number>();

/** Call before the old screen goes: keeps where it was scrolled, for coming back to it. */
export function leaveView() {
  scrolls.set(lastHash, window.scrollY);
}

/**
 * Marks a freshly mounted screen so it slides (deeper / back) or fades (tab to tab) in.
 * Returns where to scroll: back to the old spot when going back, else the top.
 */
export function enterView(view: HTMLElement): number {
  const a = depth(lastHash);
  const b = depth(location.hash);
  lastHash = location.hash;
  if (touch() && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
    view.classList.add(b > a ? 'enter-forward' : b < a ? 'enter-back' : 'enter-fade');
    view.addEventListener('animationend', () => view.classList.remove('enter-forward', 'enter-back', 'enter-fade'), { once: true });
  }
  return b < a ? scrolls.get(location.hash) ?? 0 : 0;
}

/** Drag down at the top of a screen to sync now. */
export function installPullToRefresh(onDone: () => void) {
  const spinner = document.createElement('div');
  spinner.className = 'ptr';
  spinner.setAttribute('aria-hidden', 'true');
  spinner.innerHTML = '<svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-6.2-8.56"/><path d="M21 3v6h-6"/></svg>';
  document.body.append(spinner);
  const LIMIT = 76;
  let startY = 0, startX = 0, pull = 0, active = false, busy = false, buzzed = false;

  const blocked = (target: EventTarget | null) =>
    !touch() || busy || window.scrollY > 0 || document.querySelector('dialog[open], .record-menu') ||
    (target instanceof Element && !!target.closest('[data-scroll-x], .board, input, textarea, select, [contenteditable="true"], .ProseMirror'));

  const set = (px: number) => {
    spinner.style.setProperty('--pull', `${px}px`);
    spinner.style.setProperty('--turn', `${(px / LIMIT) * 270}deg`);
    spinner.classList.toggle('ready', px >= LIMIT);
  };

  addEventListener('touchstart', (e) => {
    active = !blocked(e.target) && e.touches.length === 1;
    if (!active) return;
    startY = e.touches[0].clientY;
    startX = e.touches[0].clientX;
    pull = 0;
    buzzed = false;
  }, { passive: true });

  addEventListener('touchmove', (e) => {
    if (!active) return;
    const dy = e.touches[0].clientY - startY;
    const dx = Math.abs(e.touches[0].clientX - startX);
    if (dy <= 0 || dx > dy || window.scrollY > 0) {
      if (pull) set(0);
      pull = 0;
      if (dx > dy) active = false;
      return;
    }
    pull = Math.min(LIMIT * 1.5, dy * 0.5);
    spinner.classList.add('show');
    set(pull);
    if (pull >= LIMIT && !buzzed) { buzzed = true; haptic(); }
    if (e.cancelable) e.preventDefault();
  }, { passive: false });

  addEventListener('touchend', () => {
    if (!active) return;
    active = false;
    if (pull < LIMIT) {
      spinner.classList.remove('show');
      set(0);
      return;
    }
    busy = true;
    spinner.classList.add('spin');
    spinner.setAttribute('aria-label', t('admin.yukleniyor'));
    set(LIMIT);
    const started = Date.now();
    void refreshNow().catch(() => {}).then(() => new Promise((r) => setTimeout(r, Math.max(0, 500 - (Date.now() - started))))).then(() => {
      spinner.classList.remove('spin', 'show');
      set(0);
      busy = false;
      onDone();
    });
  });
}
