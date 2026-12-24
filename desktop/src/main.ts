// Reminote on the desktop (Windows, macOS, Linux): the web app in a window, with an offline copy, a tray
// icon, a quick-add hotkey, a small "Today" window, system notifications and an editor for local files.
import { installTools } from './tools';
import { app, BrowserWindow, globalShortcut, ipcMain, Menu, nativeImage, net, protocol, screen, shell, Tray } from 'electron';
import { existsSync, promises as fs, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { files } from './files';

// The site comes from site.json, written next to package.json when the web app is copied in
// (npm run web). A development build may point elsewhere: REMINOTE_ORIGIN=http://localhost:5174.
const siteOrigin = () => {
  try { return String(JSON.parse(readFileSync(path.join(__dirname, '..', 'site.json'), 'utf8')).origin); } catch { return ''; }
};
const ORIGIN = (!app.isPackaged && process.env.REMINOTE_ORIGIN) || siteOrigin() || 'http://localhost:5173';
const HOST = new URL(ORIGIN).host;
const BOARD_KEY = 'Control+Alt+B';
const QUICK_KEY = 'Control+Alt+N';
const TODAY_KEY = 'Control+Alt+T';

const tr = app.getLocale().toLowerCase().startsWith('tr');
const L = tr
  ? { open: 'Reminote\'u aç', quick: 'Hızlı not', today: 'Bugün penceresi', autostart: 'Oturum açılınca başlat', quit: 'Çıkış', hidden: 'Reminote arka planda çalışmaya devam ediyor. Hatırlatıcılar gelmeye devam edecek.' }
  : { open: 'Open Reminote', quick: 'Quick note', today: 'Today window', autostart: 'Start at login', quit: 'Quit', hidden: 'Reminote keeps running in the background, so reminders still arrive.' };

// Settings (window places, choices)
type Settings = { main?: Electron.Rectangle & { max?: boolean }; today?: Electron.Rectangle; todayOpen?: boolean; todayPinned?: boolean; told?: boolean; autostartSet?: boolean };
const settingsFile = () => path.join(app.getPath('userData'), 'settings.json');
let settings: Settings = {};
const loadSettings = () => { try { settings = JSON.parse(readFileSync(settingsFile(), 'utf8')); } catch { settings = {}; } };
let saveTimer: NodeJS.Timeout | null = null;
const saveSettings = () => {
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = setTimeout(() => { try { writeFileSync(settingsFile(), JSON.stringify(settings)); } catch {} }, 300);
};
/** A saved place, if it still lies on a connected screen. */
const onScreen = (r?: Electron.Rectangle) =>
  r && screen.getAllDisplays().some(({ workArea: w }) => r.x < w.x + w.width - 40 && r.x + r.width > w.x + 40 && r.y >= w.y - 10 && r.y < w.y + w.height - 40) ? r : undefined;

// Serving the app: from the site when online, from the copy inside the app when not
const bundle = () => (app.isPackaged ? path.join(process.resourcesPath, 'web') : path.join(__dirname, '..', 'web'));
const TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.json': 'application/json',
  '.png': 'image/png', '.svg': 'image/svg+xml', '.ico': 'image/x-icon', '.webp': 'image/webp', '.woff2': 'font/woff2', '.wasm': 'application/wasm', '.txt': 'text/plain',
};

async function fromBundle(pathname: string): Promise<Response | null> {
  const root = bundle();
  const file = path.normalize(path.join(root, decodeURIComponent(pathname)));
  if (!file.startsWith(root + path.sep)) return null;
  try {
    const body = await fs.readFile(file);
    return new Response(body, { headers: { 'content-type': TYPES[path.extname(file).toLowerCase()] ?? 'application/octet-stream' } });
  } catch {
    return null;
  }
}

