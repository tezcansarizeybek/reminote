// What the desktop app adds to the page: window.reminoteDesktop. Nothing else of Node reaches the page.
import { contextBridge, ipcRenderer, webUtils } from 'electron';

const call = (channel: string, ...args: unknown[]) => ipcRenderer.invoke(channel, ...args);
const on = (channel: string, cb: (...args: any[]) => void) => {
  const fn = (_e: unknown, ...args: any[]) => cb(...args);
  ipcRenderer.on(channel, fn);
  return () => void ipcRenderer.removeListener(channel, fn);
};
const kind = new URLSearchParams(location.search).get('window') ?? 'main';

contextBridge.exposeInMainWorld('reminoteDesktop', {
  kind,
  stats: () => call('tools:stats'),
  screenImage: () => call('tools:screen'),
  clips: (action: string) => call('tools:clips', action),
  show: (hash?: string) => call('desktop:show', hash),
  quick: () => call('desktop:quick'),
  today: (open?: boolean) => call('desktop:today', open),
  hide: () => call('desktop:hide'),
  pin: (pinned: boolean) => call('desktop:pin', pinned),
  pinned: () => call('desktop:pinned'),
  keys: () => call('desktop:keys'),
  version: () => call('desktop:version'),
  platform: process.platform,
  openExternal: (url: string) => call('desktop:open-external', url),
  setFocusStatus: (text: string | null) => call('desktop:focus-status', text),
  onQuick: (cb: () => void) => on('desktop:quick', cb),
  pendingFiles: () => call('desktop:pending-files'),
  onOpenFiles: (cb: (list: string[]) => void) => on('desktop:open-files', cb),
  files: {
    roots: () => call('files:roots'),
    openFolder: () => call('files:open-folder'),
    openFiles: () => call('files:open-files'),
    saveAs: (suggested: string, text: string) => call('files:save-as', suggested, text),
    closeFolder: (root: string) => call('files:close-folder', root),
    list: (dir: string) => call('files:list', dir),
    all: () => call('files:all'),
    read: (file: string) => call('files:read', file),
    write: (file: string, text: string, opts?: { bom?: boolean; eol?: string }) => call('files:write', file, text, opts),
    create: (dir: string, name: string, folder: boolean) => call('files:create', dir, name, folder),
    rename: (from: string, name: string) => call('files:rename', from, name),
    trash: (file: string) => call('files:trash', file),
    reveal: (file: string) => call('files:reveal', file),
    watch: () => call('files:watch'),
    onChanged: (cb: (list: string[]) => void) => on('files:changed', cb),
    /** A file dropped on the page from Explorer: lets the editor open it, returns its path. */
    grantDropped: async (file: File) => {
      const full = webUtils.getPathForFile(file);
      if (!full) return null;
      await call('files:grant', full);
      return full;
    },
  },
});
