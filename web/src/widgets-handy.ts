// Small tools: calculators, converters, water, breathing, dice, links, a picture and the computer's own desktop.

import { dayKey } from './calendar-grid';
import { desktop, type DesktopItem } from './desktop';
import { locale, t } from './i18n';
import { icons } from './icons';
import { background, esc, toast } from './ui';
import { empty, every, kept, on, type Widget } from './widget';
import { calculate, convert, kindOf, UNITS } from './widget-math';
import { CURRENCIES, HOME, loadRates, savedRates } from './widgets-more';

const written = (n: number, digits = 6) => n.toLocaleString(locale(), { maximumFractionDigits: digits });
const count = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) ? v : null);

export const calculator: Widget = {
  id: 'calculator', icon: icons.calculator, label: () => t('widgets.hesap_makinesi'), size: 1, window: [270, 390],
  mount(host) {
    const point = (1.1).toLocaleString(locale()).includes(',') ? ',' : '.';
    const keys = ['C', '(', ')', '÷', '7', '8', '9', '×', '4', '5', '6', '−', '1', '2', '3', '+', '0', point, '%', '='];
    host.innerHTML = `<form class="w-calc"><input name="sum" inputmode="decimal" autocomplete="off" spellcheck="false" maxlength="120" aria-label="${esc(t('widgets.hesap_makinesi'))}" placeholder="0"><output></output>
      <div>${keys.map((k) => `<button type="${k === '=' ? 'submit' : 'button'}" class="${/[\d.,]/.test(k) ? '' : k === '=' ? 'primary' : 'op'}" data-key="${k}">${k}</button>`).join('')}</div></form>`;
    const input = host.querySelector('input')!, output = host.querySelector('output')!;
    const show = () => {
      const n = calculate(input.value);
      output.textContent = n !== null && /[^\d.,\s]/.test(input.value) ? `= ${written(n, 10)}` : '';
      input.scrollLeft = input.scrollWidth;
    };
    const stops = [
      on(host, 'input', show),
      on(host, 'submit', (e) => {
        e.preventDefault();
        const n = calculate(input.value);
        // Without separators, so that it can be worked on.
        if (n !== null) input.value = String(n).replace('.', point).replace('-', '−');
        show();
      }),
      on(host, 'click', (e) => {
        const key = (e.target as Element).closest<HTMLElement>('[data-key]')?.dataset.key;
        if (!key || key === '=') return;
        if (key === 'C') input.value = '';
        else input.setRangeText(key, input.selectionStart ?? input.value.length, input.selectionEnd ?? input.value.length, 'end');
        show();
      }),
    ];
    return () => stops.forEach((s) => s());
  },
};

/** Two values that follow each other, shared by the unit and the currency converter. */
function converter(host: HTMLElement, options: (from: string) => [string, string], now: () => { from: string; to: string }, keep: (from: string, to: string) => void, result: (n: number, from: string, to: string) => number | null) {
  let { from, to } = now();
  let amount = '1';
  const draw = () => {
    const [first, second] = options(from);
    host.innerHTML = `<div class="w-convert"><input inputmode="decimal" autocomplete="off" value="${esc(amount)}" aria-label="${esc(t('expense-import.tutar'))}"><select name="from" aria-label="${esc(t('widgets.birim'))}">${first}</select>
      <button type="button" class="icon-btn" aria-label="${esc(t('widgets.yer_degistir'))}">${icons.exchange}</button><output></output><select name="to" aria-label="${esc(t('widgets.birim'))}">${second}</select></div>`;
    host.querySelector<HTMLSelectElement>('[name=from]')!.value = from;
    host.querySelector<HTMLSelectElement>('[name=to]')!.value = to;
    work();
  };
  const work = () => {
    const n = calculate(amount), out = n === null ? null : result(n, from, to);
    host.querySelector('output')!.textContent = out === null ? '—' : written(out, Math.abs(out) < 1 ? 6 : 3);
  };
  const stops = [
    on(host, 'input', (e) => {
      if (!(e.target instanceof HTMLInputElement)) return;
      amount = e.target.value;
      work();
    }),
    on(host, 'change', (e) => {
      const select = e.target as HTMLSelectElement;
      if (select.name === 'from') from = select.value;
      else if (select.name === 'to') to = select.value;
      else return;
      keep(from, to);
      ({ from, to } = now());
      draw();
      host.querySelector<HTMLElement>(`[name=${select.name}]`)!.focus();
    }),
    on(host, 'click', (e) => {
      if (!(e.target as Element).closest('button')) return;
      keep(to, from);
      ({ from, to } = now());
      draw();
      host.querySelector('button')!.focus();
    }),
  ];
  draw();
  return { work, stop: () => stops.forEach((s) => s()) };
}

