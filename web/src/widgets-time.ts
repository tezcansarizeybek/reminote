// Clocks, timers, and what the weather and the sun do in the coming hours.

import { firstDayOfWeek } from './calendar-grid';
import { chime, primeAudio } from './focus';
import { clock as digits } from './focus-timer';
import { locale, t } from './i18n';
import { icons } from './icons';
import { sunTimes } from './sky';
import { esc } from './ui';
import { degrees, lastWeather, place } from './weather';
import { empty, every, kept, on, type Widget } from './widget';
import { gone } from './widget-math';
import { choose, live, placeButton, time } from './widgets-sky';

export const analog: Widget = {
  id: 'analog', icon: icons.clockFace, label: () => t('widgets.analog'), size: 1, window: [250, 280],
  mount(host) {
    const marks = Array.from({ length: 12 }, (_, i) => `<line y1="-46" y2="${i % 3 ? -43 : -40}" transform="rotate(${i * 30})"></line>`).join('');
    host.innerHTML = `<svg class="w-analog" viewBox="-50 -50 100 100" role="img"><circle r="49"></circle>${marks}
      <line class="hour" y1="5" y2="-25"></line><line class="minute" y1="6" y2="-37"></line><line class="second" y1="9" y2="-40"></line><circle class="pin" r="2.6"></circle></svg>`;
    const svg = host.querySelector('svg')!;
    const [hour, minute, second] = ['hour', 'minute', 'second'].map((c) => svg.querySelector(`.${c}`)!);
    const tick = () => {
      const now = new Date(), s = now.getSeconds(), m = now.getMinutes() + s / 60, h = (now.getHours() % 12) + m / 60;
      hour.setAttribute('transform', `rotate(${h * 30})`);
      minute.setAttribute('transform', `rotate(${m * 6})`);
      second.setAttribute('transform', `rotate(${s * 6})`);
      svg.setAttribute('aria-label', time(now));
    };
    tick();
    return every(1000, tick);
  },
};

const zones = () => Intl.supportedValuesOf('timeZone');
const cityOf = (zone: string) => zone.split('/').at(-1)!.replaceAll('_', ' ');
const chosenZones = kept('zones', (v) => {
  const list = Array.isArray(v) ? v.filter((z): z is string => typeof z === 'string') : ['Europe/London', 'America/New_York', 'Asia/Tokyo'];
  return list.filter((zone) => {
    try {
      return !!new Intl.DateTimeFormat('en', { timeZone: zone });
    } catch {
      return false;
    }
  });
});

export const worldclock: Widget = {
  id: 'worldclock', icon: icons.globe, label: () => t('widgets.dunya_saatleri'), size: 1, window: [300, 300],
  mount(host) {
    host.innerHTML = `<ul class="w-list w-zones"></ul><div class="w-add"><select aria-label="${esc(t('weather.sehir_sec'))}"><option value="">${esc(t('weather.sehir_sec'))}</option>${
      zones().map((z) => [cityOf(z), z]).sort((a, b) => a[0].localeCompare(b[0])).map(([city, z]) => `<option value="${esc(z)}">${esc(city)}</option>`).join('')}</select></div>`;
    const list = host.querySelector('ul')!;
    const draw = () => {
      const now = new Date(), here = now.toLocaleDateString('en-CA');
      list.innerHTML = chosenZones.get().map((zone) => {
        const day = now.toLocaleDateString('en-CA', { timeZone: zone });
        const away = Math.round((Date.parse(day) - Date.parse(here)) / 86_400_000);
        const hour = Number(new Intl.DateTimeFormat('en', { timeZone: zone, hour: 'numeric', hourCycle: 'h23' }).format(now));
        return `<li><i class="sky${hour >= 7 && hour < 19 ? '' : ' night'}">${hour >= 7 && hour < 19 ? icons.sun : icons.moon}</i><span>${esc(cityOf(zone))}${away ? `<small>${esc(new Intl.RelativeTimeFormat(locale(), { numeric: 'auto' }).format(away, 'day'))}</small>` : ''}</span>
          <b>${esc(now.toLocaleTimeString(locale(), { timeZone: zone, hour: '2-digit', minute: '2-digit' }))}</b>
          <button type="button" class="icon-btn" data-zone="${esc(zone)}" aria-label="${esc(`${t('home.kaldir')}: ${cityOf(zone)}`)}">${icons.close}</button></li>`;
      }).join('');
    };
    const stops = [
      every(5000, () => { if (!list.contains(document.activeElement)) draw(); }),
      chosenZones.watch(draw),
      on(host, 'change', (e) => {
        const select = e.target as HTMLSelectElement;
        if (select.value) chosenZones.set([...chosenZones.get().filter((z) => z !== select.value), select.value].slice(-8));
        select.value = '';
      }),
      on(host, 'click', (e) => {
        const zone = (e.target as Element).closest<HTMLElement>('[data-zone]')?.dataset.zone;
        if (zone) chosenZones.set(chosenZones.get().filter((z) => z !== zone));
      }),
    ];
    draw();
    return () => stops.forEach((s) => s());
  },
};

