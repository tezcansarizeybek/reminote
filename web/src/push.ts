// Phone notifications sent by the server (FCM), and asking the server to send them.
// What the server sends is general ("you were given a task in <space>"): card titles
// are sealed and never reach it.

import { api } from './api';
import { locale } from './i18n';
import { isNative } from './native';

const TOKEN_KEY = 'remi.push.token';

export function notifyAssigned(space: unknown, uids: string[]) {
  if (typeof space !== 'string' || !space || !uids.length) return;
  void api('POST', '/api/notify', { space, uids, kind: 'assigned' }).catch(() => {
    // Offline or not allowed: the app still shows the card when they open it.
  });
}

let started = false;

/** Registers this phone for pushes; asks for permission the first time. */
export async function startPush() {
  if (!isNative() || started) return;
  started = true;
  try {
    const { PushNotifications } = await import('@capacitor/push-notifications');
    await PushNotifications.createChannel({ id: 'assignments', name: 'Görev atamaları', importance: 4, visibility: 1 }).catch(() => {});
    await PushNotifications.addListener('registration', ({ value }) => {
      localStorage.setItem(TOKEN_KEY, value);
      void api('PUT', '/api/push/token', { token: value, locale: locale() }).catch((e) => console.warn('Push token', e));
    });
    await PushNotifications.addListener('registrationError', (e) => console.warn('Push registration', e.error));
    await PushNotifications.addListener('pushNotificationActionPerformed', (e) => {
      const href = e.notification.data?.href;
      if (typeof href === 'string' && href.startsWith('#/')) location.hash = href;
    });
    let { receive } = await PushNotifications.checkPermissions();
    if (receive === 'prompt' || receive === 'prompt-with-rationale') receive = (await PushNotifications.requestPermissions()).receive;
    if (receive === 'granted') await PushNotifications.register();
  } catch (e) {
    console.warn('Push', e);
  }
}

/** Before signing out: this phone stops getting the account's pushes. */
export async function stopPush() {
  const token = localStorage.getItem(TOKEN_KEY);
  localStorage.removeItem(TOKEN_KEY);
  if (!isNative()) return;
  if (token) await api('DELETE', '/api/push/token', { token }, 4000).catch(() => {});
  const { PushNotifications } = await import('@capacitor/push-notifications');
  await PushNotifications.unregister().catch(() => {});
  await PushNotifications.removeAllListeners().catch(() => {});
  started = false;
}
