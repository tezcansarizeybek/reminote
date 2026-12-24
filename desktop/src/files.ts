// Files on this computer, for the editor screen. The page may only touch folders and files the
// user picked (open-folder dialog, "Open with", drag and drop); every path is checked here.
import { app, BrowserWindow, dialog, shell } from 'electron';
import { existsSync, promises as fs, readFileSync, watch, writeFileSync, type FSWatcher } from 'node:fs';
import path from 'node:path';

type Handle = (channel: string, fn: (e: Electron.IpcMainInvokeEvent, ...args: any[]) => unknown) => void;
type Entry = { name: string; path: string; dir: boolean };

const MAX_BYTES = 8 * 1024 * 1024;
const SKIP = new Set(['node_modules', '.git', '.svn', '.hg', 'dist', 'build', '.next', '.cache', '__pycache__', '.venv', 'venv', 'bin', 'obj']);

let roots: string[] = [];
let singles = new Set<string>();
const grantsFile = () => path.join(app.getPath('userData'), 'folders.json');

const norm = (p: string) => path.resolve(p);
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
const inside = (p: string, root: string) => same(p, root) || p.toLowerCase().startsWith(root.toLowerCase().replace(/[\\/]+$/, '') + path.sep);

function allowed(p: unknown): string {
  if (typeof p !== 'string' || !p) throw new Error('Bad path');
  const full = norm(p);
  if (roots.some((r) => inside(full, r)) || [...singles].some((s) => same(s, full))) return full;
  throw new Error('This file is outside the folders you opened');
}

function persist() {
  try { writeFileSync(grantsFile(), JSON.stringify({ roots, singles: [...singles].slice(-50) })); } catch {}
}

/** Text or not: a NUL byte or many control characters in the first 8 KB means binary. */
function looksBinary(buf: Buffer) {
  const n = Math.min(buf.length, 8192);
  let odd = 0;
  for (let i = 0; i < n; i++) {
    const b = buf[i];
    if (b === 0) return true;
    if (b < 7 || (b > 13 && b < 32)) odd++;
  }
  return n > 0 && odd / n > 0.1;
}

function decode(buf: Buffer): { text: string; bom: boolean; eol: '\n' | '\r\n' } {
  const bom = buf[0] === 0xef && buf[1] === 0xbb && buf[2] === 0xbf;
  let text: string;
  if (buf[0] === 0xff && buf[1] === 0xfe) text = buf.subarray(2).toString('utf16le');
  else text = buf.subarray(bom ? 3 : 0).toString('utf8');
  const eol = /\r\n/.test(text.slice(0, 20000)) ? '\r\n' : '\n';
  return { text: text.replace(/\r\n/g, '\n'), bom, eol };
}

const watchers = new Map<string, FSWatcher>();

