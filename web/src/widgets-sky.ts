// Clock, weather, sun and moon.

import { locale, t } from './i18n';
import { icons } from './icons';
import { moonAt, moonPath, sunTimes } from './sky';
import { esc } from './ui';
import { degrees, lastWeather, onWeather, pickPlace, place, refreshWeather, skyIcon, skyLabel } from './weather';
import { empty, every, type Widget } from './widget';

export const time = (d: Date | null) => d?.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' }) ?? '—';
export const choose = () => `<button type="button" class="btn small" data-place>${icons.mapPin}${esc(t('weather.sehir_sec'))}</button>`;
export const placeButton = (name: string) => `<button type="button" class="w-place" data-place title="${esc(t('weather.sehir_sec'))}">${icons.mapPin}${esc(name)}</button>`;

/** Dawn, day, dusk or night: by the sun where the user is, otherwise by the clock. */
export function partOfDay(now = new Date()): 'dawn' | 'day' | 'dusk' | 'night' {
  const p = place();
  const sun = p && sunTimes(now, p.lat, p.lon);
  const minutes = (d: Date) => d.getHours() * 60 + d.getMinutes();
  const rise = sun?.rise ? minutes(sun.rise) : 390, set = sun?.set ? minutes(sun.set) : 1140, at = minutes(now);
  if (at >= rise - 40 && at < rise + 70) return 'dawn';
  if (at >= set - 70 && at < set + 40) return 'dusk';
  return at >= rise && at < set ? 'day' : 'night';
}

export function greeting(now = new Date()) {
  const h = now.getHours();
  return h >= 5 && h < 12 ? t('home.gunaydin') : h >= 12 && h < 18 ? t('home.iyi_gunler') : h >= 18 && h < 23 ? t('home.iyi_aksamlar') : t('home.iyi_geceler');
}

/** The parts all three weather-aware widgets need: the place button, and drawing again on news. */
export function live(host: HTMLElement, draw: () => void) {
  const click = (e: Event) => { if ((e.target as Element).closest('[data-place]')) pickPlace(); };
  host.addEventListener('click', click);
  const ask = () => void refreshWeather().catch(() => host.classList.add('stale'));
  draw();
  ask();
  const stops = [onWeather(() => { host.classList.remove('stale'); draw(); ask(); }), every(10 * 60_000, ask)];
  return () => {
    stops.forEach((s) => s());
    host.removeEventListener('click', click);
  };
}

export const clock: Widget = {
  id: 'clock', icon: icons.timer, label: () => t('widgets.saat'), size: 3, start: true, window: [420, 190], bare: true,
  mount(host) {
    host.innerHTML = `<div class="w-clock"><div class="w-stars" aria-hidden="true"></div><div><strong></strong><span data-date></span></div><div class="w-clock-sky"></div></div>`;
    const root = host.querySelector<HTMLElement>('.w-clock')!;
    const strong = host.querySelector('strong')!, date = host.querySelector('[data-date]')!, sky = host.querySelector<HTMLElement>('.w-clock-sky')!;
    const tick = () => {
      const now = new Date(), text = time(now);
      if (strong.textContent === text) return;
      strong.textContent = text;
      date.textContent = now.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
      root.dataset.part = partOfDay(now);
    };
    const draw = () => {
      const w = lastWeather(), p = place();
      sky.innerHTML = w && p ? `${skyIcon(w.now.code, w.now.day)}<div><b>${degrees(w.now.temp)}</b><small>${esc(p.name)} · ${esc(skyLabel(w.now.code))}</small></div>` : '';
      root.dataset.part = partOfDay();
    };
    const stops = [live(host, draw), every(1000, tick)];
    tick();
    return () => stops.forEach((s) => s());
  },
};

export const weather: Widget = {
  id: 'weather', icon: icons.cloudSun, label: () => t('widgets.hava'), size: 1, start: true, window: [320, 410],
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
      const hour = (iso: string) => new Date(iso).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
      const lows = w.days.map((d) => d.low), highs = w.days.map((d) => d.high);
      const min = Math.min(...lows), range = Math.max(1, Math.max(...highs) - min);
      host.innerHTML = `<div class="w-now">${skyIcon(w.now.code, w.now.day)}<div><b>${degrees(w.now.temp)}</b><span>${esc(skyLabel(w.now.code))}</span></div>
          <div class="w-now-more">${placeButton(p.name)}<small>${esc(t('weather.hissedilen', { p0: degrees(w.now.feels) }))}</small>
          <small>${icons.wind}${Math.round(w.now.wind)} km/h ${icons.droplets}${Math.round(w.now.humidity)}%</small></div></div>
        <ol class="w-hours">${w.hours.filter((_, i) => i % 2 === 0).map((h) => `<li><small>${esc(hour(h.time))}</small>${skyIcon(h.code, isDay(h.time, p.lat, p.lon))}<b>${degrees(h.temp)}</b>${h.rain >= 20 ? `<small class="w-rain">${h.rain}%</small>` : ''}</li>`).join('')}</ol>
        <ul class="w-days">${w.days.slice(1).map((d) => `<li><span>${esc(new Date(`${d.date}T12:00`).toLocaleDateString(locale(), { weekday: 'short' }))}</span>${skyIcon(d.code)}
          <small class="w-rain">${d.rain >= 20 ? `${d.rain}%` : ''}</small><small>${degrees(d.low)}</small>
          <i><i style="inset-inline:${(((d.low - min) / range) * 100).toFixed(0)}% ${(100 - ((d.high - min) / range) * 100).toFixed(0)}%"></i></i><b>${degrees(d.high)}</b></li>`).join('')}</ul>
        <p class="w-source"><span class="w-stale">${esc(t('weather.eski', { p0: time(new Date(w.at)) }))}</span><a href="https://open-meteo.com/" target="_blank" rel="noopener">Open-Meteo</a></p>`;
    });
  },
};