export const year: Widget = {
  id: 'year', icon: icons.yearRange, label: () => t('widgets.yil_ilerleyisi'), size: 1, window: [280, 270],
  mount(host) {
    const draw = () => {
      const now = new Date(), share = gone(now, firstDayOfWeek(locale()));
      const names = new Intl.DisplayNames([locale()], { type: 'dateTimeField' });
      const percent = new Intl.NumberFormat(locale(), { style: 'percent', maximumFractionDigits: 0 });
      const row = (name: string, n: number) => `<li><span>${esc(name.charAt(0).toLocaleUpperCase(locale()) + name.slice(1))}</span><b>${esc(percent.format(Math.floor(n * 100) / 100))}</b><div class="bar"><span style="width:${(n * 100).toFixed(1)}%"></span></div></li>`;
      host.innerHTML = `<ul class="w-system">${row(String(now.getFullYear()), share.year)}${row(now.toLocaleDateString(locale(), { month: 'long' }), share.month)}${
        row(names.of('weekOfYear') ?? '', share.week)}${row(now.toLocaleDateString(locale(), { weekday: 'long' }), share.day)}</ul>`;
    };
    draw();
    return every(60_000, draw);
  },
};

type Countdown = { minutes: number; left: number | null; end: number | null; over: boolean };
const countdown = kept('timer', (v): Countdown => {
  const c = (v ?? {}) as Partial<Countdown>;
  const number = (n: unknown) => (typeof n === 'number' && Number.isFinite(n) ? n : null);
  return { minutes: Math.min(600, Math.max(1, number(c.minutes) ?? 5)), left: number(c.left), end: number(c.end), over: c.over === true };
});
/** Of all the windows that show the timer one ends it, and rings. */
const ring = () => navigator.locks.request('reminote.widget.timer', () => {
  const now = countdown.get();
  if (!now.end || now.end > Date.now()) return;
  countdown.set({ ...now, end: null, left: null, over: true });
  chime();
});

