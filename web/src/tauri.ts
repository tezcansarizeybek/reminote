// Keep the desktop contract synchronous at startup, including the two auxiliary windows.
import type { Desktop, DesktopItem, ShelfItem } from './desktop';

type Shell = {
  core: { invoke<T>(name: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }): Promise<T> };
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

/**
 * Google sign-in, or read access to `scopes`, through the system browser: Google turns embedded
 * windows away. The answer comes from desktop-signin.html on the site.
 */
export const browserGoogle = (scopes: string[] = []) =>
  shell!.core.invoke<{ id_token?: string; access_token?: string }>('google', { scopes });

/** The plugin's own stand-in passes web icon paths on, which some systems refuse. */
class ShellNotification {
  static get permission() { return granted; }
  static async requestPermission() {
    const answer = await shell!.core.invoke<string>('plugin:notification|request_permission');
    return (granted = answer.startsWith('prompt') ? 'default' : answer as NotificationPermission);
  }
  onclick: (() => void) | null = null;
  constructor(title: string, options: { body?: string } = {}) {
    void shell!.core.invoke('plugin:notification|notify', { options: { title, body: options.body } })
      .catch((e) => console.warn('Notification failed', e));
  }
  close() {}
}
let granted: NotificationPermission = 'default';

function adapt(tauri: Shell): Desktop {
  const invoke = tauri.core.invoke;
  const current = tauri.window.getCurrentWindow();
  const widget = current.label.startsWith('widget-') ? current.label.slice(7) : undefined;
  const kind = widget ? 'widget' : current.label as Desktop['kind'];
  const action = <T>(op: string, arg?: unknown) => invoke<T>('desktop', { op, arg: arg ?? null });
  const file = <T>(op: string, ...args: unknown[]) => invoke<T>('files', { op, args }).catch((e) => { throw new Error(String(e)); });
  const on = <T>(name: string, cb: (value: T) => void) => {
    const off = tauri.event.listen<T>(name, ({ payload }) => cb(payload));
    return () => { void off.then((stop) => stop()); };
  };
  const go = (hash: string | null) => { if (hash?.startsWith('#/')) location.hash = hash; };
  // Tauri hands every window's events to a plain listener, so the small windows must not have one.
  if (kind === 'main') {
    void tauri.event.listen<string>('navigate', ({ payload }) => go(payload)).then(() => action<string | null>('ready')).then(go);
  }
  // The browser's own reload keys, which the web view leaves out.
  window.addEventListener('keydown', (e) => {
    if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'r')) {
      e.preventDefault();
      location.reload();
    }
  });
  document.addEventListener('mousedown', (e) => {
    if (e.button === 0 && e.target instanceof Element && e.target.closest('.mini-bar, .island-tools > header, .shelf > header, .widget.alone:not(.fixed)') && !e.target.closest('button, a, input, textarea, select, label, [role=button], [data-scroll-x], dialog')) {
      void current.startDragging();
    }
  });
  const platform = /Windows/.test(navigator.userAgent) ? 'win32' : /Macintosh/.test(navigator.userAgent) ? 'darwin' : 'linux';
  return {
    kind, widget, platform, openShelf: () => action('shelf'), ...(kind === 'main' ? { openNative: (which: string) => action<void>('native', which).catch((e) => { throw new Error(String(e)); }) } : {}), startSnip: () => action('snip'),
    openAssistant: (which) => action(which), ...(kind !== 'assistant' ? {} : { clipboardText: () => action<string>('clipboard') }),
    ...(kind !== 'main' ? {} : platform === 'win32'
      ? { aimece: (rect, start = false) => invoke<{ state: 'open' | 'starting' | 'closed' | 'busy'; used: boolean }>('desktop', { op: 'aimece', arg: { rect, start } }).catch((e) => { throw new Error(String(e)); }) }
      : { openAimece: () => action<void>('aimece').catch((e) => { throw new Error(String(e)); }) }) satisfies Partial<Desktop>,
    // The shell stores this for the AImece sidecar; null removes it (sign-out).
    aimeceSession: (session) => action('aimece-session', session),
    stats: () => invoke('stats'),
    ...(kind !== 'main' && widget !== 'desktopfiles' ? {} : {
      desktopFiles: () => invoke<DesktopItem[]>('desktop_files', { path: null }),
      openDesktopFile: (item: DesktopItem) => invoke<void>('desktop_files', { path: item.path }).catch((e) => { throw new Error(String(e)); }),
    }),
    show: (hash) => action('show', hash), quick: () => action('quick'), today: (open) => action('today', open),
    hide: () => action('hide'), pin: (pinned) => action('pin', pinned), pinned: () => action('pinned'),
    widgets: {
      list: () => action('widgets'), set: (id, open, size) => action('widget', { id, open, size }),
      close: () => action('widget-close'),
      arrangement: () => action('arrangement'), arrange: (to) => action('arrange', to), grid: (on) => action('grid', on),
      onChanged: (cb) => (kind === 'main' ? on('widgets', cb) : () => {}),
    },
    keys: () => action('keys'), version: () => action('version'), openExternal: (url) => action('external', url),
    setFocusStatus: (text) => action('focus', text), onQuick: (cb) => on('quick-note', cb),
    ...(kind !== 'island' ? {} : { island: {
      keys: () => action<number>('island', { op: 'state' }), tell: (op: string, text?: string) => action<void>('island', { op, text }),
      read: (n: number) => invoke<ArrayBuffer>('island_read', { n }),
      save: async (n: number, name: string, contents: Blob) => invoke<string>('island_save', new Uint8Array(await contents.arrayBuffer()), { headers: { file: String(n), name: encodeURIComponent(name) } }),
      copyPicture: (image: ImageData) => invoke<void>('island_picture', new Uint8Array(image.data.buffer), { headers: { width: String(image.width), height: String(image.height) } }),
      setup: (install: boolean) => invoke<{ ready: boolean; megabytes: number | null }>('island_setup', { install }).catch((e) => { throw new Error(String(e)); }),
      media: (n: number, job: unknown, suffix: string) => invoke<string[]>('island_media', { n, job, suffix }).catch((e) => { throw new Error(String(e)); }),
      look: (n: number, what: string, at?: number) => invoke<ArrayBuffer>('island_look', { n, what, at: at ?? null }).catch((e) => { throw new Error(String(e)); }),
      unpack: (n: number) => invoke<string>('island_unpack', { n }).catch((e) => { throw new Error(String(e)); }),
      printers: () => invoke<{ page: boolean; office: boolean }>('island_printers'),
      print: (html: string) => invoke<ArrayBuffer>('island_print', new TextEncoder().encode(html)).catch((e) => { throw new Error(String(e)); }),
      office: (n: number) => invoke<ArrayBuffer>('island_office', { n }).catch((e) => { throw new Error(String(e)); }),
      onProgress: (cb: (n: number) => void) => void on('island-progress', cb),
      onDrag: (cb: (drag: { at?: [number, number] }) => void) => void on('island-drag', cb),
      onKeys: (cb: (keys: number) => void) => void on('island-keys', cb), onClosed: (cb: () => void) => void on('island-closed', cb),
    } }),
    ...(kind !== 'shelf' && kind !== 'snip' ? {} : { shelf: {
      list: () => invoke<{ on: boolean; items: ShelfItem[] }>('shelf', { op: 'list', arg: null }), mode: () => invoke<string | null>('shelf', { op: 'mode', arg: null }),
      tell: (op: string, arg?: unknown) => invoke<void>('shelf', { op, arg: arg ?? null }),
      picture: (id: number) => invoke<ArrayBuffer>('shelf_picture', { id }), screen: () => invoke<ArrayBuffer>('snip_screen'),
      copy: (image: ImageData, id?: number) => invoke<void>('shelf_copy', new Uint8Array(image.data.buffer), { headers: { width: String(image.width), height: String(image.height), ...(id ? { id: String(id) } : {}) } }),
      save: async (name: string, contents: Blob) => invoke<string>('shelf_save', new Uint8Array(await contents.arrayBuffer()), { headers: { name: encodeURIComponent(name) } }),
      onChange: (cb: () => void) => void on('shelf-changed', cb), onSnip: (cb: () => void) => void on('snip-start', cb),
    } }),
    pendingFiles: () => file('pending'), onOpenFiles: (cb) => on('open-files', cb),
    files: {
      roots: () => file('roots'), openFolder: () => file('folder'), openFiles: () => file('open'),
      saveBinary: async (suggested, data) => {
        const PIECE = 8 * 1024 * 1024;
        const encode = (piece: Blob) => new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result).split(',')[1] ?? '');
          reader.onerror = () => reject(reader.error);
          reader.readAsDataURL(piece);
        });
        const path = await file<string | null>('saveBinary', suggested, await encode(data.slice(0, PIECE)));
        for (let at = PIECE; path && at < data.size; at += PIECE) await file('appendBinary', await encode(data.slice(at, at + PIECE)));
        return path;
      },
      saveAs: (suggested, text) => file('saveAs', suggested, text), closeFolder: (root) => file('close', root),
      list: (dir) => file('list', dir), all: () => file('all'), read: (path) => file('read', path),
      bytes: (path) => invoke<ArrayBuffer>('file_read', { path }).catch((e) => { throw new Error(String(e)); }),
      writeBytes: async (path, contents, mtime) => invoke<number | null>('file_write', new Uint8Array(await contents.arrayBuffer()),
        { headers: { path: encodeURIComponent(path), ...(mtime === undefined ? {} : { mtime: String(mtime) }) } }).catch((e) => { throw new Error(String(e)); }),
      write: (path, text, opts) => file('write', path, text, opts), create: (dir, name, folder) => file('create', dir, name, folder),
      rename: (from, name) => file('rename', from, name), trash: (path) => file('trash', path), reveal: (path) => file('reveal', path),
      watch: () => file('watch'), onChanged: (cb) => on('files-changed', cb),
      grantDropped: (dropped) => file('dropped', dropped.name),
    },
  };
}
if (shell) {
  Object.assign(globalThis, { reminoteDesktop: adapt(shell), Notification: ShellNotification });
  void shell.core.invoke<boolean | null>('plugin:notification|is_permission_granted')
    .then((ok) => { granted = ok === null ? 'default' : ok ? 'granted' : 'denied'; }, () => {});
}
