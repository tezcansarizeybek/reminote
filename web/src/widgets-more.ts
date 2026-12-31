// Shortcuts to the modules, the focus timer, exchange rates and the computer's load.

import { desktop } from './desktop';
import { focusSettings, focusState, phaseLabel, toggleFocus } from './focus';
import { clock, progress, remainingMs } from './focus-timer';
import { isTask } from './folders';
import { daysLeft, isIncome } from './food';
import { locale, t } from './i18n';
import { icons } from './icons';
import { currentPeriod, periodBoundary, periodDay } from './period';
import { currentUid, watch, type Doc } from './sync';
import { esc, money } from './ui';
import { empty, every, type Widget } from './widget';

type Tile = { path: string; icon: string; label: () => string; color: string; collection: 'shopping' | 'expenses' | 'notes'; summary: (docs: Doc[]) => string };

const tiles: Tile[] = [
  {
    path: 'notes', icon: icons.note, label: () => t('recipes.notlar'), color: '#0D9488', collection: 'notes',
    summary: (docs) => t('notes.kayit', { p0: docs.filter((n) => n.kind === 'note').length }),
  },
  {
    path: 'tasks', icon: icons.todo, label: () => t('notes.gorevler'), color: '#2563EB', collection: 'notes',
    summary: (docs) => {
      const open = docs.filter((n) => isTask(n) && !n.is_done);
      const late = open.filter((n) => typeof n.due_at === 'string' && Date.parse(n.due_at) < Date.now()).length;
      return `${t('tasks.openCount', { p0: open.length })}${late ? ` · <b class="warn">${t('tasks.geciken_sayi', { p0: late })}</b>` : ''}`;
    },
  },
  {
    path: 'shopping', icon: icons.house, label: () => t('nav.household'), color: '#EA580C', collection: 'shopping',
    summary: (docs) => {
      const open = docs.filter((x) => !x.checked).length;
      return open ? t('home.shoppingCount', { p0: open }) : t('home.liste_bos');
    },
  },
  {
    path: 'expenses', icon: icons.wallet, label: () => t('home.harcamalar'), color: '#7C3AED', collection: 'expenses',
    summary: (docs) => {
      const day = periodDay(currentUid()), month = currentPeriod(new Date(), day);
      const start = periodBoundary(month, day).getTime(), end = periodBoundary(month, day, 1).getTime();
      const total = docs.filter((x) => {
        const date = Date.parse(String(x.spent_at ?? ''));
        return !isIncome(x.category) && date >= start && date < end && (x.currency ?? 'TRY') === 'TRY';
      }).reduce((sum, x) => sum + Number(x.amount ?? 0), 0);
      return `${day === 1 ? t('home.bu_ay') : t('home.bu_donem')} ${money(total)}`;
    },
  },
];

export const modules: Widget = {
  id: 'modules', icon: icons.overview, label: () => t('widgets.bir_bakista'), size: 3, start: true, window: [380, 260], bare: true,
  mount(host) {
    host.innerHTML = `<div class="modules highlights">${tiles.map((x) => `<a class="module" href="#/${x.path}" style="--c:${x.color}"><span class="m-icon">${x.icon}</span>
      <span class="m-text"><span class="m-label">${esc(x.label())}</span><span class="m-sum" data-sum="${x.path}">…</span>${x.path === 'shopping' ? '<span class="m-sum warn" data-expiring hidden></span>' : ''}</span></a>`).join('')}</div>`;
    const stops = tiles.map((x) => watch(x.collection, (docs) => { host.querySelector(`[data-sum="${x.path}"]`)!.innerHTML = x.summary(docs); }));
    stops.push(watch('fridge', (docs) => {
      const soon = docs.filter((item) => daysLeft(item.expires_at) <= 3).length;
      const warning = host.querySelector<HTMLElement>('[data-expiring]')!;
      warning.hidden = !soon;
      warning.textContent = t('home.tarihi_yakin', { p0: soon });
    }));
    return () => stops.forEach((s) => s());
  },
};

export const links: Widget = {
  id: 'links', icon: icons.grid, label: () => t('home.kisayollar'), size: 2, start: true, window: [340, 260],
  mount(host) {
    const list: [string, string, string][] = [
      ['calendar', icons.calendarDays, t('nav.takvim')], ['planning', icons.kanban, t('planning.panolar')],
      ['meals', icons.utensils, t('nav.yemek_plani')], ['recipes', icons.book, t('home.tarifler')],
      ['fridge', icons.refrigerator, t('ai.buzdolabi')], ['tools', icons.grid, t('nav.tools')],
      ...(desktop ? [['files', icons.folder, t('nav.dosyalar')], ['tools/convert', icons.image, t('files.convert')]] as [string, string, string][] : []),
    ];
    host.innerHTML = `<div class="w-links">${list.map(([path, icon, label]) => `<a href="#/${path}">${icon}<span>${esc(label)}</span></a>`).join('')}</div>`;
    return () => {};
  },
};

export const focus: Widget = {
  id: 'focus', icon: icons.timer, label: () => t('nav.odak'), size: 1, start: true, window: [260, 260], href: '#/focus',
  mount(host) {
    host.innerHTML = `<div class="w-focus"><svg viewBox="0 0 120 120" aria-hidden="true"><circle cx="60" cy="60" r="54" pathLength="100"></circle><circle class="fill" cx="60" cy="60" r="54" pathLength="100"></circle></svg>
      <a href="#/focus"><strong></strong><span></span></a></div><button type="button" class="btn primary" data-toggle></button>`;
    const fill = host.querySelector<SVGElement>('.fill')!, button = host.querySelector<HTMLElement>('[data-toggle]')!;
    const tick = () => {
      const state = focusState(), settings = focusSettings(), now = Date.now();
      host.querySelector('strong')!.textContent = clock(remainingMs(state, settings, now));
      host.querySelector('a > span')!.textContent = phaseLabel(state.phase);
      fill.setAttribute('stroke-dasharray', `${((1 - (state.status === 'idle' ? 0 : progress(state, settings, now))) * 100).toFixed(2)} 100`);
      button.textContent = t(state.status === 'running' ? 'focus.pause' : state.status === 'paused' ? 'focus.resume' : 'focus.start');
    };
    button.addEventListener('click', () => { toggleFocus(); tick(); });
    tick();
    return every(1000, tick);
  },
};