export const timer: Widget = {
  id: 'timer', icon: icons.alarm, label: () => t('widgets.zamanlayici'), size: 1, window: [280, 270],
  mount(host) {
    host.innerHTML = `<div class="w-timer"><strong role="timer"></strong><p role="status"></p></div>
      <div class="w-chips">${[1, 3, 5, 10, 15, 30].map((m) => `<button type="button" class="chip" data-minutes="${m}">${esc(t('tasks.dk', { p0: m }))}</button>`).join('')}</div>
      <div class="w-buttons"><button type="button" class="btn primary" data-act="toggle"></button><button type="button" class="btn" data-act="reset">${esc(t('focus.reset'))}</button></div>`;
    const strong = host.querySelector('strong')!, status = host.querySelector('[role=status]')!, toggle = host.querySelector('[data-act=toggle]')!;
    const draw = () => {
      const c = countdown.get(), left = c.end ? c.end - Date.now() : c.left ?? c.minutes * 60_000;
      if (c.end && left <= 0) return void ring();
      strong.textContent = digits(left);
      host.firstElementChild!.classList.toggle('over', c.over);
      const said = c.over ? t('widgets.sure_doldu') : '';
      if (status.textContent !== said) status.textContent = said;
      toggle.textContent = t(c.end ? 'focus.pause' : c.left !== null ? 'focus.resume' : 'focus.start');
      host.querySelectorAll<HTMLElement>('[data-minutes]').forEach((b) => b.classList.toggle('on', Number(b.dataset.minutes) === c.minutes));
    };
    const stops = [
      every(500, draw),
      countdown.watch(draw),
      on(host, 'click', (e) => {
        const b = (e.target as Element).closest<HTMLElement>('button');
        if (!b) return;
        // The bell may only sound after a press.
        primeAudio();
        const c = countdown.get(), minutes = Number(b.dataset.minutes);
        if (minutes) countdown.set({ minutes, left: null, end: Date.now() + minutes * 60_000, over: false });
        else if (b.dataset.act === 'reset') countdown.set({ ...c, left: null, end: null, over: false });
        else if (c.end) countdown.set({ ...c, left: Math.max(1, c.end - Date.now()), end: null });
        else countdown.set({ ...c, end: Date.now() + (c.left ?? c.minutes * 60_000), left: null, over: false });
      }),
    ];
    draw();
    return () => stops.forEach((s) => s());
  },
};

type Watch = { from: number | null; before: number; laps: number[] };
const watching = kept('stopwatch', (v): Watch => {
  const w = (v ?? {}) as Partial<Watch>;
  return { from: typeof w.from === 'number' ? w.from : null, before: typeof w.before === 'number' ? w.before : 0, laps: Array.isArray(w.laps) ? w.laps.filter((n) => typeof n === 'number') : [] };
});

export const stopwatch: Widget = {
  id: 'stopwatch', icon: icons.stopwatch, label: () => t('widgets.kronometre'), size: 1, window: [280, 280],
  mount(host) {
    host.innerHTML = `<div class="w-timer"><strong role="timer"></strong></div>
      <div class="w-buttons"><button type="button" class="btn primary" data-act="toggle"></button><button type="button" class="btn" data-act="lap">${esc(t('widgets.tur'))}</button><button type="button" class="btn" data-act="reset">${esc(t('focus.reset'))}</button></div>
      <ol class="w-list w-laps"></ol>`;
    const strong = host.querySelector('strong')!, laps = host.querySelector('ol')!;
    const buttons = Object.fromEntries([...host.querySelectorAll<HTMLButtonElement>('[data-act]')].map((b) => [b.dataset.act, b]));
    const text = (ms: number) => {
      const s = Math.floor(ms / 1000), two = (n: number) => String(n).padStart(2, '0');
      return `${s >= 3600 ? `${Math.floor(s / 3600)}:` : ''}${two(Math.floor(s / 60) % 60)}:${two(s % 60)}.${Math.floor(ms / 100) % 10}`;
    };
    const total = (w: Watch) => w.before + (w.from ? Math.max(0, Date.now() - w.from) : 0);
    let state = watching.get();
    const tick = () => { strong.textContent = text(total(state)); };
    const draw = () => {
      state = watching.get();
      tick();
      buttons.toggle.textContent = t(state.from ? 'focus.pause' : state.before ? 'focus.resume' : 'focus.start');
      buttons.lap.disabled = !state.from;
      laps.innerHTML = state.laps.map((at, i) => `<li><small>${i + 1}</small><span>${text(at - (state.laps[i - 1] ?? 0))}</span><b>${text(at)}</b></li>`).reverse().join('');
    };
    const stops = [
      every(100, () => { if (state.from) tick(); }),
      watching.watch(draw),
      on(host, 'click', (e) => {
        const act = (e.target as Element).closest<HTMLElement>('[data-act]')?.dataset.act;
        if (act === 'toggle') watching.set(state.from ? { ...state, from: null, before: total(state) } : { ...state, from: Date.now() });
        else if (act === 'lap') watching.set({ ...state, laps: [...state.laps, total(state)].slice(-50) });
        else if (act === 'reset') watching.set({ from: null, before: 0, laps: [] });
      }),
    ];
    draw();
    return () => stops.forEach((s) => s());
  },
};