export const files = {
  load() {
    try {
      const saved = JSON.parse(readFileSync(grantsFile(), 'utf8'));
      roots = (saved.roots ?? []).filter((r: string) => existsSync(r));
      singles = new Set((saved.singles ?? []).filter((s: string) => existsSync(s)));
    } catch {}
  },

  grantFiles(list: string[]) {
    list.forEach((f) => singles.add(norm(f)));
    persist();
  },

  install(handle: Handle, main: () => BrowserWindow | null) {
    handle('files:roots', () => roots.map((r) => ({ name: path.basename(r) || r, path: r })));

    handle('files:open-folder', async (e) => {
      const win = BrowserWindow.fromWebContents(e.sender) ?? undefined;
      const res = await dialog.showOpenDialog(win!, { properties: ['openDirectory', 'createDirectory'] });
      if (res.canceled || !res.filePaths[0]) return null;
      const root = norm(res.filePaths[0]);
      if (!roots.some((r) => same(r, root))) roots.push(root);
      persist();
      return { name: path.basename(root) || root, path: root };
    });

    handle('files:open-files', async (e) => {
      const win = BrowserWindow.fromWebContents(e.sender) ?? undefined;
      const res = await dialog.showOpenDialog(win!, { properties: ['openFile', 'multiSelections'] });
      if (res.canceled) return [];
      files.grantFiles(res.filePaths);
      return res.filePaths.map(norm);
    });

    handle('files:grant', async (_e, file: string) => {
      if (typeof file !== 'string' || !existsSync(file)) throw new Error('Not found');
      const full = norm(file);
      if ((await fs.stat(full)).isDirectory()) { if (!roots.some((r) => same(r, full))) roots.push(full); persist(); return 'folder'; }
      files.grantFiles([full]);
      return 'file';
    });

    /** A new file's first save: the user picks where. */
    handle('files:save-as', async (e, suggested: string, text: string) => {
      const win = BrowserWindow.fromWebContents(e.sender) ?? undefined;
      const res = await dialog.showSaveDialog(win!, {
        defaultPath: path.join(roots[0] ?? app.getPath('documents'), path.basename(String(suggested || 'untitled.txt'))),
        filters: [{ name: 'Text', extensions: ['txt', 'md'] }, { name: '*', extensions: ['*'] }],
      });
      if (res.canceled || !res.filePath) return null;
      const full = norm(res.filePath);
      await fs.writeFile(full, String(text ?? ''), 'utf8');
      files.grantFiles([full]);
      return full;
    });

    handle('files:close-folder', (_e, root: string) => {
      roots = roots.filter((r) => !same(r, norm(root)));
      watchers.get(norm(root))?.close();
      watchers.delete(norm(root));
      persist();
    });

    handle('files:list', async (_e, dir: string) => {
      const full = allowed(dir);
      const items = await fs.readdir(full, { withFileTypes: true });
      const out: Entry[] = items
        .filter((d) => d.name !== '.' && d.name !== '..')
        .map((d) => ({ name: d.name, path: path.join(full, d.name), dir: d.isDirectory() }));
      return out.sort((a, b) => (a.dir === b.dir ? a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' }) : a.dir ? -1 : 1));
    });

    /** Every file under the opened folders (for Ctrl+P), skipping build and package folders. */
    handle('files:all', async () => {
      const out: string[] = [];
      const walk = async (dir: string, depth: number) => {
        if (out.length >= 20000 || depth > 12) return;
        let items: import('node:fs').Dirent[];
        try { items = await fs.readdir(dir, { withFileTypes: true }); } catch { return; }
        for (const d of items) {
          if (out.length >= 20000) return;
          if (d.isDirectory()) { if (!SKIP.has(d.name) && !d.name.startsWith('.')) await walk(path.join(dir, d.name), depth + 1); }
          else if (d.isFile()) out.push(path.join(dir, d.name));
        }
      };
      for (const r of roots) await walk(r, 0);
      return out;
    });

    handle('files:read', async (_e, file: string) => {
      const full = allowed(file);
      const stat = await fs.stat(full);
      if (stat.size > MAX_BYTES) return { tooBig: true, size: stat.size };
      const buf = await fs.readFile(full);
      if (looksBinary(buf)) return { binary: true, size: stat.size };
      return { ...decode(buf), mtime: stat.mtimeMs, size: stat.size };
    });

    handle('files:write', async (_e, file: string, text: string, opts: { bom?: boolean; eol?: string } = {}) => {
      const full = allowed(file);
      if (typeof text !== 'string') throw new Error('Bad text');
      const body = opts.eol === '\r\n' ? text.replace(/\n/g, '\r\n') : text;
      await fs.writeFile(full, (opts.bom ? '\ufeff' : '') + body, 'utf8');
      return (await fs.stat(full)).mtimeMs;
    });

    handle('files:create', async (_e, dir: string, name: string, folder: boolean) => {
      const parent = allowed(dir);
      if (typeof name !== 'string' || !name.trim() || /[<>:"|?*]/.test(name)) throw new Error('Bad name');
      const full = allowed(path.join(parent, name));
      if (existsSync(full)) throw new Error('Already exists');
      if (folder) await fs.mkdir(full, { recursive: true });
      else { await fs.mkdir(path.dirname(full), { recursive: true }); await fs.writeFile(full, ''); }
      return full;
    });

    handle('files:rename', async (_e, from: string, name: string) => {
      const full = allowed(from);
      if (typeof name !== 'string' || !name.trim() || /[<>:"|?*\\/]/.test(name)) throw new Error('Bad name');
      const to = allowed(path.join(path.dirname(full), name));
      if (existsSync(to) && !same(to, full)) throw new Error('Already exists');
      await fs.rename(full, to);
      return to;
    });

    /** Deleting goes to the Recycle Bin. */
    handle('files:trash', async (_e, file: string) => {
      const full = allowed(file);
      if (roots.some((r) => same(r, full))) throw new Error('Close the folder instead');
      await shell.trashItem(full);
    });

    handle('files:reveal', (_e, file: string) => shell.showItemInFolder(allowed(file)));

    /** Tells the page when something changes under an opened folder (debounced). */
    handle('files:watch', (e) => {
      const target = e.sender;
      for (const r of roots) {
        if (watchers.has(r)) continue;
        let timer: NodeJS.Timeout | null = null;
        const changed = new Set<string>();
        try {
          const w = watch(r, { recursive: true }, (_type, name) => {
            if (!name || name.split(/[\\/]/).some((p) => SKIP.has(p))) return;
            changed.add(path.join(r, name.toString()));
            if (timer) return;
            timer = setTimeout(() => {
              timer = null;
              const list = [...changed];
              changed.clear();
              const to = main();
              if (to && !to.isDestroyed()) to.webContents.send('files:changed', list);
              else if (!target.isDestroyed()) target.send('files:changed', list);
            }, 250);
          });
          watchers.set(r, w);
        } catch {}
      }
    });
  },
};
