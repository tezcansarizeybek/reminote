// Opens every section as a free account and as one the admin has added, in light and dark, on a phone, a
// desktop and side by side; keeps a picture of each and measures what must not go wrong. From app/:
//   cargo build -p reminote-api
//   npx -y firebase-tools@13 emulators:exec --only auth,firestore --project demo-reminote "node web/dev/look.mjs before"
// The pictures go to look/<name>/, the findings to look/<name>/findings.md; neither is committed.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { account, device, here, sleep, start, stop, until } from './site.mjs';

const name = process.argv[2] ?? 'now';
/** Another language to look at the screens in, e.g. de for long words or ar for right to left. */
const language = process.argv[3];
const out = here(`look/${name}/`);
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

const SECTIONS = ['', 'notes', 'tasks', 'agenda', 'calendar', 'planning', 'shopping', 'fridge', 'recipes', 'meals', 'expenses', 'habits', 'counters', 'focus', 'tools', 'files', 'settings', 'sharing', 'mentions', 'trash', 'planning/look-board', 'recipes/look-recipe'];
const VIEWS = { phone: [390, 844], desktop: [1280, 800], split: [1280, 800] };

const findings = [];
let looked = 0;
const wrong = (where, what) => { findings.push([where, what]); console.log('FAIL', where, what); };