const pair = kept('units', (v) => {
  const p = (v ?? {}) as { from?: string; to?: string };
  const from = typeof p.from === 'string' && kindOf(p.from) ? p.from : 'kilometer';
  const same = Object.keys(UNITS[kindOf(from)!]);
  return { from, to: typeof p.to === 'string' && same.includes(p.to) ? p.to : same.find((u) => u !== from)! };
});
const unitName = (unit: string) => {
  const parts = new Intl.NumberFormat(locale(), { style: 'unit', unit, unitDisplay: 'long' }).formatToParts(2);
  const name = parts.filter((p) => p.type === 'unit').map((p) => p.value).join(' ').trim();
  return name.charAt(0).toLocaleUpperCase(locale()) + name.slice(1);
};

export const units: Widget = {
  id: 'units', icon: icons.ruler, label: () => t('widgets.birim_cevirici'), size: 1, window: [310, 250],
  mount(host) {
    const list = (kind: string) => Object.keys(UNITS[kind]).map((u) => `<option value="${u}">${esc(unitName(u))}</option>`).join('');
    const all = Object.keys(UNITS).map(list).join('<hr>');
    return converter(host, (from) => [all, list(kindOf(from)!)], pair.get, (from, to) => pair.set({ from, to }), convert).stop;
  },
};

const currencies = kept('exchange', (v) => {
  const p = (v ?? {}) as { from?: string; to?: string }, own = HOME[locale()] ?? 'EUR';
  const known = (c: unknown): c is string => typeof c === 'string' && CURRENCIES.includes(c);
  return { from: known(p.from) ? p.from : own === 'USD' ? 'EUR' : 'USD', to: known(p.to) ? p.to : own };
});

export const exchange: Widget = {
  id: 'exchange', icon: icons.exchange, label: () => t('widgets.doviz_cevirici'), size: 1, window: [310, 270],
  mount(host) {
    host.innerHTML = '<div></div><p class="w-source"><span data-date></span><a href="https://frankfurter.dev/" target="_blank" rel="noopener">Frankfurter</a></p>';
    const date = host.querySelector('[data-date]')!;
    const list = CURRENCIES.map((c) => `<option>${c}</option>`).join('');
    const own = converter(host.firstElementChild as HTMLElement, () => [list, list], currencies.get, (from, to) => currencies.set({ from, to }), (n, from, to) => {
      const eur = savedRates()?.eur;
      return eur?.[from] && eur[to] ? (n / eur[from]) * eur[to] : null;
    });
    let failed = false;
    const draw = () => {
      const r = savedRates();
      date.textContent = r ? new Date(`${r.date}T12:00`).toLocaleDateString(locale(), { day: 'numeric', month: 'short' }) : failed ? t('weather.alinamadi') : '…';
      own.work();
    };
    const ask = () => {
      const r = savedRates();
      if (r && Date.now() - r.at < 3 * 3600_000) return draw();
      void loadRates().then(() => { failed = false; }, () => { failed = true; }).then(draw);
    };
    draw();
    ask();
    const stop = every(15 * 60_000, ask);
    return () => { stop(); own.stop(); };
  },
};

type Battery = EventTarget & { charging: boolean; level: number; chargingTime: number; dischargingTime: number };
const batteryOf = () => (navigator as { getBattery?: () => Promise<Battery> }).getBattery;

