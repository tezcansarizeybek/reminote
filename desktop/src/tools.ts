import { app, BrowserWindow, clipboard, desktopCapturer, dialog, ipcMain, screen } from 'electron';
import { statfs } from 'node:fs/promises';
import { cpus, freemem, totalmem } from 'node:os';

function sample() {
  let total = 0,
    idle = 0;
  for (const { times } of cpus()) {
    total += Object.values(times).reduce((sum, t) => sum + t, 0);
    idle += times.idle;
  }
  return { total, idle };
}

export function installTools(main: () => BrowserWindow | null, origin: string) {
  const tr = app.getLocale().startsWith('tr');
  const check = (e: Electron.IpcMainInvokeEvent, route: string) => {
    const win = main();
    if (!win || e.sender !== win.webContents || e.senderFrame !== e.sender.mainFrame) throw Error('Unavailable');
    const url = new URL(e.senderFrame.url);
    if (url.origin !== new URL(origin).origin || url.hash !== '#/tools/' + route) throw Error('Unavailable');
    return win;
  };
  ipcMain.handle('tools:stats', async (e) => {
    check(e, 'system');
    const before = sample();
    const [disk] = await Promise.all([statfs(app.getPath('userData')), new Promise((r) => setTimeout(r, 500))]);
    const after = sample();
    const cpu = Math.round(100 * (1 - (after.idle - before.idle) / Math.max(1, after.total - before.total)));
    return {
      cpu,
      available: freemem(),
      total: totalmem(),
      diskFree: disk.bavail * disk.bsize,
      disk: disk.blocks * disk.bsize,
    };
  });
  ipcMain.handle('tools:screen', async (e) => {
    const win = check(e, 'screen');
    const displays = screen.getAllDisplays();
    const { response } = await dialog.showMessageBox(win, {
      message: tr ? 'Hangi ekranın görüntüsü alınsın?' : 'Capture which screen?',
      buttons: [tr ? 'Vazgeç' : 'Cancel', ...displays.map((d, i) => i + 1 + ' · ' + d.label)],
      cancelId: 0,
      defaultId: 0,
    });
    if (!response) return '';
    const display = displays[response - 1];
    check(e, 'screen');
    win.hide();
    try {
      await new Promise((r) => setTimeout(r, 350));
      const sources = await desktopCapturer.getSources({
        types: ['screen'],
        thumbnailSize: {
          width: Math.round(display.size.width * display.scaleFactor),
          height: Math.round(display.size.height * display.scaleFactor),
        },
      });
      const source = sources.find((s) => s.display_id === String(display.id));
      if (!source || source.thumbnail.isEmpty()) throw Error('Capture failed');
      return source.thumbnail.toDataURL();
    } finally {
      if (!win.isDestroyed()) win.show();
    }
  });

  // Only keep text copied after native consent, in RAM, while the history page stays open.
  let clips: string[] | null = null;
  let previous = '';
  let expires = 0;
  let timer: NodeJS.Timeout | undefined;
  let session = 0;
  let recording: Electron.WebContents | undefined;
  function stop() {
    session++;
    recording?.removeListener('did-start-loading', stop);
    recording?.removeListener('render-process-gone', stop);
    recording = undefined;
    clearInterval(timer);
    clips = null;
    previous = '';
  }
  ipcMain.handle('tools:clips', async (e, action) => {
    if (action === 'stop' && e.sender === main()?.webContents) {
      stop();
      return null;
    }
    const win = check(e, 'clips');
    if (action === 'start' && !clips) {
      const request = ++session;
      const { response } = await dialog.showMessageBox(win, {
        message: tr
          ? 'Bu sayfa açıkken kopyalanan metinler 15 dakika boyunca bellekte tutulsun mu? Parolalar da kaydedilebilir.'
          : 'Keep copied text in memory for up to 15 minutes while this page is open? This can include passwords.',
        buttons: tr ? ['Vazgeç', 'Başlat'] : ['Cancel', 'Start'],
        cancelId: 0,
        defaultId: 0,
      });
      if (!response) return null;
      check(e, 'clips');
      if (request !== session) return null;
      const initial = await clipboard.readText();
      check(e, 'clips');
      if (request !== session) return null;
      recording = win.webContents;
      clips = [];
      previous = initial;
      expires = Date.now() + 900000;
      timer = setInterval(async () => {
        if (
          !clips ||
          win.isDestroyed() ||
          Date.now() >= expires ||
          !win.webContents.getURL().endsWith('#/tools/clips')
        )
          return stop();
        const text = await clipboard.readText().catch(() => null);
        if (request !== session || !clips || text === null) return;
        if (text === previous) return;
        previous = text;
        if (text.trim() && text.length <= 8192) clips = [text, ...clips.filter((c) => c !== text)].slice(0, 20);
      }, 700);
      win.webContents.once('did-start-loading', stop);
      win.webContents.once('render-process-gone', stop);
    }
    return clips;
  });
}
