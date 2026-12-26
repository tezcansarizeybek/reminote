// Decides when the ad slot may be seen: only while the server has said that this very account
// is not ad-free. Loading, offline and unknown all mean no ad.

export type Ads = { free: boolean; reason: 'admin' | 'purchase' | 'refunded' | null };
type Known = { uid: string; ads?: Ads } | null;

export type AdStatus = 'admin' | 'purchase' | 'refunded' | 'free' | 'unknown';
/** The account's own state, whether or not this platform shows ads at all. */
export const adStatus = (uid: string | null, account: Known): AdStatus =>
  uid === null || account?.uid !== uid || !account.ads ? 'unknown' : account.ads.reason ?? 'free';

/** `paint` is called at once, and only when the slot appears or goes. */
export function adGate(paint: (on: boolean) => void) {
  let uid: string | null = null;
  let on = false;
  const set = (next: boolean) => {
    if (next === on) return;
    on = next;
    paint(on);
  };
  return {
    /** Someone else is signing in, or nobody is signed in: nothing is known about them yet. */
    account(next: string | null) {
      uid = next;
      set(false);
    },
    /** What the server said last. An answer about another account hides the slot too. */
    known(account: Known) {
      set(uid !== null && account?.uid === uid && account.ads?.free === false);
    },
  };
}
