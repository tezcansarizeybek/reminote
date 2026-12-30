// The settings screen: the one offer to remove ads, the account, privacy and the app itself.

import { adStatusText, buy, currentAdStatus, offer } from './ads';
import { desktop } from './desktop';
import { t } from './i18n';
import { icons } from './icons';
import { openLockSettings } from './lock';
import { isNative } from './native';
import { forgetPlayPrice } from './play';
import { enableNotifications, notificationsAsk } from './reminders';
import type { Route } from './routes';
import { showShortcuts } from './shortcuts';
import { auth, recoveryKey, refreshAccount } from './sync';
import { askText, esc } from './ui';

/** What the shell lends the screen. */
type Shell = { signOut: () => void; languagePicker: () => string };

const actions: Record<string, (button: HTMLElement) => void> = {
  buy: (button) => void buy(button),
  lock: openLockSettings,
  key: () => {
    const key = recoveryKey();
    if (key) void askText(t('main.kurtarma_anahtariniz_guvenli_bir_yerde_saklayin'), key, { readonly: true });
  },
  backup: () => void import('./backup').then((m) => m.openBackup()),
  notifications: (button) => void enableNotifications().then(() => { if (!notificationsAsk()) button.remove(); }),
  shortcuts: showShortcuts,
  update: () => void import('./update').then((m) => m.checkForUpdate(false)),
};

const inside = (icon: string, title: string, hint = '') =>
  `<span class="set-icon">${icon}</span><span class="grow"><b>${esc(title)}</b>${hint ? `<small>${esc(hint)}</small>` : ''}</span>${icons.chevron}`;
const action = (id: string, icon: string, title: string, hint = '') => `<button type="button" class="set-row" data-act="${id}">${inside(icon, title, hint)}</button>`;
const group = (title: string, rows: string) => `<section class="set-group"><h2>${esc(title)}</h2><div class="set-rows">${rows}</div></section>`;

export const settingsRoute = (shell: Shell): Route => (host, { args }) => {
  host.innerHTML = `<div class="settings"><h1 class="page-title">${esc(t('settings.baslik'))}</h1>
    <div id="offerPlace"></div>
    ${group(t('settings.hesap'), `<div class="set-row"><span class="set-icon">${icons.user}</span><span class="grow"><b class="set-email">${esc(auth.currentUser?.email ?? '')}</b></span><button type="button" class="btn small" data-act="out">${esc(t('main.cikis_yap'))}</button></div>
      <div class="set-row"><span class="set-icon">${icons.eyeOff}</span><span class="grow"><b>${esc(t('ads.durum'))}</b><small id="adStatus" role="status"></small></span></div>
      <div class="set-row">${shell.languagePicker()}</div>`)}
    ${group(t('settings.gizlilik'), action('lock', icons.lock, t('lock.baslik'), t('lock.aciklama'))
      + action('key', icons.shield, t('main.kurtarma_anahtarini_goster'), t('settings.anahtar_aciklama'))
      + action('backup', icons.save, t('trash.yedekleme'), t('trash.yedek_aciklama')))}
    ${group(t('settings.uygulama'), (notificationsAsk() ? action('notifications', icons.bell, t('tasks.bildirimleri_ac')) : '')
      + action('shortcuts', icons.keyboard, t('shortcuts.kisayollar'))
      + `<a class="set-row" href="#/trash">${inside(icons.trash, t('nav.cop_kutusu'))}</a>`
      + (isNative() || desktop ? action('update', icons.refresh, t('update.guncellemeleri_denetle'), '…') : ''))}
  </div>`;
  const version = host.querySelector('[data-act="update"] small');
  if (version) void import('./update').then((m) => m.currentVersion()).then((v) => { version.textContent = v ? t('update.surum', { p0: v }) : ''; });
  host.addEventListener('click', (e) => {
    const button = (e.target as Element).closest<HTMLElement>('[data-act]');
    if (!button) return;
    if (button.dataset.act === 'out') shell.signOut();
    else actions[button.dataset.act!]?.(button);
  });
  // Back from the payment page: the provider tells the server on its own, usually within seconds.
  let asks = args[0] === 'paid' ? 20 : 0;
  if (asks) history.replaceState(history.state, '', '#/settings');
  const status = host.querySelector<HTMLElement>('#adStatus')!, place = host.querySelector('#offerPlace')!;
  const paint = () => {
    const now = currentAdStatus();
    if (now === 'purchase' || now === 'admin') asks = 0;
    const waiting = asks > 0;
    status.dataset.status = now;
    status.textContent = waiting ? t('ads.bekleniyor') : adStatusText();
    place.innerHTML = waiting ? '' : offer();
  };
  let timer: ReturnType<typeof setTimeout> | undefined, open = true;
  const ask = async () => {
    await refreshAccount();
    if (!open) return;
    if (asks) asks--;
    paint();
    if (asks) timer = setTimeout(ask, 3000);
  };
  forgetPlayPrice();
  window.addEventListener('reminote:account', paint);
  paint();
  void ask();
  return {
    stop: () => {
      open = false;
      clearTimeout(timer);
      window.removeEventListener('reminote:account', paint);
    },
  };
};
