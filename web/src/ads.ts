// The trial ad slot under the screen, on the website only, and the way out of it. It holds no ad network yet.
// `with-ads` on the page shows whatever is marked with data-offer (ads.css). The desktop app only says in the
// settings whether the account is ad-free. The Android app sells through Google Play there (play.ts): its rules
// do not let the app lead to a payment page of our own (deploy/PAYMENTS.md).
import './ads.css';
import { adGate, adStatus, type AdStatus } from './ad-gate';
import { api, ApiError } from './api';
import { desktop } from './desktop';
import { locale, t } from './i18n';
import { icons } from './icons';
import { isNative } from './native';
import { buyPlay, playOffer } from './play';
import { auth, refreshAccount, serverAccount } from './sync';
import { esc, toast } from './ui';

const onSite = () => !isNative() && !desktop;

export const adSlot = adGate((wanted) => {
  const on = wanted && onSite();
  document.documentElement.classList.toggle('with-ads', on);
  document.getElementById('adSlot')?.remove();
  if (!on) return;
  const slot = document.createElement('aside');
  slot.id = 'adSlot';
  slot.setAttribute('aria-label', t('ads.reklam'));
  slot.innerHTML = `<strong>${esc(t('ads.reklam'))}</strong><span>${esc(t('ads.deneme'))}</span><a href="#/settings" data-offer>${esc(t('ads.kaldir'))}</a>`;
  document.getElementById('view')?.after(slot);
});

const statusText: Record<AdStatus, Parameters<typeof t>[0]> = {
  admin: 'ads.durum_yonetici',
  purchase: 'ads.durum_odeme',
  refunded: 'ads.durum_iade',
  free: 'ads.durum_ucretsiz',
  unknown: 'ads.durum_bilinmiyor',
};
export const currentAdStatus = () => adStatus(auth.currentUser?.uid ?? null, serverAccount());
/** What the account screen says about ads, from the account alone: the same on the site and in every app. */
export const adStatusText = () => t(statusText[currentAdStatus()]);

/** The price as the server set it; null while this account cannot buy. */
function price(): string | null {
  const offered = serverAccount()?.offer;
  if (!offered) return null;
  const money = new Intl.NumberFormat(locale(), { style: 'currency', currency: offered.currency });
  return money.format(offered.amount / 10 ** (money.resolvedOptions().maximumFractionDigits ?? 2));
}

/** The home screen's way to the offer. */
export function offerLink() {
  if (!onSite()) return '';
  const cost = price();
  return `<a class="offer-link" href="#/settings" data-offer>${icons.eyeOff}<span><b>${esc(t('ads.kaldir'))}</b><small>${esc(cost ? t('ads.kisa_fiyat', { p0: cost }) : t('ads.kisa'))}</small></span>${icons.chevron}</a>`;
}

/** The only offer there is, in the settings. */
export function offer() {
  const play = playOffer();
  if (!onSite() && !play) return '';
  // While Google Play is asked for its price the button waits; without one there is nothing to press.
  const cost = play ? (play.price === undefined ? '…' : play.price) : price();
  return `<section class="offer"${play ? '' : ' data-offer'} aria-labelledby="offerTitle"><span class="set-icon">${icons.eyeOff}</span>
  <div><h2 id="offerTitle">${esc(t('ads.kaldir'))}</h2><p>${esc(t('ads.tek_sefer'))}</p>${cost
    ? `<button type="button" class="btn primary" data-act="buy"${cost === '…' ? ' disabled' : ''}>${esc(t('ads.satin_al', { p0: cost }))}</button><p class="offer-state">${icons.hourglass}<span>${esc(t('ads.deneme_odeme'))}</span></p>`
    : `<p class="offer-state">${icons.hourglass}<span>${esc(t(play ? 'ads.play_acilamadi' : 'ads.henuz_degil'))}</span></p>`}</div></section>`;
}

/** Leaves for the payment page, or opens Google Play's sheet. The server ties the payment to this account first. */
export async function buy(button: HTMLElement) {
  button.toggleAttribute('disabled', true);
  try {
    if (playOffer()) return await buyPlay();
    if (!onSite()) return;
    const { url } = await api<{ url: string }>('POST', '/api/payments/checkout');
    location.assign(url);
  } catch (e) {
    // Already ad-free, by a payment or the admin's list on another device.
    if (e instanceof ApiError && e.status === 409) await refreshAccount();
    else toast(t('ads.odeme_acilamadi'));
  } finally {
    button.toggleAttribute('disabled', false);
  }
}