function installServing() {
  protocol.handle('https', async (request) => {
    const url = new URL(request.url);
    const pass = () => net.fetch(request, { bypassCustomProtocolHandlers: true });
    if (url.host !== HOST || request.method !== 'GET' || url.pathname.startsWith('/api/') || url.pathname.startsWith('/_auth/')) return pass();
    const page = !path.extname(url.pathname) || url.pathname.endsWith('.html');
    if (page) {
      // The page itself: the site's latest, else the copy in the app.
      try {
        const res = await net.fetch(request, { bypassCustomProtocolHandlers: true, signal: AbortSignal.timeout(4000) } as RequestInit & { bypassCustomProtocolHandlers: boolean });
        // Until the tools are deployed, keep the bundled UI while using the site's API.
        const needsTools = app.isPackaged && ['/', '/index.html'].includes(url.pathname);
        if (res.ok && (!needsTools || (await res.clone().text()).includes('name="reminote-wheel"'))) return res;
      } catch {}
      return (await fromBundle('/index.html')) ?? new Response('Offline', { status: 503 });
    }
    // Files with a content hash never change: the copy in the app is as good as the site's.
    if (url.pathname.startsWith('/assets/')) return (await fromBundle(url.pathname)) ?? pass();
    // Anything else (version.json, the recipe index, icons) can change: the site's first.
    try {
      const res = await net.fetch(request, { bypassCustomProtocolHandlers: true, signal: AbortSignal.timeout(4000) } as RequestInit & { bypassCustomProtocolHandlers: boolean });
      if (res.ok) return res;
    } catch {}
    return (await fromBundle(url.pathname)) ?? new Response('Offline', { status: 503 });
  });
}

// Windows
let main: BrowserWindow | null = null;
let quick: BrowserWindow | null = null;
let today: BrowserWindow | null = null;
let tray: Tray | null = null;
let quitting = false;

const icon = () => nativeImage.createFromPath(app.isPackaged ? path.join(process.resourcesPath, 'icon.png') : path.join(__dirname, '..', 'build', 'icon.png'));
const trayIcon = () => nativeImage.createFromPath(app.isPackaged ? path.join(process.resourcesPath, 'tray.png') : path.join(__dirname, '..', 'build', 'tray.png'));

const web = (extra: Partial<Electron.WebPreferences> = {}): Electron.WebPreferences => ({
  preload: path.join(__dirname, 'preload.js'),
  contextIsolation: true,
  sandbox: true,
  nodeIntegration: false,
  spellcheck: true,
  ...extra,
});

/** Links to other sites open in the browser; Google sign-in stays in a small window of ours. */
function guard(win: BrowserWindow) {
  win.webContents.setWindowOpenHandler(({ url }) => {
    const host = (() => { try { return new URL(url).host; } catch { return ''; } })();
    if (host === HOST || host.endsWith('.firebaseapp.com') || host === 'accounts.google.com') {
      return { action: 'allow', overrideBrowserWindowOptions: { width: 520, height: 680, autoHideMenuBar: true, webPreferences: { contextIsolation: true, sandbox: true } } };
    }
    if (/^https?:/.test(url)) void shell.openExternal(url);
    return { action: 'deny' };
  });
  win.webContents.on('will-navigate', (e, url) => {
    if (new URL(url).host !== HOST) {
      e.preventDefault();
      if (/^https?:/.test(url)) void shell.openExternal(url);
    }
  });
}

function createMain(hidden: boolean) {
  const place = onScreen(settings.main);
  main = new BrowserWindow({
    width: place?.width ?? 1280, height: place?.height ?? 840, x: place?.x, y: place?.y, minWidth: 420, minHeight: 480,
    show: false, autoHideMenuBar: true, backgroundColor: '#121513', icon: icon(), title: 'Reminote',
    // Reminders keep their timing while the window is hidden in the tray.
    webPreferences: web({ backgroundThrottling: false }),
  });
  guard(main);
  if (settings.main?.max) main.maximize();
  main.once('ready-to-show', () => { if (!hidden) main?.show(); });
  const remember = () => {
    if (!main || main.isMinimized()) return;
    settings.main = { ...(main.isMaximized() ? settings.main ?? main.getNormalBounds() : main.getBounds()), max: main.isMaximized() };
    saveSettings();
  };
  main.on('resize', remember);
  main.on('move', remember);
  main.on('close', (e) => {
    if (quitting) return;
    e.preventDefault();
    main?.hide();
    if (!settings.told) {
      settings.told = true;
      saveSettings();
      tray?.displayBalloon({ title: 'Reminote', content: L.hidden, iconType: 'info' });
    }
  });
  void main.loadURL(`${ORIGIN}/#/`);
}

function showMain(hash?: string) {
  if (!main) createMain(false);
  if (hash) void main!.webContents.executeJavaScript(`location.hash = ${JSON.stringify(hash)}`);
  if (main!.isMinimized()) main!.restore();
  main!.show();
  main!.focus();
}