/** Runs in the page: what is covered, too wide or hard to read right now. */
const measure = (exempt) => `(async () => {
  const bad = [], html = document.documentElement;
  const seen = (e) => { const s = getComputedStyle(e), b = e.getBoundingClientRect(); return e.checkVisibility() && s.display !== 'none' && s.visibility !== 'hidden' && b.width > 0 && b.height > 0; };
  const box = (e) => e.getBoundingClientRect();
  const hit = (a, b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;
  const settle = () => new Promise((r) => setTimeout(r, 120));
  scrollTo(0, 0); await settle();
  const header = document.querySelector('header.top'), view = document.getElementById('view'), nav = document.querySelector('nav.nav');
  const headerBottom = box(header).bottom;
  const first = [...view.querySelectorAll('*')].filter((e) => seen(e) && !e.closest('dialog') && !/fixed|sticky/.test(getComputedStyle(e).position));
  const top = Math.min(...first.map((e) => box(e).top));
  if (top < headerBottom - 1) bad.push('header covers the start by ' + Math.round(headerBottom - top) + 'px');
  const side = document.getElementById('splitSide');
  if (side && seen(side) && Math.abs(box(side).top - headerBottom) > 1) bad.push('side view starts ' + Math.round(box(side).top - headerBottom) + 'px from the header');
  if (html.scrollWidth > innerWidth + 1) bad.push('page is ' + (html.scrollWidth - innerWidth) + 'px too wide');
  for (const a of nav.querySelectorAll('a, button')) if (seen(a) && a.scrollWidth > a.clientWidth + 1) bad.push('navigation label cut: ' + a.innerText);
  for (const e of view.querySelectorAll('.btn, .chip, .seg button, .section-nav a, .pill, .stat .v, .list-title')) if (seen(e) && e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== 'inline') bad.push('text cut: ' + e.innerText.slice(0, 40));
  for (const row of view.querySelectorAll('.section-nav, .page-head, .item, .line-add, .list-title, .agenda-group li')) {
    const parts = [...row.children].filter(seen);
    parts.forEach((e, i) => parts.slice(i + 1).forEach((o) => { if (hit(box(e), box(o))) bad.push('overlap in ' + row.className + ': ' + e.innerText.slice(0, 20) + ' / ' + o.innerText.slice(0, 20)); }));
  }

  // Contrast of every piece of text against what is painted behind it.
  const pen = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true }), known = new Map();
  const rgba = (c) => { if (!known.has(c)) { pen.clearRect(0, 0, 1, 1); pen.fillStyle = c; pen.fillRect(0, 0, 1, 1); const [r, g, b, a] = pen.getImageData(0, 0, 1, 1).data; known.set(c, [r, g, b, a / 255]); } return known.get(c); };
  const over = (t, u) => [0, 1, 2].map((i) => t[i] * t[3] + u[i] * (1 - t[3])).concat(1);
  const light = (c) => { const [r, g, b] = c.map((v) => { v /= 255; return v <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; }); return .2126 * r + .7152 * g + .0722 * b; };
  const poor = new Map();
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) {
    const e = walk.currentNode.parentElement, text = walk.currentNode.data.trim();
    if (!text || !/[\\p{L}\\p{N}]/u.test(text) || !seen(e) || e.closest('script, style, option, :disabled, [aria-hidden="true"], .hidden')) continue;
    const layers = []; let picture = false, faded = 1;
    for (let p = e; p; p = p.parentElement) {
      const s = getComputedStyle(p);
      faded *= Number(s.opacity);
      if (s.backgroundImage !== 'none' && p !== document.body) { picture = true; break; }
      const c = rgba(s.backgroundColor);
      if (c[3] > 0) layers.push(c);
      if (c[3] === 1) break;
    }
    if (picture || faded < 1) continue;
    let under = rgba(getComputedStyle(html).getPropertyValue('--bg').trim());
    for (const l of layers.reverse()) under = over(l, under);
    const s = getComputedStyle(e), a = light(over(rgba(s.color), under)), b = light(under), size = parseFloat(s.fontSize);
    const ratio = (Math.max(a, b) + .05) / (Math.min(a, b) + .05), need = size >= 24 || (size >= 18.66 && Number(s.fontWeight) >= 700) ? 3 : 4.5;
    if (ratio < need - .02) poor.set((e.className && String(e.className).split(' ')[0]) || e.tagName, ratio.toFixed(2) + ' "' + text.slice(0, 24) + '"');
  }
  for (const [who, what] of poor) bad.push('contrast ' + who + ' ' + what);

  const slot = document.getElementById('adSlot'), files = html.dataset.route === 'files';
  scrollTo(0, html.scrollHeight); await settle();
  const offers = [...document.querySelectorAll('[data-offer]')].filter(seen);
  if (${exempt}) {
    if (slot) bad.push('an ad for an exempt account');
    if (offers.length) bad.push('an offer for an exempt account');
  } else if (!files) {
    if (!slot || !seen(slot)) bad.push('no ad slot');
    else {
      const a = box(slot);
      for (const e of document.querySelectorAll('.app-fab, nav.nav, header.top, #splitSide')) if (seen(e) && hit(a, box(e))) bad.push('ad slot under ' + (e.className || e.id));
      if (a.left < 0 || a.right > innerWidth + 1) bad.push('ad slot out of the window');
      // What the screen holds, not only the box around it.
      const low = Math.max(...[...view.querySelectorAll('*')].filter((e) => seen(e) && !/fixed/.test(getComputedStyle(e).position) && !e.closest('dialog, .bulk-bar') && !e.closest('[style*="overflow"]')).map((e) => { let b = box(e).bottom; for (let p = e.parentElement; p && p !== view; p = p.parentElement) if (getComputedStyle(p).overflowY !== 'visible') b = Math.min(b, box(p).bottom); return b; }));
      if (low > a.top + 1) bad.push('ad slot covers the end by ' + Math.round(low - a.top) + 'px');
    }
  } else if (slot && seen(slot) && box(slot).top < innerHeight && box(slot).bottom > headerBottom) bad.push('ad slot over the editor');
  const gap = files || html.scrollHeight <= innerHeight + 1 ? 0 : Math.round(html.scrollHeight - (box(view).bottom + scrollY));
  if (${exempt} && gap > 1) bad.push(gap + 'px left empty under the screen');
  const style = getComputedStyle(html);
  scrollTo(0, 0);
  return { bad, header: Math.round(headerBottom), said: style.getPropertyValue('--top-h').trim() };
})()`;

