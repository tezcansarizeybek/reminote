// A page left open for long (a browser tab, or the desktop app waiting in the tray) learns when a newer
// version of the site is live and moves to it: by itself while nobody is looking, otherwise from a bar.
// The phone and Tauri apps carry their own copy of the site, so they update through a new version instead.
import { t } from './i18n';
import { isNative } from './native';
import { isTauri } from './tauri';
import { esc } from './ui';

declare const __BUILD__: string;

let newer = false;
let checking = false;

const busy = () => !!document.querySelector('dialog[open]');

/** The build of the page the site serves now (from its <meta name="reminote-build">). */
async function liveBuild(): Promise<string | null> {
  const res = await fetch(`/index.html?t=${Date.now()}`, { cache: 'no-store' }).catch(() => null);
  if (!res?.ok) return null;
  const html = await res.text().catch(() => '');
  return /<meta name="reminote-build" content="(\d+)"/.exec(html)?.[1] ?? null;
}

function showBar() {
  if (document.getElementById('freshBar')) return;
  const bar = document.createElement('div');
  bar.id = 'freshBar';
  bar.setAttribute('role', 'status');
  bar.innerHTML = `<span>${esc(t('update.yeni_surum_hazir'))}</span>
    <button type="button" class="btn small primary">${esc(t('update.yenile'))}</button>`;
  bar.querySelector('button')!.addEventListener('click', () => location.reload());
  document.body.append(bar);
}

async function check() {
  if (checking || !navigator.onLine) return;
  checking = true;
  try {
    if (!newer) {
      const build = await liveBuild();
      newer = !!build && build !== __BUILD__;
    }
    if (!newer) return;
    // Nobody is looking, or they just came back with nothing open: take the new version now.
    if (!busy() && (document.hidden || document.visibilityState === 'visible' && justBack)) return location.reload();
    showBar();
  } finally {
    checking = false;
    justBack = false;
  }
}

let justBack = false;

export function startFreshness() {
  if (isNative() || isTauri || import.meta.env.DEV) return;
  setInterval(() => void check(), 10 * 60_000);
  document.addEventListener('visibilitychange', () => {
    justBack = document.visibilityState === 'visible';
    void check();
  });
  window.addEventListener('online', () => void check());
  void check();
}