function openQuick() {
  if (quick && !quick.isDestroyed()) {
    quick.show();
    quick.focus();
    quick.webContents.send('desktop:quick');
    return;
  }
  const { workArea: w } = screen.getDisplayNearestPoint(screen.getCursorScreenPoint());
  quick = new BrowserWindow({
    width: 620, height: 640, x: Math.round(w.x + (w.width - 620) / 2), y: Math.round(w.y + w.height * 0.12),
    frame: false, resizable: true, alwaysOnTop: true, skipTaskbar: true, show: false, backgroundColor: '#121513', icon: icon(),
    webPreferences: web(),
  });
  guard(quick);
  quick.once('ready-to-show', () => { quick?.show(); quick?.focus(); });
  quick.on('blur', () => { if (quick && !quick.webContents.isDevToolsOpened()) quick.hide(); });
  void quick.loadURL(`${ORIGIN}/?window=quick#/`);
}

function toggleToday(force?: boolean) {
  const open = force ?? !(today && !today.isDestroyed() && today.isVisible());
  settings.todayOpen = open;
  saveSettings();
  rebuildTray();
  if (!open) return today?.hide();
  if (today && !today.isDestroyed()) return today.show();
  const { workArea: w } = screen.getPrimaryDisplay();
  const place = onScreen(settings.today) ?? { width: 340, height: 480, x: w.x + w.width - 360, y: w.y + 20 };
  today = new BrowserWindow({
    ...place, minWidth: 260, minHeight: 220, frame: false, resizable: true, skipTaskbar: true, show: false,
    alwaysOnTop: settings.todayPinned ?? true, backgroundColor: '#121513', icon: icon(), title: 'Reminote',
    webPreferences: web(),
  });
  guard(today);
  today.once('ready-to-show', () => today?.showInactive());
  const remember = () => { if (today) { settings.today = today.getBounds(); saveSettings(); } };
  today.on('move', remember);
  today.on('resize', remember);
  today.on('close', (e) => { if (!quitting) { e.preventDefault(); toggleToday(false); } });
  void today.loadURL(`${ORIGIN}/?window=today#/agenda`);
}

// Tray, autostart (Windows and macOS; Linux desktops handle this themselves)
const canAutostart = app.isPackaged && process.platform !== 'linux';
const autostart = () => app.getLoginItemSettings({ args: ['--hidden'] }).openAtLogin;
const setAutostart = (on: boolean) => app.setLoginItemSettings({ openAtLogin: on, args: ['--hidden'] });

function rebuildTray() {
  if (!tray) return;
  tray.setContextMenu(Menu.buildFromTemplate([
    { label: L.open, click: () => showMain() },
    { label: tr ? 'Pano' : 'Dashboard', accelerator: BOARD_KEY, click: () => showMain('#/board') },
    { label: tr ? 'Dosya araçları' : 'File tools', click: () => showMain('#/tools/convert') },
    { label: L.quick, accelerator: QUICK_KEY, click: openQuick },
    { label: L.today, type: 'checkbox', accelerator: TODAY_KEY, checked: !!(today && !today.isDestroyed() && today.isVisible()), click: () => toggleToday() },
    { type: 'separator' },
    { label: L.autostart, type: 'checkbox', checked: canAutostart && autostart(), enabled: canAutostart, click: (item) => setAutostart(item.checked) },
    { type: 'separator' },
    { label: L.quit, click: () => { quitting = true; app.quit(); } },
  ]));
}

/** The running focus timer next to the tray icon: in the tooltip, and as text in the macOS menu bar. */
function setFocusStatus(text: string | null) {
  if (!tray) return;
  tray.setToolTip(text ? `Reminote · ${text}` : 'Reminote');
  if (process.platform === 'darwin') tray.setTitle(text ?? '', { fontType: 'monospacedDigit' });
}

function createTray() {
  tray = new Tray(trayIcon());
  tray.setToolTip('Reminote');
  tray.on('click', () => showMain());
  rebuildTray();
}

// Files given on the command line ("Open with Reminote")
const pendingFiles: string[] = [];
const fileArgs = (argv: string[]) => argv.slice(app.isPackaged ? 1 : 2).filter((a) => !a.startsWith('-') && existsSync(a) && a !== '.').map((a) => path.resolve(a));

function openFiles(list: string[]) {
  if (!list.length) return;
  files.grantFiles(list);
  showMain('#/files');
  if (main!.webContents.isLoading()) pendingFiles.push(...list);
  else main!.webContents.send('desktop:open-files', list);
}

