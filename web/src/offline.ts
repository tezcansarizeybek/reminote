// The site's own offline copy (sw.js). The phone and desktop apps carry their files with them.
import { isNative } from './native';
import { isTauri } from './tauri';

declare const __BUILD__: string;

/** Asked for by build: a cache in between may hold on to the last one for hours. */
export function startOffline() {
  if (!import.meta.env.PROD || isNative() || isTauri || !('serviceWorker' in navigator)) return;
  // After the page is up: fetching ahead must not slow the first visit down.
  const go = () => setTimeout(() => void navigator.serviceWorker.register(`/sw.js?${__BUILD__}`).catch((e) => console.warn('Offline copy', e)), 3000);
  if (document.readyState === 'complete') go();
  else window.addEventListener('load', go, { once: true });
}