export const hourly: Widget = {
  id: 'hourly', icon: icons.lineChart, label: () => t('widgets.sicaklik_yagis'), size: 1, window: [340, 260],
  mount(host) {
    return live(host, () => {
      const p = place(), w = lastWeather();
      if (!p) {
        host.innerHTML = empty(t('weather.sehir_secin'), choose());
        return;
      }
      if (!w) {
        host.innerHTML = `${placeButton(p.name)}${empty('…')}<p class="w-stale">${esc(t('weather.alinamadi'))}</p>`;
        return;
      }
      const temps = w.hours.map((h) => h.temp), min = Math.min(...temps), range = Math.max(1, Math.max(...temps) - min);
      const x = (i: number) => 14 + i * (272 / (w.hours.length - 1)), y = (n: number) => 62 - ((n - min) / range) * 40;
      const line = w.hours.map((h, i) => `${x(i).toFixed(1)} ${y(h.temp).toFixed(1)}`).join('L');
      const hour = (iso: string) => new Date(iso).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
      const every3 = (draw: (h: { time: string; temp: number }, i: number) => string) => w.hours.map((h, i) => (i % 3 ? '' : draw(h, i))).join('');
      host.innerHTML = `<svg class="w-graph" viewBox="0 0 300 130" role="img" aria-label="${esc(w.hours.map((h) => `${hour(h.time)} ${degrees(h.temp)} ${h.rain}%`).join(', '))}">
          ${w.hours.map((h, i) => `<rect x="${(x(i) - 8).toFixed(1)}" width="16" y="${(112 - h.rain * 0.36).toFixed(1)}" height="${(h.rain * 0.36).toFixed(1)}" rx="3"><title>${esc(`${hour(h.time)} · ${h.rain}%`)}</title></rect>`).join('')}
          <path class="area" d="M${line}V76H14Z"></path><path d="M${line}"></path>
          ${every3((h, i) => `<circle cx="${x(i).toFixed(1)}" cy="${y(h.temp).toFixed(1)}" r="3"></circle><text x="${x(i).toFixed(1)}" y="${(y(h.temp) - 8).toFixed(1)}">${esc(degrees(h.temp))}</text><text class="hour" x="${x(i).toFixed(1)}" y="126">${esc(hour(h.time))}</text>`)}</svg>
        <p class="w-source">${placeButton(p.name)}<a href="https://open-meteo.com/" target="_blank" rel="noopener">Open-Meteo</a></p>`;
    });
  },
};

export const golden: Widget = {
  id: 'golden', icon: icons.sunLow, label: () => t('widgets.altin_mavi_saat'), size: 1, window: [300, 270],
  mount(host) {
    const draw = () => {
      const p = place();
      if (!p) {
        host.innerHTML = empty(t('weather.sehir_secin'), choose());
        return;
      }
      const now = new Date(), at = (height: number) => sunTimes(now, p.lat, p.lon, height);
      const [blue, edge, gold] = [at(-6), at(-4), at(6)];
      const rows: [string, string, Date | null, Date | null][] = [
        ['blue', t('widgets.mavi_saat'), blue.rise, edge.rise], ['gold', t('widgets.altin_saat'), edge.rise, gold.rise],
        ['gold', t('widgets.altin_saat'), gold.set, edge.set], ['blue', t('widgets.mavi_saat'), edge.set, blue.set],
      ];
      host.innerHTML = `<ul class="w-list w-golden">${rows.map(([kind, name, from, to]) => `<li class="${from && to && now >= from && now < to ? 'now' : ''}"><i class="${kind}"></i><span>${esc(name)}</span><b>${esc(time(from))} – ${esc(time(to))}</b></li>`).join('')}</ul>
        <p class="w-source">${placeButton(p.name)}</p>`;
    };
    const stops = [live(host, draw), every(60_000, draw)];
    return () => stops.forEach((s) => s());
  },
};
