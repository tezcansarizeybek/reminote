// A PIN in front of the app on this device. It keeps people who hold the device out of the screen; it does
// not encrypt anything, the records are protected by the account key as before.
import './lock.css';
import { registerPlugin } from '@capacitor/core';
import { t } from './i18n';
import { LOCK_AFTER, mustLock, validPin, waitAfter } from './lock-rules';
import { haptic, isNative } from './native';
import { ask, background, esc, formDialog, toast, val } from './ui';

type Lock = { salt: string; hash: string; after: number; /** The phone's fingerprint or face opens it too. */ bio?: boolean; wrong?: number; until?: number };
const KEY = 'reminote.lock', SEEN = 'reminote.lock.seen';

const Device = registerPlugin<{
  available(): Promise<{ ok: boolean }>;
  check(o: { title: string; cancel: string }): Promise<{ ok: boolean }>;
  hideInRecents(o: { hide: boolean }): Promise<void>;
}>('DeviceLock');
const canUseBody = () => (isNative() ? Device.available().then((r) => r.ok, () => false) : Promise.resolve(false));
const checkBody = () => Device.check({ title: t('lock.kilitli'), cancel: t('lock.pin_ile') }).then((r) => r.ok, () => false);
const coverRecents = () => { if (isNative()) void Device.hideInRecents({ hide: lockSet() }).catch(() => {}); };

const read = (): Lock | null => {
  try {
    const lock = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Lock | null;
    return lock?.salt && lock.hash ? lock : null;
  } catch {
    return null;
  }
};
const write = (lock: Lock) => localStorage.setItem(KEY, JSON.stringify(lock));
export const lockSet = () => !!read();

const hex = (b: Uint8Array) => [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
async function hashOf(pin: string, salt: string) {
  const key = await crypto.subtle.importKey('raw', new TextEncoder().encode(pin), 'PBKDF2', false, ['deriveBits']);
  return hex(new Uint8Array(await crypto.subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: new TextEncoder().encode(salt), iterations: 400_000 }, key, 256)));
}

/** Checks a PIN and counts the wrong ones; how long to wait before the next try, in ms, when it is wrong. */
async function tryPin(pin: string): Promise<{ ok: boolean; wait: number }> {
  const before = read();
  if (!before) return { ok: true, wait: 0 };
  const left = Math.min((before.until ?? 0) - Date.now(), 3600_000);
  if (left > 0) return { ok: false, wait: left };
  const ok = (await hashOf(pin, before.salt)) === before.hash;
  const wrong = ok ? 0 : (before.wrong ?? 0) + 1, wait = waitAfter(wrong);
  write({ ...before, wrong, until: wait ? Date.now() + wait : 0 });
  return { ok, wait };
}

let screen: HTMLDialogElement | null = null;
let leave: () => Promise<void> = async () => {};
const seen = () => { if (!screen) localStorage.setItem(SEEN, String(Date.now())); };

export function lockNow() {
  if (screen || !lockSet()) return;
  localStorage.removeItem(SEEN);
  document.documentElement.classList.add('locked');
  const dlg = (screen = document.createElement('dialog'));
  dlg.className = 'lock-screen';
  dlg.setAttribute('aria-label', t('lock.kilitli'));
  dlg.innerHTML = `<form><img src="/icon.png" alt=""><h2>${esc(t('lock.kilitli'))}</h2>
    <input name="pin" type="password" inputmode="numeric" autocomplete="off" maxlength="12" aria-label="PIN" placeholder="PIN" required>
    <p class="error" role="alert"></p>
    <button type="submit" class="btn primary">${esc(t('main.kilidi_ac'))}</button>
    ${read()?.bio ? `<button type="button" class="btn" data-body>${esc(t('lock.parmak_izi'))}</button>` : ''}
    <button type="button" class="link" data-forgot>${esc(t('lock.unuttum'))}</button></form>`;
  const input = dlg.querySelector('input')!, error = dlg.querySelector<HTMLElement>('.error')!, button = dlg.querySelector<HTMLButtonElement>('[type=submit]')!;
  dlg.addEventListener('cancel', (e) => e.preventDefault());
  // Browsers close a dialog on a second Escape whatever the page says.
  dlg.addEventListener('close', () => { if (screen === dlg && !dlg.open) onTop(); });
  dlg.querySelector('form')!.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (button.disabled) return;
    button.disabled = true;
    const { ok, wait } = await tryPin(input.value).finally(() => { button.disabled = false; });
    if (screen !== dlg) return;
    if (ok) return open();
    haptic('medium');
    input.value = '';
    input.focus();
    error.textContent = wait ? t('lock.bekleyin', { p0: Math.ceil(wait / 1000) }) : t('lock.yanlis');
  });
  dlg.querySelector('[data-forgot]')!.addEventListener('click', async () => {
    if (!(await ask(t('lock.unuttum_aciklama'), { danger: true }))) return;
    await leave();
  });
  dlg.querySelector('[data-body]')?.addEventListener('click', () => void askBody());
  document.body.append(dlg);
  onTop();
  void askBody();
}

let asking = false;
/** Only with the app in front: locked on the way out, it asks when it is back. */
async function askBody() {
  const dlg = screen;
  if (!dlg || asking || !read()?.bio || document.visibilityState !== 'visible') return;
  asking = true;
  const ok = await checkBody().finally(() => { asking = false; });
  if (ok && screen === dlg) {
    write({ ...read()!, wrong: 0, until: 0 });
    open();
  }
}
function onTop() {
  if (!screen) return;
  if (screen.open) screen.close();
  screen.showModal();
  screen.querySelector('input')?.focus();
}
function open() {
  const dlg = screen;
  screen = null;
  dlg?.remove();
  document.documentElement.classList.remove('locked');
  seen();
}

