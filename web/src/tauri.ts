// Keep the desktop contract synchronous at startup, including the two auxiliary windows.
import type { Desktop } from './desktop';

type Shell = {
  core: { invoke<T>(name: string, args?: Record<string, unknown>): Promise<T> };
  event: { listen<T>(event: string, handler: (event: {payload: T}) => void): Promise<() => void> };
  window: { getCurrentWindow(): { label: string; startDragging(): Promise<void> } };
};
const shell = (globalThis as { __TAURI__?: Shell }).__TAURI__;
export const isTauri = !!shell;

export async function desktopFetch(path: string, init: RequestInit): Promise<Response> {
  init.signal?.throwIfAborted();
  const result = await shell!.core.invoke<{status: number; body: string; contentType: string}>('api_request', {
    path, method: init.method ?? 'GET', headers: Object.fromEntries(new Headers(init.headers)), body: init.body ?? null,
  });
  init.signal?.throwIfAborted();
  return new Response(result.status === 204 ? null : result.body, {
    status: result.status, headers: { 'Content-Type': result.contentType },
  });
}

function adapt(tauri: Shell): Desktop {
  const invoke = tauri.core.invoke;
  const current = tauri.window.getCurrentWindow();
  const kind = current.label as Desktop['kind'];
  const action = <T>(op: string, arg?: unknown) => invoke<T>('desktop', { op, arg: arg ?? null });
  const file = <T>(op: string, ...args: unknown[]) => invoke<T>('files', { op, args }).catch((e) => { throw new Error(String(e)); });
  const on = <T>(name: string, cb: (value: T) => void) => {
    const off = tauri.event.listen<T>(name, ({ payload }) => cb(payload));
    return () => { void off.then((stop) => stop()); };
  };
  on<string>('navigate', (hash) => { if (hash.startsWith('#/')) location.hash = hash; });
  document.addEventListener('mousedown', (e) => {
    if (e.button === 0 && e.target instanceof Element && e.target.closest('.mini-bar') && !e.target.closest('button')) {
      void current.startDragging();
    }
  });
  return {
    kind, platform: /Windows/.test(navigator.userAgent) ? 'win32' : /Macintosh/.test(navigator.userAgent) ? 'darwin' : 'linux',
    stats: () => invoke('stats'), clips: (op) => invoke('clips', { op }),
    show: (hash) => action('show', hash), quick: () => action('quick'), today: (open) => action('today', open),
    hide: () => action('hide'), pin: (pinned) => action('pin', pinned), pinned: () => action('pinned'),
    keys: () => action('keys'), version: () => action('version'), openExternal: (url) => action('external', url),
    setFocusStatus: (text) => action('focus', text), onQuick: (cb) => on('quick-note', cb),
    pendingFiles: () => file('pending'), onOpenFiles: (cb) => on('open-files', cb),
    files: {
      roots: () => file('roots'), openFolder: () => file('folder'), openFiles: () => file('open'),
      saveAs: (suggested, text) => file('saveAs', suggested, text), closeFolder: (root) => file('close', root),
      list: (dir) => file('list', dir), all: () => file('all'), read: (path) => file('read', path),
      write: (path, text, opts) => file('write', path, text, opts), create: (dir, name, folder) => file('create', dir, name, folder),
      rename: (from, name) => file('rename', from, name), trash: (path) => file('trash', path), reveal: (path) => file('reveal', path),
      watch: () => file('watch'), onChanged: (cb) => on('files-changed', cb),
      // Native drop events carry the real paths directly to Rust.
      grantDropped: async () => null,
    },
  };
}
if (shell) Object.assign(globalThis, { reminoteDesktop: adapt(shell) });
