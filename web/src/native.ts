// What changes when the web app runs inside the phone app (Capacitor): calls to
// our /api go to the server natively, Google sign-in uses the phone's account
// picker, reminders become system notifications that fire while the app is
// closed, and the back button behaves like a phone back button.

import { Capacitor, CapacitorHttp } from '@capacitor/core';
import { desktopFetch, isTauri } from './tauri';
import { requestClose } from './ui';

export const isNative = () => Capacitor.isNativePlatform();

/** The deployed site (VITE_SITE_URL); the phone app's own pages are served from https://localhost. */
export const SITE = String(import.meta.env.VITE_SITE_URL ?? '').replace(/\/$/, '');
const SERVER = SITE;

/** fetch() for our /api routes, through the native HTTP stack on the phone (no CORS there). */
export async function apiFetch(path: string, init: RequestInit = {}): Promise<Response> {
  if (isTauri && path !== '/recipe-index.json') return desktopFetch(path, init);
  if (!isNative()) return fetch(path, init);
  const headers: Record<string, string> = {};
  new Headers(init.headers).forEach((v, k) => (headers[k] = v));
  const res = await CapacitorHttp.request({
    url: `${SERVER}${path}`,
    method: init.method ?? 'GET',
    headers,
    data: typeof init.body === 'string' ? init.body : undefined,
    responseType: 'text',
    connectTimeout: 15_000,
    readTimeout: 60_000,
  });
  const body = typeof res.data === 'string' ? res.data : JSON.stringify(res.data ?? '');
  return new Response(res.status === 204 ? null : body, { status: res.status, headers: res.headers });
}

/** Google sign-in on the phone: the native account picker, then its ID token in the web SDK. */
export async function nativeGoogleIdToken(): Promise<string | null> {
  const { FirebaseAuthentication } = await import('@capacitor-firebase/authentication');
  const result = await FirebaseAuthentication.signInWithGoogle({ skipNativeAuth: true });
  return result.credential?.idToken ?? null;
}

export async function nativeSignOut() {
  if (!isNative()) return;
  const { FirebaseAuthentication } = await import('@capacitor-firebase/authentication');
  await FirebaseAuthentication.signOut().catch(() => {});
}

/** `snooze`: the choices offered under the notification. */
export type NativeReminder = { key: string; at: number; title: string; body: string; href: string; snooze: { id: string; title: string }[] };
let snoozed: ((key: string, choice: string) => void) | null = null;
/** Called with a reminder's key when it is put off from its notification. */
export const onNativeSnooze = (handler: typeof snoozed) => { snoozed = handler; };

/** A stable positive 31-bit id for a reminder key. */
const idOf = (key: string) => {
  let h = 0;
  for (let i = 0; i < key.length; i++) h = (Math.imul(31, h) + key.charCodeAt(i)) | 0;
  return Math.abs(h) || 1;
};

let listening = false;

/** Without the right to exact alarms the plugin would open the system settings at every new reminder. */
export async function exactAlarms(): Promise<boolean> {
  const { LocalNotifications } = await import('@capacitor/local-notifications');
  return LocalNotifications.checkExactNotificationSetting().then((s) => s.exact_alarm === 'granted', () => false);
}

