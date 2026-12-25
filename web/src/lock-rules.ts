// When the app lock closes and how long a wrong PIN has to wait. No browser imports.

/** Minutes away or idle before it locks; 0: as soon as the app is left. */
export const LOCK_AFTER = [0, 1, 5, 15, 60] as const;
export const validPin = (pin: string) => /^\d{4,12}$/.test(pin);

/** Whether a page opened or shown now has to ask, given when the app was last used. */
export const mustLock = (after: number, seen: number, now = Date.now()) => after === 0 || !(seen > 0) || seen > now || now - seen > after * 60_000;

/** Five tries are free; then half a minute, doubling up to an hour. */
export const waitAfter = (wrong: number) => (wrong < 5 ? 0 : Math.min(3600, 30 * 2 ** (wrong - 5)) * 1000);
