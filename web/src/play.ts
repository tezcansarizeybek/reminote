// Ad removal bought inside the Android app through Google Play. The server names the product and the account's
// reference, Google Play takes the payment, and the server asks Google whether it was paid.
import { registerPlugin } from '@capacitor/core';
import { api, ApiError } from './api';
import { t } from './i18n';
import { isNative } from './native';
import { refreshAccount, serverAccount } from './sync';
import { toast } from './ui';

type Bought = { token: string; paid: boolean; acknowledged: boolean };
type Answer = { state: 'bought' | 'owned' | 'cancelled'; purchases: Bought[] };
const Billing = registerPlugin<{
  price(o: { product: string }): Promise<{ price: string }>;
  buy(o: { product: string; reference: string }): Promise<Answer>;
  owned(): Promise<Answer>;
  addListener(event: 'changed', on: () => void): Promise<unknown>;
}>('PlayBilling');

const shop = () => (isNative() ? serverAccount()?.play ?? null : null);

/** Google Play's price for this phone: undefined while asking, null when Google Play has none to give. */
let price: string | null | undefined, asking = false;
export function playOffer(): { price: string | null | undefined } | null {
  const sold = shop();
  if (!sold?.offer) return null;
  if (price === undefined && !asking) {
    asking = true;
    void Billing.price(sold).then((r) => r.price, () => null).then((p) => {
      price = p;
      asking = false;
      window.dispatchEvent(new Event('reminote:account'));
    });
  }
  return { price };
}
/** The next look at the offer asks again: someone may have signed in to Google Play since. */
export const forgetPlayPrice = () => { if (price === null) price = undefined; };

/** Tokens the server has dealt with since the app opened. */
const settled = new Set<string>();

/** Hands the purchases to the server; what became of the last one. A token it could not take is sent again later. */
async function settle(purchases: Bought[]): Promise<'paid' | 'pending' | 'other' | 'none'> {
  let end: 'paid' | 'pending' | 'other' | 'none' = 'none';
  for (const { token, paid } of purchases) {
    if (!paid) {
      end = 'pending';
      continue;
    }
    const { state, yours } = await api<{ state: string; yours?: boolean }>('POST', '/api/payments/play', { token });
    if (state !== 'pending') settled.add(token);
    end = state === 'pending' ? 'pending' : state !== 'purchased' ? 'none' : yours ? 'paid' : 'other';
  }
  return end;
}

let listening = false;
/** Tells the server about payments it has not heard of or not confirmed yet: at the start and on every return. */
export async function restorePlay() {
  if (!shop()) return;
  if (!listening) {
    listening = true;
    void Billing.addListener('changed', () => void restorePlay());
  }
  try {
    const { purchases } = await Billing.owned();
    const news = purchases.filter((p) => p.paid && !settled.has(p.token) && (!p.acknowledged || serverAccount()?.ads?.free === false));
    if (news.length && (await settle(news)) === 'paid') await refreshAccount();
  } catch {
    // No Google Play here, or no connection: the next return tries again.
  }
}

export async function buyPlay() {
  let answer: Answer;
  try {
    answer = await Billing.buy(await api<{ product: string; reference: string }>('POST', '/api/payments/play/start'));
  } catch (e) {
    // Already ad-free, by a payment or the admin's list on another device.
    if (e instanceof ApiError && e.status === 409) await refreshAccount();
    else toast(t('ads.play_acilamadi'));
    return;
  }
  if (answer.state === 'cancelled') return;
  try {
    const end = await settle(answer.purchases);
    if (end === 'pending') toast(t('ads.bekleniyor'));
    else if (end === 'other') toast(t('ads.baska_hesap'));
    else if (end === 'none') toast(t('ads.play_acilamadi'));
    await refreshAccount();
  } catch (e) {
    // Paid, but the server could not confirm it yet; restorePlay goes on trying.
    toast(t(e instanceof ApiError && e.status >= 400 && e.status < 500 ? 'ads.play_acilamadi' : 'ads.bekleniyor'));
  }
}