export const battery: Widget = {
  id: 'battery', icon: icons.battery, label: () => t('widgets.pil'), size: 1, window: [260, 190],
  available: () => !!batteryOf(),
  mount(host) {
    const life = new AbortController();
    void batteryOf()!.call(navigator).then((b) => {
      const draw = () => {
        const left = b.charging ? b.chargingTime : b.dischargingTime, full = b.level === 1;
        const text = Number.isFinite(left) && left > 0 ? t('tasks.sa_dk', { p0: Math.floor(left / 3600), p1: Math.round(left / 60) % 60 }) : '';
        host.innerHTML = `<div class="w-battery${b.level <= 0.2 && !b.charging ? ' low' : ''}"><div class="cell" aria-hidden="true"><span style="width:${(b.level * 100).toFixed(0)}%"></span></div>
          <strong>${esc(new Intl.NumberFormat(locale(), { style: 'percent' }).format(b.level))}</strong><small>${esc([b.charging && !full ? t('widgets.sarj_oluyor') : '', text].filter(Boolean).join(' · '))}</small></div>`;
      };
      if (life.signal.aborted) return;
      for (const news of ['chargingchange', 'levelchange', 'chargingtimechange', 'dischargingtimechange']) b.addEventListener(news, draw, { signal: life.signal });
      draw();
    }).catch(() => { host.innerHTML = empty('—'); });
    return () => life.abort();
  },
};

/** Glasses drunk on `day`; another day begins at none. */
const glasses = kept('water', (v) => {
  const w = (v ?? {}) as { day?: string; n?: unknown; goal?: unknown }, day = dayKey(new Date());
  return { day, n: w.day === day ? Math.max(0, count(w.n) ?? 0) : 0, goal: Math.min(20, Math.max(1, count(w.goal) ?? 8)) };
});

export const water: Widget = {
  id: 'water', icon: icons.glass, label: () => t('widgets.su_takibi'), size: 1, window: [280, 230],
  mount(host) {
    const draw = () => {
      const { n, goal } = glasses.get();
      host.innerHTML = `<div class="w-water" role="group">${Array.from({ length: Math.max(goal, n) }, (_, i) => `<button type="button" class="${i < n ? 'on' : ''}" data-glass="${i + 1}" aria-pressed="${i < n}" aria-label="${esc(t('widgets.bardak', { p0: i + 1, p1: goal }))}">${icons.glass}</button>`).join('')}</div>
        <p class="w-source"><b>${esc(t('widgets.bardak', { p0: n, p1: goal }))}</b><span class="w-step"><button type="button" class="icon-btn" data-goal="-1" aria-label="${esc(t('widgets.hedef_azalt'))}">−</button><button type="button" class="icon-btn" data-goal="1" aria-label="${esc(t('widgets.hedef_artir'))}">+</button></span></p>`;
    };
    const stops = [
      glasses.watch(draw),
      every(60_000, () => { if (!host.contains(document.activeElement)) draw(); }),
      on(host, 'click', (e) => {
        const b = (e.target as Element).closest<HTMLElement>('button'), now = glasses.get();
        const glass = Number(b?.dataset.glass), goal = Number(b?.dataset.goal);
        // The last full one again takes it back.
        if (glass) glasses.set({ ...now, n: glass === now.n ? glass - 1 : glass });
        if (goal) glasses.set({ ...now, goal: Math.min(20, Math.max(1, now.goal + goal)) });
        if (glass || goal) host.querySelector<HTMLElement>(glass ? `[data-glass="${glass}"]` : `[data-goal="${goal}"]`)?.focus();
      }),
    ];
    draw();
    return () => stops.forEach((s) => s());
  },
};

