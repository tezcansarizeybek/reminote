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
    if (bridge.kind === 'shelf') {
      // On a computer that ran this before, it may be on already.
      const allow = await wait('[data-do=on], [data-do=off]');
      if (allow.dataset.do === 'on') allow.click();
      await wait('[data-do=off]');
      await sleep(1200);
      await bridge.shelf.tell('text', 'Askı denemesi');
      await until('copied text', () => [...document.querySelectorAll('.shelf-item pre')].some((p) => p.textContent === 'Askı denemesi'));
      localStorage.setItem('smoke.shelf', 'text');
      const image = await until('snip on the shelf', () => [...document.querySelectorAll('.shelf-item img')].find((i) => i.naturalWidth > 100));
      await report(['snip on the shelf', image.naturalWidth, image.naturalHeight, document.querySelectorAll('.shelf-item').length]);
      localStorage.setItem('smoke.shelf', 'picture');
      return;
    }
    if (bridge.kind === 'snip') {
      await wait('.snip-hint');
      await until('snip on screen', () => !document.hidden && innerWidth > 700);
      await report(['snip', innerWidth, innerHeight, document.querySelector('canvas').width]);
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
      (await wait('.snip-bar [data-do=copy]')).click();
      return;
    }
    if (bridge.kind === 'assistant') {
      await window.__TAURI__.core.invoke('desktop', { op: 'clipboard', arg: null });
      (await wait('[data-do=today]')).click();
      const text = await until('my day', () => [...document.querySelectorAll('.assist-msg')].map((m) => m.innerText).find((s) => s.includes('Elma')));
      await report(['assistant', innerWidth, innerHeight, text]);
      // The note the meeting left: the list has only its title, choosing it opens the text.
      const pick = document.querySelector('[name=note]');
      pick.value = (await until('note to choose', () => [...pick.options].find((o) => /^(Toplantı|Meeting)/.test(o.text)))).value;
      pick.dispatchEvent(new Event('change'));
      const length = await until('text of the note', () => Number(document.querySelector('[data-source]').innerText.match(/· (\d+)/)?.[1]));
      if (length < 40) throw Error('the note came without its text: ' + length);
      await report(['note in the assistant', length]);
      localStorage.setItem('smoke.assistant', 'day');
      return;
    }
    if (bridge.kind === 'meeting') {
      const area = await wait('[name=transcript]');
      area.value = 'Sürüm cuma günü çıkıyor.';
      document.querySelector('[data-do=save]').click();
      await until('meeting saved', () => /kaydedildi|Saved/.test(document.body.innerText));
      await report(['meeting', innerWidth, innerHeight, 'screen sound', !!navigator.mediaDevices?.getDisplayMedia]);
      localStorage.setItem('smoke.assistant', 'meeting');
      return;
    }
    if (bridge.widget === 'desktopfiles') {
      await wait('.w-files button, .w-empty');
      localStorage.setItem('smoke.files', String(document.querySelectorAll('.w-files button').length));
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
      // The emulators have no full Office editor.
      localStorage.setItem('reminote.office', 'simple');
      google.click();
      await wait('#app nav');
      await report('signed in through the browser');
      await until('opened file', () => location.hash === '#/files' && document.querySelector('.cm-content')?.innerText.includes('Merhaba'));
      await report('file from the command line');
      // A document opens in its editor, over the text file, and is saved where it was.
      const editor = (name) => [...document.querySelectorAll('dialog.file-pdf[open]')].find((d) => d.querySelector('h2').textContent === name);
      const words = await until('document', () => editor('mektup.docx')?.querySelector('.office-text'));
      if (words.textContent !== 'Sayın Ayşe') throw Error('document shows ' + words.textContent);
      words.textContent = 'Sayın Çiğdem';
      words.dispatchEvent(new InputEvent('input', { bubbles: true }));
      editor('mektup.docx').querySelector('[data-save]').click();
      await until('saved document', () => !editor('mektup.docx'));
      await report('document saved');
      // One that another program changed meanwhile: it asks before it writes over it.
      const line = await until('table', () => { const l = editor('tablo.xlsx')?.querySelector('.sheet-input'); return l?.value === '41' && l; });
      line.value = '42';
      line.dispatchEvent(new Event('change'));
      await report('change the table');
      await sleep(1000);
      const saveTable = editor('tablo.xlsx').querySelector('[data-save]');
      const askDialog = () => document.querySelector('dialog.ask-dialog[open]');
      saveTable.click();
      // The overwrite question is an in-app dialog now (native confirm is a no-op on macOS).
      await until('overwrite question', askDialog);
      askDialog().querySelector('[data-act=cancel]').click();
      await until('kept table', () => !askDialog() && !saveTable.disabled);
      saveTable.click();
      await until('overwrite question again', askDialog);
      askDialog().querySelector('button[type=submit]').click();
      await until('saved table', () => !editor('tablo.xlsx'));
      await report('table saved after asking');
      const savePaper = await until('PDF', () => { const b = editor('belge.pdf')?.querySelector('[data-save]'); return b && !b.disabled && b; });
      savePaper.click();
      await until('saved PDF', () => !editor('belge.pdf'));
      await report('PDF saved');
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
      await bridge.show('#/tools/dev');
      await sleep(500);
      await report(await bridge.stats());
      // Some systems in CI have no desktop folder.
      const lying = await bridge.desktopFiles().catch((e) => String(e));
      if (bridge.platform === 'win32' && !Array.isArray(lying)) throw Error('desktop files: ' + lying);
      if (await bridge.openDesktopFile({ path: bridge.platform === 'win32' ? 'C:\\Windows\\notepad.exe' : '/bin/sh' }).then(() => true, () => false)) throw Error('opened from elsewhere');
      localStorage.removeItem('smoke.files');
      await w.set('desktopfiles', true, [380, 340]);
      const shown = await until('desktop files widget', () => localStorage.getItem('smoke.files'));
      if (Number(shown) !== (Array.isArray(lying) ? lying.length : 0)) throw Error('desktop files shown: ' + shown);
      await w.set('desktopfiles', false, [0, 0]);
      await report(['desktop files', Array.isArray(lying) ? lying.length : lying, shown]);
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
      for (const [which, done] of [['meeting', 'meeting'], ['assistant', 'day']]) {
        localStorage.removeItem('smoke.assistant');
        await bridge.openAssistant(which);
        await until(which, () => localStorage.getItem('smoke.assistant') === done);
      }
      // The list waits while the editor of the island's note is open.
      document.querySelectorAll('dialog[open]').forEach((d) => d.close());
      location.hash = '#/notes';
      const note = await until('meeting note', () => document.querySelector('#view').innerText.match(/(Toplantı|Meeting) \d.*|Meeting [A-Z].*\d/)?.[0]);
      await report(['meeting note', note]);
      localStorage.removeItem('smoke.shelf');
      await bridge.openShelf();
      await until('text on the shelf', () => localStorage.getItem('smoke.shelf') === 'text');
      await bridge.startSnip();
      const snipped = await until('snip', () => localStorage.getItem('smoke.shelf') === 'picture').catch(() => false);
      // macOS asks the user before a program may see the screen, and nobody answers there.
      if (!snipped && !/Macintosh/.test(navigator.userAgent)) throw Error('missing snip');
      await report(['shelf', snipped]);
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