const seed = `(async () => {
  const { draft, save, loaded } = await import('/src/sync.ts');
  await loaded('notes');
  const day = (n, h = 10) => { const d = new Date(); d.setDate(d.getDate() + n); d.setHours(h, 0, 0, 0); return d.toISOString(); };
  const put = (c, list) => Promise.all(list.map((x) => save(c, draft(c, x))));
  await put('notes', [
    { kind: 'note', title: 'Tatil planı', content: 'Otel ve araç **ayırtılacak**.\\n\\n- [ ] Pasaport\\n- [x] Sigorta', is_pinned: true, tags: ['yaz'] },
    { kind: 'note', title: 'Toplantı notları', content: 'Bütçe cuma günü konuşulacak.', color: 'blue' },
    { kind: 'note', title: '', content: 'Kapı kodu için komşuya sor' },
    { kind: 'todo', title: 'Kirayı öde', content: '', due_at: day(-1) },
    { kind: 'todo', title: 'Dişçiyi ara', content: '', due_at: day(0, 23), is_pinned: true },
    { kind: 'todo', title: '🎂 Ayşe', content: '', due_at: day(0, 9), repeat: 'yearly', remind: 1440, occasion: { type: 'birthday', name: 'Ayşe', month: new Date().getMonth() + 1, day: new Date().getDate(), year: null } },
    { kind: 'todo', title: 'Veli toplantısı', content: '', due_at: day(1, 18), repeat: 'none', remind: 30, all_day: false, source: 'google:event:look' },
    { kind: 'todo', title: 'Raporu gönder', content: 'Ekleri unutma', due_at: day(2) },
    { kind: 'todo', title: 'Çiçekleri sula', content: '' },
    { kind: 'todo', title: 'Kitapları iade et', content: '', is_done: true },
  ]);
  await put('shopping', [{ name: 'Süt' }, { name: 'Ekmek' }, { name: 'Domates', checked: true }]);
  await put('fridge', [{ name: 'Yoğurt', expires_at: day(1) }, { name: 'Peynir', expires_at: day(12) }]);
  await put('expenses', [{ title: 'Market', amount: 420, category: 'market', spent_at: day(0) }, { title: 'Kahve', amount: 95, spent_at: day(-1) }]);
  await put('recipes', [
    { id: 'look-recipe', title: 'Mercimek çorbası', servings: '4 kişilik', total_time_minutes: 35, ingredients: [{ raw: '1 su bardağı mercimek', name: 'mercimek', quantity: 1, unit: null }, { raw: '2 yemek kaşığı yoğurt', name: 'yoğurt', quantity: 2, unit: null }], instructions: ['Mercimeği yıkayın.', 'Kaynatıp blenderdan geçirin.'] },
    { title: 'Zeytinyağlı fasulye' },
  ]);
  await put('plans', [
    { id: 'look-board', type: 'board', title: 'Ev taşıma', description: 'Mayıs sonuna kadar', color: '#ca8a04' },
    { type: 'board', title: 'Bahçe', color: '#0891b2' },
    { id: 'look-stone', type: 'milestone', board_id: 'look-board', title: 'Hazırlık', due_at: day(5, 12) },
    { type: 'card', board_id: 'look-board', milestone_id: 'look-stone', title: 'Nakliye firması bul', priority: 'high', due_at: day(-2, 12) },
    { type: 'card', board_id: 'look-board', milestone_id: 'look-stone', title: 'Kolileri al', done: true },
  ]);
  await put('habits', [{ name: 'Su iç', schedule: 'daily', emoji: '💧', color: 'blue', done: {} }, { name: 'Yürüyüş', schedule: 'daily', emoji: '', color: 'yellow', done: {} }]);
  await put('counters', [{ title: 'Yeni ev', date: day(-400).slice(0, 10), direction: 'since', emoji: '🏠', color: 'yellow', pinned: false }, { title: 'Tatil', date: day(40).slice(0, 10), direction: 'until', emoji: '', color: 'default', pinned: false }]);
})()`;

