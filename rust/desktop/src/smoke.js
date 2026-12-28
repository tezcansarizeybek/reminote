// Debug build only, against the emulators except for "login", which works with a production build of
// the web app: it only tries an account that does not exist. REMINOTE_SMOKE picks the run: "first" signs in and tries the
// shell, "offline" opens without a server and leaves a record waiting, "again" sends it.
if (window === window.top) window.addEventListener('DOMContentLoaded', async () => {
  const report = (arg) => window.__TAURI__.core.invoke('desktop', { op: 'smoke', arg });
  window.addEventListener('error', (e) => report(['page error', String(e.message), e.filename]), true);
  window.addEventListener('unhandledrejection', (e) => report(['page rejection', String(e.reason)]));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (what, test) => {
    for (let i = 0; i < 80; i++) {
      const found = await test();
      if (found) return found;
      await sleep(100);
    }
    throw Error('missing ' + what);
  };
  const wait = (selector) => until(selector, () => document.querySelector(selector));
  const waiting = async () => {
    const { name } = (await indexedDB.databases()).find((d) => d.name.startsWith('reminote.'));
    const db = await new Promise((r) => { const q = indexedDB.open(name); q.onsuccess = () => r(q.result); });
    const count = await new Promise((r) => { const q = db.transaction('outbox').objectStore('outbox').count(); q.onsuccess = () => r(q.result); });
    db.close();
    return count;
  };
  const buy = async (name) => {
    location.hash = '#/shopping';
    await sleep(600);
    document.querySelector('#create').click();
    (await until('menu', () => [...document.querySelectorAll('dialog[open] button, dialog[open] a')].find((b) => /Alışverişe|shopping/i.test(b.innerText)))).click();
    (await wait('dialog[open] [name=products]')).value = name;
    document.querySelector('dialog[open] form').requestSubmit();
    await until(name, () => document.querySelector('#view').innerText.includes(name));
  };
  try {
    const bridge = await until('bridge', () => window.reminoteDesktop);
    const run = await report([bridge.kind, await bridge.version()]);
    if (bridge.kind === 'island') {
      // The main window starts made-up drags once this page listens.
      await until('island bridge', async () => (await bridge.island.keys()) !== undefined);
      localStorage.setItem('smoke.island', 'ready');
      const text = await until('result', () => document.querySelector('.island-card.failed, .island-card [data-reveal]')?.closest('.island-card').innerText);
      await report(['island result', text]);
      localStorage.setItem('smoke.island', text);
      return;
    }
    if (bridge.kind !== 'main') return;
    if (run === 'login') {
      const out = await until('page', () => document.querySelector('#google, #logout, #out'));
      if (out.id !== 'google') throw Error('already signed in');
      document.querySelector('[name=email]').value = 'nobody@example.test';
      document.querySelector('[name=password]').value = 'not-a-real-account';
      document.querySelector('#login').requestSubmit();
      await report(await until('answer', () => document.querySelector('#err').textContent));
      document.querySelector('#google').click();
      await sleep(1500);
      await report(['google error', document.querySelector('#err').textContent]);
      return await report('done');
    }
    if (!document.querySelector('meta[name="reminote-emulator"]')) throw Error('Build web in emulator mode');
    if (run === 'first') {
      // An earlier run may have left its account signed in.
      const button = await until('page', () => document.querySelector('#google, #logout, #out'));
      if (button.id !== 'google') button.click();
      const google = await wait('#google');
      for (const d of await indexedDB.databases()) if (d.name.startsWith('reminote.')) indexedDB.deleteDatabase(d.name);
      google.click();
      await wait('#app nav');
      await report('signed in through the browser');
      await until('opened file', () => location.hash === '#/files' && document.querySelector('.cm-content')?.innerText.includes('Merhaba'));
      await report('file from the command line');
      location.hash = '#/';
      await wait('.highlights');
      await buy('Elma');
      await until('sync', async () => !(await waiting()));
      // Widgets on the desktop: saved as a layout, disturbed, and brought back by applying it.
      const w = bridge.widgets;
      await w.set('clock', true, [420, 190]);
      await w.set('moon', true, [280, 190]);
      const before = await w.arrangement();
      await report(['arrangement', before]);
      if (before?.widgets.length !== 2) throw Error('no arrangement');
      location.hash = '#/';
      (await wait('[data-home=layouts]')).click();
      const box = await wait('.layouts form');
      box.elements.name.value = 'Deneme';
      box.requestSubmit();
      await wait('.layouts li [data-do=apply]');
      await w.set('clock', false, [0, 0]);
      await w.set('sun', true, [300, 290]);
      const other = { ...before, widgets: before.widgets.map((x) => ({ ...x, id: 'moon', cells: [2, 3, 5, 4] })).slice(0, 1) };
      await w.arrange(other);
      // The list may have been drawn again since: syncing does that.
      document.querySelector('.layouts li [data-do=apply]').click();
      await until('applied layout', async () => (await w.list()).sort().join() === 'clock,moon');
      await sleep(500);
      const after = await w.arrangement();
      // Other systems let their window manager have a say in the places.
      if (bridge.platform === 'win32' && JSON.stringify(after) !== JSON.stringify(before)) throw Error('arrangement: ' + JSON.stringify(after));
      if (!(await w.grid())) throw Error('no grid');
      document.querySelector('.layouts [data-close]').click();
      await until('sync', async () => !(await waiting()));
      await w.set('clock', false, [0, 0]);
      await w.set('moon', false, [0, 0]);
      await report('layout saved and applied');
      const a = document.createElement('a');
      a.href = URL.createObjectURL(new Blob(['deneme']));
      a.download = 'reminote-smoke-test.txt';
      a.click();
      await report(['notifications', Notification.permission, 'microphone', !!navigator.mediaDevices?.getUserMedia, 'gpu', !!navigator.gpu]);
      await bridge.setFocusStatus('24:59');
      await bridge.show('#/tools/system');
      await sleep(500);
      await report(await bridge.stats());
      await bridge.today(true);
      await sleep(1500);
      await bridge.quick();
      await sleep(1500);
      // A picture becomes a JPEG next to it: reading, encoding and saving. The upper petal is the first one.
      const island = (arg) => window.__TAURI__.core.invoke('desktop', { op: 'island', arg });
      localStorage.removeItem('smoke.island');
      await island({ keys: 1, file: 'resim.png' });
      await until('island page', () => localStorage.getItem('smoke.island') === 'ready');
      await island({ keys: 0, file: 'resim.png', x: 230, y: 90 });
      const result = await until('island result', () => (localStorage.getItem('smoke.island') !== 'ready' && localStorage.getItem('smoke.island')));
      if (!result.includes('resim.jpg')) throw Error('island: ' + result);
      // Shift is not down any more, "new note" is.
      await island({ keys: 2, file: 'deneme.txt' });
      await sleep(500);
      await island({ keys: 0, file: 'deneme.txt', x: 230, y: 90 });
      await until('note from the island', () => [...document.querySelectorAll('dialog[open]')].some((d) =>
        (d.innerText + [...d.querySelectorAll('input, textarea')].map((i) => i.value).join(' ')).includes('Merhaba İzmir')));
      await report('note from the island');
    } else if (run === 'offline') {
      await wait('.highlights');
      await buy('Armut');
      await sleep(1500);
      await report(['waiting', await waiting()]);
      if (!(await waiting())) throw Error('nothing waits');
    } else {
      await wait('.highlights');
      location.hash = '#/shopping';
      await until('Armut', () => ['Elma', 'Armut'].every((n) => document.querySelector('#view').innerText.includes(n)));
      await until('sync', async () => !(await waiting()));
      await report('offline record sent');
      document.querySelector('#logout').click();
      await wait('#google');
      await until('empty storage', async () => !(await indexedDB.databases()).some((d) => d.name.startsWith('reminote.')));
      await report('signed out');
    }
    await report('done');
  } catch (e) {
    await report([String(e).slice(0, 160), location.hash, document.body.innerText.slice(0, 300)]);
    await report('failed');
  }
});