/** Called once, before anything of the account is drawn. `signOut` ends the session for a forgotten PIN. */
export function startLock(signOut: () => Promise<void>) {
  leave = signOut;
  coverRecents();
  let used = Date.now();
  const lock = read();
  if (lock && mustLock(lock.after, Number(localStorage.getItem(SEEN)))) lockNow();
  // Before the page's own shortcuts. Typing the PIN is not theirs either.
  for (const type of ['keydown', 'keyup', 'keypress'] as const) {
    window.addEventListener(type, (e) => {
      if (screen) e.stopImmediatePropagation();
      else used = Date.now();
    }, true);
  }
  window.addEventListener('pointerdown', () => { used = Date.now(); }, true);
  // A dialog that opens later would come in front.
  new MutationObserver((changes) => {
    if (screen && changes.some((c) => c.target instanceof HTMLDialogElement && c.target !== screen && c.target.open)) onTop();
  }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['open'] });
  document.addEventListener('visibilitychange', () => {
    const now = read();
    if (!now) return;
    if (document.visibilityState === 'hidden') {
      if (now.after === 0) lockNow();
      else seen();
    } else if (screen) void askBody();
    else if (mustLock(now.after, Number(localStorage.getItem(SEEN)))) lockNow();
  });
  setInterval(() => {
    const now = read();
    if (!now || screen || document.visibilityState !== 'visible') return;
    if (now.after && Date.now() - used > now.after * 60_000) lockNow();
    else seen();
  }, 15_000);
  // The app's other windows and tabs open and close together.
  window.addEventListener('storage', (e) => {
    if (e.key === KEY && !e.newValue) { if (screen) open(); }
    else if (e.key === SEEN && screen && read()?.after && e.newValue && !mustLock(read()!.after, Number(e.newValue))) {
      used = Date.now();
      open();
    }
  });
}

/** Signing out takes the lock along: there is nothing left to hide, and the next account sets its own. */
export function forgetLock() {
  if (screen) open();
  localStorage.removeItem(KEY);
  localStorage.removeItem(SEEN);
  coverRecents();
}

export const afterLabel = (m: number) => (m === 0 ? t('lock.hemen') : m < 60 ? t('tasks.dk', { p0: m }) : t('tasks.sa', { p0: m / 60 }));

export function openLockSettings() {
  const lock = read();
  const pin = (name: string, label: string) => `<label class="field full">${esc(label)} <input name="${name}" type="password" inputmode="numeric" maxlength="12" autocomplete="off"></label>`;
  const dlg = formDialog({
    title: t('lock.baslik'),
    body: `<p class="hint">${esc(t('lock.aciklama'))}</p><div class="form-grid">
      ${lock ? pin('old', t('lock.simdiki')) : ''}
      ${pin('pin', lock ? t('lock.yeni_istege_bagli') : t('lock.yeni'))}${pin('again', t('lock.tekrar'))}
      <label class="field full">${esc(t('lock.ne_zaman'))} <select name="after">${LOCK_AFTER.map((m) => `<option value="${m}" ${m === (lock?.after ?? 5) ? 'selected' : ''}>${esc(afterLabel(m))}</option>`).join('')}</select></label>
      <label class="check-row field full hidden" data-bio><input type="checkbox" name="bio" ${lock?.bio ? 'checked' : ''}> ${esc(t('lock.parmak_izi'))}</label>
      </div><p class="error" role="alert"></p>`,
    extraButtons: lock ? `<button type="button" class="btn danger" data-off>${esc(t('lock.kapat'))}</button>` : '',
    onSubmit: (form) => {
      void change(form);
      return false;
    },
  });
  void canUseBody().then((ok) => dlg.querySelector('[data-bio]')!.classList.toggle('hidden', !ok));
  const say = (text: string) => { dlg.querySelector('.error')!.textContent = text; };
  /** The PIN in use has to be known to change anything. */
  async function known(form: HTMLFormElement) {
    if (!lock) return true;
    const { ok, wait } = await tryPin(val(form, 'old'));
    if (!ok) say(wait ? t('lock.bekleyin', { p0: Math.ceil(wait / 1000) }) : t('lock.yanlis'));
    return ok;
  }
  async function change(form: HTMLFormElement) {
    const next = val(form, 'pin'), after = Number(val(form, 'after'));
    if (!lock || next) {
      if (!validPin(next)) return say(t('lock.pin_kurali'));
      if (next !== val(form, 'again')) return say(t('lock.ayni_degil'));
    }
    if (!(await known(form)) || !dlg.open) return;
    let bio = !form.querySelector('[data-bio]')!.classList.contains('hidden') && (form.elements.namedItem('bio') as HTMLInputElement).checked;
    // Tried once before it is relied on.
    if (bio && !lock?.bio) bio = await checkBody();
    if (next) {
      const salt = hex(crypto.getRandomValues(new Uint8Array(16)));
      write({ salt, hash: await hashOf(next, salt), after, bio });
    } else write({ ...read()!, after, bio });
    coverRecents();
    seen();
    dlg.close();
    toast(t('lock.acildi'));
  }
  dlg.querySelector('[data-off]')?.addEventListener('click', () => background((async () => {
    if (!(await known(dlg.querySelector('form')!))) return;
    forgetLock();
    dlg.close();
    toast(t('lock.kapandi'));
  })()));
}