export const breathe: Widget = {
  id: 'breathe', icon: icons.wind, label: () => t('widgets.nefes'), size: 1, window: [260, 290],
  mount(host) {
    host.innerHTML = `<div class="w-breathe"><i></i><b role="status"></b></div><button type="button" class="btn primary" data-act></button>`;
    const circle = host.querySelector<HTMLElement>('.w-breathe')!, word = host.querySelector('b')!, button = host.querySelector<HTMLElement>('[data-act]')!;
    let from = 0;
    const tick = () => {
      // Four counts in, four held, six out.
      const at = from ? ((Date.now() - from) / 1000) % 14 : -1;
      const phase = at < 0 ? '' : at < 4 ? 'in' : at < 8 ? 'hold' : 'out';
      if (circle.dataset.phase !== phase) {
        circle.dataset.phase = phase;
        word.textContent = phase && t(phase === 'in' ? 'widgets.nefes_al' : phase === 'hold' ? 'widgets.nefes_tut' : 'widgets.nefes_ver');
      }
      button.textContent = t(from ? 'tasks.durdur' : 'focus.start');
    };
    const stops = [every(200, tick), on(host, 'click', (e) => {
      if (!(e.target as Element).closest('[data-act]')) return;
      from = from ? 0 : Date.now();
      tick();
    })];
    tick();
    return () => stops.forEach((s) => s());
  },
};

/** Fair: numbers that would favour the small ones are thrown away. */
function random(below: number) {
  const n = new Uint32Array(1);
  do crypto.getRandomValues(n); while (n[0] >= Math.floor(2 ** 32 / below) * below);
  return n[0] % below;
}

export const dice: Widget = {
  id: 'dice', icon: icons.dices, label: () => t('widgets.zar'), size: 1, window: [280, 250],
  mount(host) {
    host.innerHTML = `<output class="w-dice" aria-live="polite">${icons.dices}</output><div class="w-buttons">${[1, 2].map((n) => `<button type="button" class="btn" data-dice="${n}">${n} × ${icons.dices}</button>`).join('')}<button type="button" class="btn" data-dice="0">${icons.coins}${esc(t('widgets.yazi_tura'))}</button></div>`;
    const out = host.querySelector('output')!;
    const dots: Record<number, number[]> = { 1: [4], 2: [0, 8], 3: [0, 4, 8], 4: [0, 2, 6, 8], 5: [0, 2, 4, 6, 8], 6: [0, 2, 3, 5, 6, 8] };
    return on(host, 'click', (e) => {
      const n = (e.target as Element).closest<HTMLElement>('[data-dice]')?.dataset.dice;
      if (n === undefined) return;
      out.innerHTML = n === '0' ? `<b>${esc(t(random(2) ? 'widgets.yazi' : 'widgets.tura'))}</b>` : Array.from({ length: Number(n) }, () => {
        const value = random(6) + 1;
        return `<span class="die" role="img" aria-label="${value}">${Array.from({ length: 9 }, (_, i) => `<i${dots[value].includes(i) ? ' class="on"' : ''}></i>`).join('')}</span>`;
      }).join('');
    });
  },
};

