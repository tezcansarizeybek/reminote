// What a home screen widget is, and small parts they share.

import type { Size } from './home-layout';
import { currentUid } from './sync';
import { esc } from './ui';

export type WidgetContext = {
  /** Goes to a screen; from a widget on the desktop, in the main window. */
  go(hash: string): void;
  /** On its own on the desktop: what needs room opens in the main window. */
  alone: boolean;
};
export type Widget = {
  id: string;
  icon: string;
  label(): string;
  size: Size;
  /** On the home screen until the user changes it. */
  start?: boolean;
  /** Its window on the desktop, in pixels. */
  window: [width: number, height: number];
  /** The screen its title opens. */
  href?: string;
  /** Has a look of its own instead of a titled card. */
  bare?: boolean;
  available?(): boolean;
  /** The + in its corner. */
  add?(ctx: WidgetContext): void;
  mount(host: HTMLElement, ctx: WidgetContext): () => void;
};

export const empty = (text: string, action = '') => `<div class="w-empty"><p>${esc(text)}</p>${action}</div>`;

/** Runs `draw` once for feeds that answer in the same moment. */
export function once(draw: () => void) {
  let waiting = false;
  return () => {
    if (waiting) return;
    waiting = true;
    queueMicrotask(() => {
      waiting = false;
      draw();
    });
  };
}

/** Calls `tick` every `ms`; returns how to stop it. */
export function every(ms: number, tick: () => void) {
  const timer = setInterval(tick, ms);
  return () => clearInterval(timer);
}

export function on<K extends keyof HTMLElementEventMap>(host: HTMLElement, type: K, run: (e: HTMLElementEventMap[K]) => void) {
  host.addEventListener(type, run);
  return () => host.removeEventListener(type, run);
}

const changes = new EventTarget();
/**
 * What a widget remembers on this device for this account. The one on the home screen and the one on the
 * desktop share it: `watch` tells of a change made in either.
 */
export function kept<T>(name: string, read: (saved: unknown) => T) {
  const key = () => `remi.w.${name}.${currentUid()}`;
  return {
    get(): T {
      try {
        return read(JSON.parse(localStorage.getItem(key()) ?? 'null'));
      } catch {
        return read(null);
      }
    },
    /** False when there is no room for it. */
    set(value: T) {
      try {
        localStorage.setItem(key(), JSON.stringify(value));
      } catch {
        return false;
      }
      changes.dispatchEvent(new Event(name));
      return true;
    },
    watch(cb: () => void) {
      const stored = (e: StorageEvent) => { if (e.key === key()) cb(); };
      changes.addEventListener(name, cb);
      addEventListener('storage', stored);
      return () => {
        changes.removeEventListener(name, cb);
        removeEventListener('storage', stored);
      };
    },
  };
}