/** `iso` is the place's own clock, which may not be this device's. */
function isDay(iso: string, lat: number, lon: number) {
  const day = new Date(iso);
  const sun = sunTimes(day, lat, lon);
  if (!sun.rise || !sun.set) return sun.length > 0;
  const solar = (day.getHours() + day.getMinutes() / 60 - 12) * 60;
  // Clocks and the sun differ by up to an hour or so; the icon only has to look right.
  return Math.abs(solar) < sun.length / 2 + 30;
}

export const sun: Widget = {
  id: 'sun', icon: icons.sunrise, label: () => t('widgets.gunes'), size: 1, start: true, window: [300, 290],
  mount(host) {
    const draw = () => {
      const p = place();
      if (!p) {
        host.innerHTML = empty(t('weather.sehir_secin'), choose());
        return;
      }
      const now = new Date(), s = sunTimes(now, p.lat, p.lon);
      const before = sunTimes(new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1), p.lat, p.lon);
      const change = s.length - before.length;
      const share = s.rise && s.set ? (now.getTime() - s.rise.getTime()) / (s.set.getTime() - s.rise.getTime()) : s.length ? 0.5 : -1;
      const up = share >= 0 && share <= 1;
      const angle = Math.PI * (1 - Math.min(1, Math.max(0, share)));
      const x = 100 + 84 * Math.cos(angle), y = 92 - 76 * Math.sin(angle);
      host.innerHTML = `<svg class="w-sun${up ? ' up' : ''}" viewBox="0 0 200 104" aria-hidden="true">
          <path class="arc" d="M16 92A84 76 0 0 1 184 92" pathLength="100"></path>
          <path class="done" d="M16 92A84 76 0 0 1 184 92" pathLength="100" stroke-dasharray="${(Math.min(1, Math.max(0, share)) * 100).toFixed(1)} 200"></path>
          <line x1="4" x2="196" y1="92" y2="92"></line>${up ? `<circle class="glow" cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="13"></circle><circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="7"></circle>` : ''}</svg>
        <div class="w-sun-times"><span>${icons.sunrise}<b>${esc(time(s.rise))}</b><small>${esc(t('weather.gun_dogumu'))}</small></span>
          <span class="mid"><b>${esc(t('tasks.sa_dk', { p0: Math.floor(s.length / 60), p1: s.length % 60 }))}</b><small>${esc(t('weather.gunduz'))}${change ? ` · ${change > 0 ? '+' : '−'}${esc(t('tasks.dk', { p0: Math.abs(change) }))}` : ''}</small></span>
          <span>${icons.sunset}<b>${esc(time(s.set))}</b><small>${esc(t('weather.gun_batimi'))}</small></span></div>
        <p class="w-source">${placeButton(p.name)}</p>`;
    };
    const stops = [live(host, draw), every(60_000, draw)];
    return () => stops.forEach((s) => s());
  },
};

export const moon: Widget = {
  id: 'moon', icon: icons.moon, label: () => t('widgets.ay'), size: 1, window: [280, 190],
  mount(host) {
    const draw = () => {
      const m = moonAt(new Date());
      const names = [t('moon.yeni_ay'), t('moon.hilal'), t('moon.ilk_dordun'), t('moon.siskin_ay'), t('moon.dolunay'), t('moon.siskin_ay'), t('moon.son_dordun'), t('moon.hilal')];
      const day = (d: Date) => d.toLocaleDateString(locale(), { day: 'numeric', month: 'long' });
      host.innerHTML = `<div class="w-moon"><svg viewBox="-1.1 -1.1 2.2 2.2" aria-hidden="true"><circle r="1"></circle><path d="${moonPath(m.lit, m.waxing, (place()?.lat ?? 1) < 0)}"></path></svg>
        <div><b>${esc(names[m.phase])}</b><span>${esc(t('moon.aydinlik', { p0: Math.round(m.lit * 100) }))}</span>
        <small>${esc(t('moon.dolunay'))}: ${esc(day(m.nextFull))}</small><small>${esc(t('moon.yeni_ay'))}: ${esc(day(m.nextNew))}</small></div></div>`;
    };
    draw();
    const stops = [every(30 * 60_000, draw), onWeather(draw)];
    return () => stops.forEach((s) => s());
  },
};