const webAddress = (text: string) => {
  try {
    const url = new URL(/^[a-z][a-z\d+.-]*:/i.test(text) ? text : `https://${text}`);
    return /^https?:$/.test(url.protocol) && (url.hostname.includes('.') || url.hostname === 'localhost') ? url : null;
  } catch {
    return null;
  }
};
const marks = kept('bookmarks', (v) => (Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string' && !!webAddress(x)) : []));

export const bookmarks: Widget = {
  id: 'bookmarks', icon: icons.bookmark, label: () => t('widgets.yer_imleri'), size: 1, window: [300, 300],
  mount(host) {
    host.innerHTML = `<ul class="w-list w-marks"></ul><form class="w-add"><input name="link" inputmode="url" maxlength="2000" autocomplete="off" placeholder="${esc(t('widgets.baglanti_ekle'))}" aria-label="${esc(t('widgets.baglanti_ekle'))}"><button class="icon-btn" aria-label="${esc(t('admin.ekle'))}">${icons.plus}</button></form>`;
    const ul = host.querySelector('ul')!, input = host.querySelector('input')!;
    const draw = () => {
      ul.innerHTML = marks.get().map((href, i) => {
        const url = webAddress(href)!, path = url.pathname.replace(/\/$/, '');
        return `<li><a href="${esc(url.href)}" target="_blank" rel="noopener noreferrer" title="${esc(url.href)}">${icons.globe}<span>${esc(url.hostname.replace(/^www\./, ''))}${path ? `<small>${esc(path)}</small>` : ''}</span></a>
          <button type="button" class="icon-btn" data-mark="${i}" aria-label="${esc(`${t('home.kaldir')}: ${url.hostname}`)}">${icons.close}</button></li>`;
      }).join('');
    };
    const stops = [
      marks.watch(draw),
      on(host, 'submit', (e) => {
        e.preventDefault();
        const url = webAddress(input.value.trim());
        if (!url) return void input.select();
        input.value = '';
        marks.set([...marks.get().filter((x) => x !== url.href), url.href].slice(-30));
      }),
      on(host, 'click', (e) => {
        const i = (e.target as Element).closest<HTMLElement>('[data-mark]')?.dataset.mark;
        if (i !== undefined) marks.set(marks.get().filter((_, k) => k !== Number(i)));
      }),
    ];
    draw();
    return () => stops.forEach((s) => s());
  },
};

const framed = kept('photo', (v) => (typeof v === 'string' && v.startsWith('data:image/') ? v : ''));
/** Small enough to be remembered with the other settings. */
async function small(file: File) {
  const image = await createImageBitmap(file), scale = Math.min(1, 900 / Math.max(image.width, image.height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(image.width * scale);
  canvas.height = Math.round(image.height * scale);
  canvas.getContext('2d')!.drawImage(image, 0, 0, canvas.width, canvas.height);
  image.close();
  return canvas.toDataURL('image/jpeg', 0.82);
}

export const photo: Widget = {
  id: 'photo', icon: icons.image, label: () => t('widgets.fotograf'), size: 1, window: [320, 320],
  mount(host) {
    const draw = () => {
      const src = framed.get();
      const button = `<label class="btn small">${icons.image}${esc(t('scan.choose'))}<input type="file" accept="image/*" hidden></label>`;
      host.innerHTML = src ? `<div class="w-photo"><img src="${esc(src)}" alt=""><span>${button}<button type="button" class="btn small" data-clear>${esc(t('home.kaldir'))}</button></span></div>` : empty(t('widgets.fotograf_ipucu'), button);
    };
    const stops = [
      framed.watch(draw),
      on(host, 'change', (e) => {
        const file = (e.target as HTMLInputElement).files?.[0];
        if (file) background(small(file).then((src) => { if (!framed.set(src)) throw new Error('full'); }), t('widgets.fotograf_acilamadi'));
      }),
      on(host, 'click', (e) => { if ((e.target as Element).closest('[data-clear]')) framed.set(''); }),
    ];
    draw();
    return () => stops.forEach((s) => s());
  },
};

export const desktopfiles: Widget = {
  id: 'desktopfiles', icon: icons.folder, label: () => t('widgets.masaustu_dosyalari'), size: 2, window: [380, 340],
  available: () => !!desktop?.desktopFiles,
  mount(host, ctx) {
    let list: DesktopItem[] = [], drawn = '';
    const load = async () => {
      if (document.hidden && !ctx.alone) return;
      const now = await desktop!.desktopFiles!().catch(() => null);
      const text = JSON.stringify(now);
      if (text === drawn) return;
      drawn = text;
      list = now ?? [];
      host.innerHTML = list.length ? `<div class="w-files">${list.map((f, i) => `<button type="button" data-file="${i}" title="${esc(f.name)}">${f.dir ? icons.folder : icons.file}<span>${esc(f.name.replace(/\.(lnk|url|desktop)$/i, ''))}</span></button>`).join('')}</div>`
        : empty(now ? t('widgets.masaustu_bos') : t('widgets.masaustu_okunamadi'));
    };
    const stops = [
      every(10_000, () => void load()),
      on(host, 'click', (e) => {
        const f = list[Number((e.target as Element).closest<HTMLElement>('[data-file]')?.dataset.file)];
        if (f) desktop!.openDesktopFile!(f).catch((error: Error) => toast(error.message));
      }),
    ];
    void load();
    return () => stops.forEach((s) => s());
  },
};
