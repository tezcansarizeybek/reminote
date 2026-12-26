// What a home screen widget is, and small parts they share.

import type { Size } from './home-layout';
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