async function look(d, who, exempt) {
  if (language) await d.page(`localStorage.setItem('reminote.locale', ${JSON.stringify(language)})`);
  for (const scheme of ['light', 'dark']) {
    await d.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }, { name: 'prefers-reduced-motion', value: 'reduce' }] });
    for (const [view, [width, height]] of Object.entries(VIEWS)) {
      await d.cdp('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: view === 'phone' });
      await d.page(`${view === 'split' ? `localStorage.setItem('remi.split', 'agenda')` : `localStorage.removeItem('remi.split')`}; location.hash = '#/'`);
      await d.reload(who);
      if (view === 'split') await until('the side view', () => d.page(`!!document.getElementById('splitSide')`));
      for (const path of SECTIONS) {
        const where = `${who.name}-${scheme}-${view}-${path.replace('/', '-') || 'home'}`;
        await d.page(`location.hash = '#/${path}'`);
        await sleep(path === 'files' ? 900 : 450);
        const { data } = await d.cdp('Page.captureScreenshot', { format: 'jpeg', quality: 78 });
        writeFileSync(`${out}${where}.jpg`, Buffer.from(data, 'base64'));
        const { bad, header, said } = await d.page(measure(exempt));
        looked++;
        bad.forEach((what) => wrong(where, what));
        const height = view === 'phone' ? 'calc(56px' : `${header}px`;
        if (!said.startsWith(height)) wrong(where, `header is ${header}px, --top-h says ${said}`);
      }
    }
  }
}

