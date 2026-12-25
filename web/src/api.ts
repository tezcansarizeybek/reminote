// Calls to Reminote's own server. Every request carries the Firebase ID token, which the
// server verifies; the data itself is sealed in the browser before it leaves.

import { getAuth } from 'firebase/auth';
import { apiFetch, isNative } from './native';
import { isTauri } from './tauri';

export class ApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

export async function idToken(refresh = false): Promise<string> {
  const user = getAuth().currentUser;
  if (!user) throw new ApiError(401, 'signed-out');
  return user.getIdToken(refresh);
}

export async function api<T = any>(method: string, path: string, body?: unknown, timeout = 30_000): Promise<T> {
  const send = async (refresh: boolean) =>
    apiFetch(path, {
      method,
      headers: {
        Authorization: `Bearer ${await idToken(refresh)}`,
        ...(body === undefined ? {} : { 'Content-Type': 'application/json' }),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(timeout),
    });
  let res = await send(false);
  if (res.status === 401) res = await send(true);
  const text = await res.text();
  let data: any = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    // Not JSON: an error page from a proxy.
  }
  if (!res.ok) throw new ApiError(res.status, data?.error ?? `HTTP ${res.status}`);
  return data as T;
}

let live = 0;
let pollNow = () => {};

/** While something is open that others may be changing too, the apps that ask for news ask every few seconds. */
export function liveUpdates(): () => void {
  live++;
  pollNow();
  let on = true;
  return () => {
    if (on) live--;
    on = false;
  };
}

/**
 * Tells `onEvent` when the server has news ('records' or 'spaces'). The browser keeps an
 * event stream open; the phone and Tauri apps ask every 20 seconds while in front, and the
 * desktop goes on more slowly from the tray, so reminders set elsewhere still arrive.
 */
export function listen(onEvent: (event: 'records' | 'spaces') => void): () => void {
  let stopped = false;
  let source: EventSource | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let wait = 2_000;
  let asked = 0;

  const poll = () => {
    if (stopped) return;
    clearTimeout(timer);
    const front = document.visibilityState === 'visible';
    if (front || isTauri) {
      onEvent('records');
      if (Date.now() - asked >= 19_000) {
        asked = Date.now();
        onEvent('spaces');
      }
    }
    timer = setTimeout(poll, !front ? 60_000 : live ? 3_000 : 20_000);
  };

  const connect = async () => {
    if (stopped) return;
    try {
      const { ticket } = await api<{ ticket: string }>('POST', '/api/events/ticket');
      if (stopped) return;
      source = new EventSource(`/api/events?t=${encodeURIComponent(ticket)}`);
      source.addEventListener('hello', () => {
        // Anything missed while disconnected is fetched now.
        wait = 2_000;
        onEvent('records');
        onEvent('spaces');
      });
      source.addEventListener('records', () => onEvent('records'));
      source.addEventListener('spaces', () => onEvent('spaces'));
      source.onerror = () => {
        // Tickets work once, so reconnect with a fresh one rather than letting it retry.
        source?.close();
        source = null;
        retry();
      };
    } catch {
      retry();
    }
  };
  const retry = () => {
    if (stopped) return;
    clearTimeout(timer);
    timer = setTimeout(connect, wait);
    wait = Math.min(wait * 2, 60_000);
  };
  const wake = () => {
    if (document.visibilityState !== 'visible') return;
    if (isNative() || isTauri) {
      onEvent('records');
      onEvent('spaces');
    } else if (!source) {
      wait = 2_000;
      retry();
    }
  };

  if (isNative() || isTauri) {
    pollNow = poll;
    poll();
  } else void connect();
  document.addEventListener('visibilitychange', wake);
  window.addEventListener('online', wake);
  return () => {
    stopped = true;
    if (pollNow === poll) pollNow = () => {};
    clearTimeout(timer);
    source?.close();
    document.removeEventListener('visibilitychange', wake);
    window.removeEventListener('online', wake);
  };
}