/** Makes the phone's scheduled notifications exactly these (future) reminders. */
export async function syncNativeReminders(items: NativeReminder[]) {
  const { LocalNotifications } = await import('@capacitor/local-notifications');
  if ((await LocalNotifications.checkPermissions()).display !== 'granted') return;
  if (!listening) {
    listening = true;
    await LocalNotifications.addListener('localNotificationActionPerformed', (e) => {
      const { href, key } = e.notification.extra ?? {};
      if (e.actionId !== 'tap' && typeof key === 'string') return snoozed?.(key, e.actionId);
      if (typeof href === 'string') location.hash = href;
    });
  }
  const now = Date.now();
  // Android keeps a limited number of alarms (500 an app): the nearest ones go first.
  const wanted = items.filter((i) => i.at > now).sort((a, b) => a.at - b.at).slice(0, 150);
  const ids = new Set(wanted.map((w) => idOf(w.key)));
  const pending = (await LocalNotifications.getPending()).notifications;
  // The focus timer schedules its own phone alarm; leave it alone.
  const stale = pending.filter((p) => !ids.has(p.id) && !p.extra?.focus);
  if (stale.length) await LocalNotifications.cancel({ notifications: stale.map((p) => ({ id: p.id })) });
  // One with a new title is scheduled again, which replaces it.
  const have = new Map(pending.filter((p) => p.extra?.key).map((p) => [p.id, `${p.title}\n${p.body}`]));
  const fresh = wanted.filter((w) => have.get(idOf(w.key)) !== `${w.title}\n${w.body}`);
  if (!fresh.length) return;
  const typeOf = (w: NativeReminder) => w.snooze.map((s) => s.id).join('-');
  await LocalNotifications.registerActionTypes({ types: [...new Map(fresh.map((w) => [typeOf(w), w.snooze]))].map(([id, actions]) => ({ id, actions })) });
  const isExactNotification = await exactAlarms();
  await LocalNotifications.schedule({
    notifications: fresh.map((w) => ({
      isExactNotification,
      id: idOf(w.key),
      title: w.title,
      body: w.body,
      schedule: { at: new Date(w.at), allowWhileIdle: true },
      actionTypeId: typeOf(w),
      extra: { href: w.href, key: w.key },
      smallIcon: 'ic_stat_reminote',
    })),
  });
}

export async function nativeNotificationState(): Promise<'granted' | 'denied' | 'prompt'> {
  const { LocalNotifications } = await import('@capacitor/local-notifications');
  const { display } = await LocalNotifications.checkPermissions();
  return display === 'granted' ? 'granted' : display === 'denied' ? 'denied' : 'prompt';
}

export async function requestNativeNotifications() {
  const { LocalNotifications } = await import('@capacitor/local-notifications');
  const { display } = await LocalNotifications.requestPermissions();
  return display === 'granted';
}

/** Phone back button: close the open dialog or menu, else go back, else leave the app. */
export async function installNativeShell() {
  if (!isNative()) return;
  document.documentElement.classList.add('native');
  const { App } = await import('@capacitor/app');
  await App.addListener('backButton', () => {
    const dialogs = [...document.querySelectorAll<HTMLDialogElement>('dialog[open]')];
    if (dialogs.length) return requestClose(dialogs.at(-1)!);
    const menu = document.querySelector('.record-menu');
    if (menu) return void document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    if (location.hash && location.hash !== '#/' && location.hash !== '#') history.back();
    else void App.exitApp();
  });
  await App.addListener('appUrlOpen', ({ url }) => gotLink(url));
  gotLink((await App.getLaunchUrl())?.url);
  // Status bar icons follow the theme (light icons on a dark page and back).
  const { StatusBar, Style } = await import('@capacitor/status-bar');
  const scheme = matchMedia('(prefers-color-scheme: dark)');
  const paint = () => void StatusBar.setStyle({ style: scheme.matches ? Style.Dark : Style.Light }).catch(() => {});
  paint();
  scheme.addEventListener('change', paint);
  // With the keyboard up the bottom bar and the add button step aside.
  const { Keyboard } = await import('@capacitor/keyboard');
  await Keyboard.addListener('keyboardWillShow', () => document.documentElement.classList.add('kb'));
  await Keyboard.addListener('keyboardWillHide', () => document.documentElement.classList.remove('kb'));
}

let linkHandler: ((url: string) => void) | null = null;
const earlyLinks: string[] = [];

/** Calls `handler` for reminote:// links the app is opened with (widgets, notifications). */
export function onAppLink(handler: (url: string) => void) {
  linkHandler = handler;
  earlyLinks.splice(0).forEach(handler);
}
const gotLink = (url: string | undefined) => {
  if (!url?.startsWith('reminote://')) return;
  if (linkHandler) linkHandler(url);
  else earlyLinks.push(url);
};

/** A light tap on the phone (ticking off, deleting). Nothing on the web. */
export function haptic(kind: 'light' | 'medium' = 'light') {
  if (!isNative()) return;
  void import('@capacitor/haptics').then(({ Haptics, ImpactStyle }) =>
    Haptics.impact({ style: kind === 'medium' ? ImpactStyle.Medium : ImpactStyle.Light })).catch(() => {});
}