/** The same everyday job for both: home, a task written and ticked off, and for a free account the way to the offer. */
async function daily(d, who, exempt) {
  const where = `${who.name}-daily`, shown = (what) => d.page(`[...document.querySelectorAll(${JSON.stringify(what)})].filter((e) => e.checkVisibility()).length`);
  const need = (ok, what) => { console.log(ok ? 'ok  ' : 'FAIL', where, what); if (!ok) wrong(where, what); };
  await d.cdp('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await d.page(`localStorage.removeItem('remi.split'); location.hash = '#/'`);
  await d.reload(who);
  if (exempt) {
    for (const path of ['', 'settings', 'tasks']) {
      await d.page(`location.hash = '#/${path}'`);
      await d.reload(who);
      need(!(await shown('[data-offer], #adSlot')), `after a reload #/${path} has no ad and no offer`);
    }
    need((await d.page('slotSeen.length')) === 0, 'the slot never flashed while opening');
  } else {
    need(await d.page(`(() => { const b = document.querySelector('.offer-link').getBoundingClientRect(); return b.height > 40 && b.bottom < document.querySelector('nav.nav').getBoundingClientRect().top; })()`), 'the way to the offer is on the first screen of the home page');
    await d.page(`document.querySelector('.offer-link').click()`);
    await sleep(600);
    const said = await d.page(`(() => { const o = document.querySelector('.offer'), b = o.getBoundingClientRect(); return { hash: location.hash, text: o.innerText.replace(/\\s+/g, ' '), inside: b.top >= 0 && b.bottom <= innerHeight, buttons: o.querySelectorAll('button, a').length }; })()`);
    need(said.hash === '#/settings' && said.inside && /Bir kez ödersiniz/.test(said.text) && /Henüz satın alınamıyor/.test(said.text) && !said.buttons, `one tap leads to the offer: ${said.text}`);
    need((await d.page(`document.querySelectorAll('.offer').length`)) === 1, 'there is one offer');
  }
  // Everything can be reached by tapping: the bar, what "More" opens, a section's tabs and the account menu.
  const missing = await d.page(`(async () => {
    const wait = (ms) => new Promise((r) => setTimeout(r, ms)), found = new Set(), take = (from) => document.querySelectorAll(from + ' a[href^="#/"]').forEach((a) => found.add(a.getAttribute('href').slice(2)));
    take('nav.nav'); take('#menu');
    document.querySelector('#navMore').click(); await wait(200); take('.more-sheet'); document.querySelector('.more-sheet').closest('dialog').close();
    for (const path of [...found]) { location.hash = '#/' + path; await wait(250); take('.section-nav'); }
    // The calendar's list is the agenda.
    location.hash = '#/calendar'; await wait(250); document.querySelector('.calendar [data-view=list]').click(); await wait(250); found.add(location.hash.slice(2));
    return ${JSON.stringify(SECTIONS.filter((path) => !path.includes('/')))}.filter((path) => !found.has(path));
  })()`);
  need(!missing.length, `every section is reached from the navigation ${missing}`);
  await d.page(`location.hash = '#/'`);
  await sleep(400);
  await d.page(`document.querySelector('.nav-notes').click()`);
  await until('the tabs', () => d.page(`!!document.querySelector('.section-nav a[href="#/tasks"]')`));
  await d.page(`document.querySelector('.section-nav a[href="#/tasks"]').click()`);
  await until('the tasks', () => d.page(`!!document.querySelector('.task-list .card')`));
  // The add button opens the note itself, with dictation and AI in it.
  for (const [path, kind] of [['notes', 'note'], ['tasks', 'todo'], ['', 'note']]) {
    await d.page(`location.hash = '#/${path}'`);
    await sleep(500);
    await d.page(`document.querySelector('#create').click()`);
    const opened = await until('the editor', () => d.page(`document.querySelector('dialog[open] .editor [data-kind].on')?.dataset.kind`)).catch(() => null);
    need(opened === kind && !(await shown('.create-sheet')), `the add button on #/${path} opens the editor: ${opened}`);
    need(await d.page(`['#dictation', '#aiBtn'].every((s) => { const e = document.querySelector('.editor ' + s), b = e.getBoundingClientRect(); return b.width > 40 && b.left >= 0 && b.right <= innerWidth && b.bottom < innerHeight && e.scrollWidth <= e.clientWidth + 1; })`), 'dictation and AI are in sight');
    writeFileSync(`${out}${who.name}-editor-${path || 'home'}.jpg`, Buffer.from((await d.cdp('Page.captureScreenshot', { format: 'jpeg', quality: 78 })).data, 'base64'));
    if (path === 'notes') {
      await d.page(`(() => { const e = document.querySelector('.editor #title'); e.value = 'Yarın süt al'; e.dispatchEvent(new Event('input', { bubbles: true })); document.querySelector('.editor #aiBtn').click(); })()`);
      need(await until('the AI form', () => d.page(`document.querySelector('.capture-body textarea')?.value === 'Yarın süt al'`)).catch(() => false), 'AI starts from what is written');
      await d.page(`document.querySelector('.capture-body').closest('dialog').close(); { const e = document.querySelector('.editor #title'); e.value = ''; e.dispatchEvent(new Event('input', { bubbles: true })); }`);
    }
    await d.page(`document.querySelector('.editor #dictation').click()`);
    need(await until('the dictation', () => d.page(`!!document.querySelector('[data-dictate]')`)).catch(() => false), 'dictation opens');
    await d.page(`document.querySelector('[data-dictate]').closest('dialog').close(); document.querySelector('.editor #closeBtn').click()`);
    need(await until('the editor closed', () => d.page(`!document.querySelector('dialog[open]')`)).catch(() => false), 'the empty note closes');
  }
  // Shopping and the fridge are written the same way, several products at once.
  const names = `[...document.querySelectorAll('.item .name')].map((n) => n.textContent)`;
  const write = (text) => d.page(`(() => { const f = document.querySelector('.line-add'); f.querySelector('input').value = ${JSON.stringify(text)}; f.requestSubmit(); })()`);
  await d.page(`location.hash = '#/shopping'`);
  await until('the shopping list', () => d.page(`!!document.querySelector('.bought .item')`));
  await write('Pirinç, 1,5 kg elma');
  need(await until('two products', () => d.page(`['pirinç', 'elma'].every((x) => ${names}.some((n) => n.toLocaleLowerCase('tr') === x))`)).catch(() => false), 'two products written in one line are on the list');
  const before = await d.page(`document.querySelector('.list-columns').getBoundingClientRect().top`);
  await d.page(`[...document.querySelectorAll('.list-columns .item')].find((i) => i.querySelector('.name').textContent.toLocaleLowerCase('tr') === 'elma').querySelector('input').click()`);
  need(await until('elma bought', () => d.page(`[...document.querySelectorAll('.bought .name')].some((n) => n.textContent.toLocaleLowerCase('tr') === 'elma')`)).catch(() => false), 'ticked off, it moves to the bought ones');
  need((await d.page(`document.querySelector('.list-columns').getBoundingClientRect().top`)) === before, 'the list does not jump');
  await d.page(`document.querySelector('[data-checkout]').click()`);
  need(await until('no bought ones', () => d.page(`!document.querySelector('.bought')`)).catch(() => false), 'the bought ones leave the list');
  await d.page(`location.hash = '#/fridge'`);
  need(await until('elma in the fridge', () => d.page(`${names}.some((n) => n.toLocaleLowerCase('tr') === 'elma')`)).catch(() => false), 'and are in the fridge');
  await write('6 yumurta');
  need(await until('yumurta', () => d.page(`${names}.some((n) => n.toLocaleLowerCase('tr') === 'yumurta')`)).catch(() => false), 'a product written in one line is in the fridge');
  await d.page(`location.hash = '#/tasks'`);
  await until('the tasks', () => d.page(`!!document.querySelector('.task-list .card')`));
  await d.page(`(() => { const f = document.querySelector('.task-add'); f.title.value = "Fatura yatır yarın 9'da"; f.elements.title.value = "Fatura yatır yarın 9'da"; f.requestSubmit(); })()`);
  const card = `[...document.querySelectorAll('.task-list .card')].find((c) => c.querySelector('.title').textContent === 'Fatura yatır')`;
  need(await until('the new task', () => d.page(`!!${card}?.querySelector('.due')`)).catch(() => false), 'a task written in one line is there with its date');
  await d.page(`${card}?.querySelector('[data-done]').click()`);
  need(await until('the task gone', () => d.page(`!${card}`)).catch(() => false), 'ticked off, it leaves the open list');
}

let ended = 'Tamamlandı';
try {
  const boss = `boss-${Date.now()}@example.test`;
  await start({ ADMIN_EMAILS: boss });
  const [admin, free, exempt] = [await account('admin', boss), await account('free'), await account('exempt')];

  // Added the way the owner does it, on the admin page.
  const a = await device();
  await a.open();
  for (const scheme of ['light', 'dark']) for (const view of ['phone', 'desktop']) {
    const [width, height] = VIEWS[view], where = `signin-${scheme}-${view}`;
    await a.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] });
    await a.cdp('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: view === 'phone' });
    await sleep(300);
    writeFileSync(`${out}${where}.jpg`, Buffer.from((await a.cdp('Page.captureScreenshot', { format: 'jpeg', quality: 78 })).data, 'base64'));
    if (!(await a.page(`document.documentElement.scrollWidth <= innerWidth && document.querySelector('#google').getBoundingClientRect().bottom <= innerHeight`))) wrong(where, 'the sign-in form does not fit');
  }
  await a.cdp('Emulation.clearDeviceMetricsOverride');
  await a.signIn(admin);
  await a.page(`location.hash = '#/admin'`);
  await until('the admin page', () => a.page(`!!document.querySelector('#add')`));
  await sleep(500);
  await a.page(`(() => { const f = document.querySelector('#add'); f.email.value = ${JSON.stringify(exempt.email)}; f.requestSubmit(); })()`);
  await until('the exempt account in the list', () => a.page(`!!document.querySelector('[data-del="${exempt.email}"]')`));

  await Promise.all([[free, false], [exempt, true]].map(async ([who, isExempt]) => {
    const d = await device();
    await d.open();
    await d.signIn(who);
    await d.page(seed);
    await sleep(1500);
    await daily(d, who, isExempt);
    await look(d, who, isExempt);
  }));
} catch (e) {
  console.error(e);
  ended = `Yarıda kaldı: ${e.message}`;
} finally {
  await stop();
  const by = new Map();
  for (const [where, what] of findings) by.set(what, [...(by.get(what) ?? []), where]);
  writeFileSync(`${out}findings.md`, `# ${name}\n\n${new Date().toISOString()}. ${ended}. ${looked} ekran, ${findings.length} bulgu.\n\n${[...by].map(([what, where]) => `- ${what} (${where.length}): ${where.slice(0, 6).join(', ')}${where.length > 6 ? ' …' : ''}`).join('\n')}\n`);
  console.log(ended, looked, 'screens', findings.length, 'findings');
  process.exit(findings.length || ended !== 'Tamamlandı' ? 1 : 0);
}