// Exchange rates of the European Central Bank and others, through frankfurter.dev; nothing about the user is sent.

const RATES = 'remi.rates', RATE_BASE = 'remi.rates.base';
export const CURRENCIES = ['TRY', 'USD', 'EUR', 'GBP', 'CHF', 'JPY', 'CNY', 'INR', 'BRL', 'IDR', 'CAD', 'AUD', 'SEK', 'PLN'];
export const HOME: Partial<Record<string, string>> = { tr: 'TRY', en: 'USD', 'zh-CN': 'CNY', hi: 'INR', mr: 'INR', bn: 'INR', pt: 'BRL', id: 'IDR' };
type Rates = { at: number; date: string; eur: Record<string, number> };
export const savedRates = (): Rates | null => {
  try {
    return JSON.parse(localStorage.getItem(RATES) ?? 'null');
  } catch {
    return null;
  }
};
export async function loadRates() {
  const res = await fetch(`https://api.frankfurter.dev/v2/rates?base=EUR&quotes=${CURRENCIES.filter((c) => c !== 'EUR').join(',')}`, { signal: AbortSignal.timeout(15_000), referrerPolicy: 'no-referrer' });
  if (!res.ok) throw new Error(`Rates ${res.status}`);
  const rows = (await res.json()) as { date: string; quote: string; rate: number }[];
  if (!rows.length) throw new Error('No rates');
  localStorage.setItem(RATES, JSON.stringify({ at: Date.now(), date: rows[0].date, eur: { EUR: 1, ...Object.fromEntries(rows.map((r) => [r.quote, r.rate])) } } satisfies Rates));
}

export const rates: Widget = {
  id: 'rates', icon: icons.coins, label: () => t('widgets.doviz'), size: 1, window: [280, 250],
  mount(host) {
    let failed = false;
    const draw = () => {
      const r = savedRates(), saved = localStorage.getItem(RATE_BASE);
      const base = saved && CURRENCIES.includes(saved) ? saved : HOME[locale()] ?? 'EUR';
      const shown = ['USD', 'EUR', 'GBP', 'CHF', 'TRY'].filter((c) => c !== base).slice(0, 4);
      const select = `<select aria-label="${esc(t('expenses.para_birimi'))}">${CURRENCIES.map((c) => `<option ${c === base ? 'selected' : ''}>${c}</option>`).join('')}</select>`;
      host.innerHTML = r?.eur[base] ? `<ul class="w-list w-rates">${shown.filter((c) => r.eur[c]).map((c) => `<li><b>${c}</b><span>${esc(new Intl.DisplayNames([locale()], { type: 'currency' }).of(c) ?? '')}</span>
          <strong>${esc((r.eur[base] / r.eur[c]).toLocaleString(locale(), { maximumFractionDigits: r.eur[base] / r.eur[c] < 10 ? 4 : 2 }))}</strong></li>`).join('')}</ul>
        <p class="w-source">${select}<span>${esc(new Date(`${r.date}T12:00`).toLocaleDateString(locale(), { day: 'numeric', month: 'short' }))} · <a href="https://frankfurter.dev/" target="_blank" rel="noopener">Frankfurter</a></span></p>`
        : empty(failed ? t('weather.alinamadi') : '…');
    };
    const ask = () => {
      const r = savedRates();
      if (r && Date.now() - r.at < 3 * 3600_000) return;
      void loadRates().then(() => { failed = false; }, () => { failed = true; }).then(draw);
    };
    const change = (e: Event) => {
      localStorage.setItem(RATE_BASE, (e.target as HTMLSelectElement).value);
      draw();
    };
    host.addEventListener('change', change);
    draw();
    ask();
    const stop = every(15 * 60_000, ask);
    return () => { stop(); host.removeEventListener('change', change); };
  },
};

export const system: Widget = {
  id: 'system', icon: icons.cpu, label: () => t('widgets.bilgisayar'), size: 1, window: [280, 210],
  available: () => !!desktop?.stats,
  mount(host, ctx) {
    const size = (bytes: number) => `${(bytes / 1024 ** 3).toLocaleString(locale(), { maximumFractionDigits: 1 })} GB`;
    const row = (name: string, share: number, text: string) => `<li><span>${esc(name)}</span><b>${esc(text)}</b><div class="bar${share > 90 ? ' hot' : ''}"><span style="width:${Math.min(100, Math.max(1, share)).toFixed(0)}%"></span></div></li>`;
    const tick = async () => {
      // Nobody looks: no need to ask the computer.
      if (document.hidden && !ctx.alone) return;
      const s = await desktop!.stats!().catch(() => null);
      if (!s) return;
      const used = s.total - s.available, disk = s.disk - s.diskFree;
      host.innerHTML = `<ul class="w-system">${row(t('widgets.islemci'), s.cpu, `${Math.round(s.cpu)}%`)}${row(t('widgets.bellek'), (used / s.total) * 100, `${size(used)} / ${size(s.total)}`)}${s.disk ? row(t('widgets.disk'), (disk / s.disk) * 100, `${size(disk)} / ${size(s.disk)}`) : ''}</ul>`;
    };
    void tick();
    return every(4000, () => void tick());
  },
};