// Messages from the pages (only from our own site)
function fromUs(e: Electron.IpcMainInvokeEvent | Electron.IpcMainEvent) {
  const url = e.senderFrame?.url ?? '';
  try { return new URL(url).host === HOST; } catch { return false; }
}
function handle(channel: string, fn: (e: Electron.IpcMainInvokeEvent, ...args: any[]) => unknown) {
  ipcMain.handle(channel, (e, ...args) => {
    if (!fromUs(e)) throw new Error('Not allowed');
    return fn(e, ...args);
  });
}

function installIpc() {
  handle('desktop:show', (_e, hash?: string) => showMain(typeof hash === 'string' ? hash : undefined));
  installTools(() => main, ORIGIN);
  handle('desktop:quick', () => openQuick());
  handle('desktop:today', (_e, open?: boolean) => toggleToday(typeof open === 'boolean' ? open : undefined));
  handle('desktop:hide', (e) => BrowserWindow.fromWebContents(e.sender)?.hide());
  handle('desktop:pin', (e, pinned: boolean) => {
    const win = BrowserWindow.fromWebContents(e.sender);
    win?.setAlwaysOnTop(!!pinned);
    if (win === today) { settings.todayPinned = !!pinned; saveSettings(); }
  });
  handle('desktop:pinned', (e) => BrowserWindow.fromWebContents(e.sender)?.isAlwaysOnTop() ?? false);
  handle('desktop:keys', () => ({ quick: QUICK_KEY, today: TODAY_KEY }));
  handle('desktop:version', () => app.getVersion());
  handle('desktop:pending-files', () => pendingFiles.splice(0));
  handle('desktop:focus-status', (_e, text: unknown) => setFocusStatus(typeof text === 'string' && text ? text.slice(0, 40) : null));
  handle('desktop:open-external', (_e, url: string) => { if (/^https?:\/\//.test(url)) void shell.openExternal(url); });
  files.install(handle, () => main);
}

// Start
if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.setAppUserModelId('dev.reminote.desktop');
  app.on('second-instance', (_e, argv) => {
    const list = fileArgs(argv);
    if (list.length) openFiles(list);
    else showMain();
  });
  app.whenReady().then(() => {
    loadSettings();
    files.load();
    installServing();
    installIpc();
    Menu.setApplicationMenu(null);
    createTray();
    if (canAutostart && !settings.autostartSet && !process.env.REMINOTE_NO_AUTOSTART) {
      setAutostart(true);
      settings.autostartSet = true;
      saveSettings();
      rebuildTray();
    }
    const list = fileArgs(process.argv);
    createMain(process.argv.includes('--hidden') && !list.length);
    if (list.length) openFiles(list);
    main!.webContents.on('did-finish-load', () => {
      if (pendingFiles.length) main?.webContents.send('desktop:open-files', pendingFiles.splice(0));
    });
    globalShortcut.register(BOARD_KEY, () => showMain('#/board'));
    globalShortcut.register(QUICK_KEY, openQuick);
    globalShortcut.register(TODAY_KEY, () => toggleToday());
    if (settings.todayOpen) toggleToday(true);
    // Keyboard shortcuts every window gets: reload, zoom, developer tools.
    app.on('web-contents-created', (_e, contents) => {
      contents.on('before-input-event', (event, input) => {
        if (input.type !== 'keyDown') return;
        const ctrl = input.control || input.meta;
        if (input.key === 'F5' || (ctrl && input.key.toLowerCase() === 'r')) { contents.reload(); event.preventDefault(); }
        else if (input.key === 'F12' || (ctrl && input.shift && input.key.toLowerCase() === 'i')) { contents.toggleDevTools(); event.preventDefault(); }
        else if (ctrl && (input.key === '=' || input.key === '+')) { contents.setZoomLevel(contents.getZoomLevel() + 0.5); event.preventDefault(); }
        else if (ctrl && input.key === '-') { contents.setZoomLevel(contents.getZoomLevel() - 0.5); event.preventDefault(); }
        else if (ctrl && input.key === '0') { contents.setZoomLevel(0); event.preventDefault(); }
      });
    });
  });
  app.on('before-quit', () => { quitting = true; });
  app.on('will-quit', () => globalShortcut.unregisterAll());
  app.on('window-all-closed', () => { /* stays in the tray */ });
}
