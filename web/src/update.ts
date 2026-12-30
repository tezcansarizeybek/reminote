// New versions of the phone and desktop apps: they look at /downloads/<platform>.json on our site
// (android, windows, mac, linux) and, when it is newer, offer "Update". The phone downloads the APK and
// opens Android's installer; the desktop app opens the download in the browser.
import { registerPlugin } from '@capacitor/core';
import { desktop } from './desktop';
import { t } from './i18n';
import { apiFetch, isNative, SITE } from './native';
import { unsent } from './sync';
import { isTauri } from './tauri';
import { ask, dialog, esc, toast } from './ui';

type Release = { version: string; url: string; notes?: Record<string, string> | string };
type Updater = {
  canInstall(): Promise<{ allowed: boolean }>;
  allowInstalls(): Promise<void>;
  download(o: { url: string; version: string }): Promise<void>;
  addListener(e: 'downloaded', cb: (ev: { ok: boolean }) => void): Promise<{ remove(): void }>;
};
const updater = registerPlugin<Updater>('AppUpdater');
const CHECKED = 'remi.update.checked';

const code = (v: string) => v.split('.').map((n) => parseInt(n, 10) || 0).reduce((a, n, i) => a + n * [10000, 100, 1][i]!, 0);

/** This build's version: the phone app's, the desktop app's, or null on the web. */
export async function currentVersion(): Promise<string | null> {
  // The first Windows build (1.0.0) had no version bridge.
  if (desktop) return typeof desktop.version === 'function' ? desktop.version() : '1.0.0';
  if (!isNative()) return null;
  const { App } = await import('@capacitor/app');
  return (await App.getInfo()).version;
}

async function latest(): Promise<Release | null> {
  const os = desktop?.platform ?? 'win32';
  const platform = desktop ? (os === 'darwin' ? 'mac' : os === 'linux' ? 'linux' : 'windows') : isNative() ? 'android' : null;
  if (!platform) return null;
  const res = await apiFetch(`/downloads/${platform}.json?t=${Date.now()}`).catch(() => null);
  if (!res?.ok) return null;
  return (await res.json().catch(() => null)) as Release | null;
}

let watching = false;
/** Checks now, whenever the app comes back to the front, and every hour while it stays open. */
export function watchForUpdates() {
  void checkForUpdate(true);
  if (watching) return;
  watching = true;
  document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && void checkForUpdate(true));
  setInterval(() => void checkForUpdate(true), 3600_000);
}

let offered = '';
/** Looks for a newer version; `quiet` skips the "you are up to date" note and checks at most every 20 minutes. */
export async function checkForUpdate(quiet = true) {
  if (quiet) {
    const last = Number(localStorage.getItem(CHECKED) ?? 0);
    if (Date.now() - last < 20 * 60_000) return;
  }
  const [mine, release] = await Promise.all([currentVersion(), latest()]);
  if (!mine || !release) {
    if (!quiet) toast(t('update.denetlenemedi'));
    return;
  }
  localStorage.setItem(CHECKED, String(Date.now()));
  if (code(release.version) <= code(mine)) {
    if (!quiet) toast(t('update.guncel', { p0: mine }));
    return;
  }
  // Asked once per version while the app stays open; the menu button asks again.
  if (quiet && offered === release.version) return;
  offered = release.version;
  offer(mine, release);
}

function offer(mine: string, release: Release) {
  const notes = typeof release.notes === 'string' ? release.notes : release.notes?.[document.documentElement.lang] ?? release.notes?.en ?? '';
  const dlg = dialog(`<form method="dialog" class="update-box">
    <h2>${esc(t('update.yeni_surum', { p0: release.version }))}</h2>
    <p class="hint">${esc(t('update.su_an', { p0: mine }))}</p>
    ${notes ? `<p>${esc(notes)}</p>` : ''}
    <div class="foot"><button type="button" class="btn" data-close>${esc(t('update.sonra'))}</button>
      <button type="submit" class="btn primary">${esc(t('update.guncelle'))}</button></div></form>`);
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  dlg.querySelector('form')!.addEventListener('submit', (e) => {
    e.preventDefault();
    dlg.close();
    void install(release);
  });
}

/** Text in the file editor that was never saved; it is kept only in this app's storage. */
function unsavedText(): boolean {
  try {
    const { open } = JSON.parse(localStorage.getItem('remi.files.session') ?? '{}') as { open?: { text?: string }[] };
    return !!open?.some((d) => d.text);
  } catch {
    return false;
  }
}

async function install(release: Release) {
  // The next version replaces Electron and starts with empty storage, so nothing may be left only here.
  if (desktop && !isTauri && (unsavedText() || (await unsent().catch(() => 1)))) {
    toast(t('update.once_esitle'));
    return;
  }
  const url = release.url.startsWith('/') ? `${SITE}${release.url}` : release.url;
  if (desktop) {
    if (typeof desktop.openExternal === 'function') await desktop.openExternal(url);
    else window.open(url, '_blank');
    toast(t('update.indiriliyor_kurun'));
    return;
  }
  if (!(await updater.canInstall()).allowed) {
    if (!(await ask(t('update.izin_gerekli')))) return;
    await updater.allowInstalls();
    return;
  }
  const sub = await updater.addListener('downloaded', ({ ok }) => {
    sub.remove();
    if (!ok) toast(t('update.indirilemedi'));
  });
  await updater.download({ url, version: release.version });
  toast(t('update.indiriliyor'));
}
