// Weather for the place the user picked. Open-Meteo gets that place's rounded coordinates and nothing else:
// no account, no key. The last answer is kept on the device for when there is no network.

import { locale, t } from './i18n';
import { icons } from './icons';
import { esc, formDialog, val } from './ui';

export type Place = { name: string; lat: number; lon: number };
export type Weather = {
  at: number;
  now: { temp: number; feels: number; code: number; day: boolean; wind: number; humidity: number };
  hours: { time: string; temp: number; code: number; rain: number }[];
  days: { date: string; code: number; high: number; low: number; rain: number }[];
};

const PLACE = 'remi.place', CACHE = 'remi.weather';
const FRESH_MS = 30 * 60_000;
const changed = new EventTarget();

export function place(): Place | null {
  try {
    const p = JSON.parse(localStorage.getItem(PLACE) ?? 'null');
    return p && Number.isFinite(p.lat) && Number.isFinite(p.lon) ? p : null;
  } catch {
    return null;
  }
}

export function lastWeather(): Weather | null {
  const p = place();
  try {
    const saved = JSON.parse(localStorage.getItem(CACHE) ?? 'null');
    return p && saved?.lat === p.lat && saved?.lon === p.lon ? saved.weather : null;
  } catch {
    return null;
  }
}

/** Calls back when the place or the weather changes, here or in another window. */
export function onWeather(cb: () => void) {
  const stored = (e: StorageEvent) => { if (e.key === PLACE || e.key === CACHE) cb(); };
  changed.addEventListener('change', cb);
  addEventListener('storage', stored);
  return () => {
    changed.removeEventListener('change', cb);
    removeEventListener('storage', stored);
  };
}

async function answer(url: string) {
  const res = await fetch(url, { signal: AbortSignal.timeout(15_000), referrerPolicy: 'no-referrer' });
  if (!res.ok) throw new Error(`Weather ${res.status}`);
  return res.json();
}

let asking: Promise<void> | null = null;

/** Asks again when what is kept is old; widgets that want it at the same time share one request. */
export function refreshWeather(): Promise<void> {
  const p = place(), last = lastWeather();
  if (!p || (last && Date.now() - last.at < FRESH_MS)) return Promise.resolve();
  return (asking ??= load(p).finally(() => { asking = null; }));
}

async function load(p: Place) {
  const d = await answer('https://api.open-meteo.com/v1/forecast?' + new URLSearchParams({
    latitude: String(p.lat), longitude: String(p.lon), timezone: 'auto', forecast_days: '6',
    current: 'temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m,relative_humidity_2m',
    hourly: 'temperature_2m,weather_code,precipitation_probability',
    daily: 'weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max',
  }));
  const from = Math.max(0, d.hourly.time.findIndex((x: string) => x > d.current.time));
  const weather: Weather = {
    at: Date.now(),
    now: {
      temp: d.current.temperature_2m, feels: d.current.apparent_temperature, code: d.current.weather_code,
      day: !!d.current.is_day, wind: d.current.wind_speed_10m, humidity: d.current.relative_humidity_2m,
    },
    hours: d.hourly.time.slice(from, from + 12).map((time: string, i: number) => ({
      time, temp: d.hourly.temperature_2m[from + i], code: d.hourly.weather_code[from + i], rain: d.hourly.precipitation_probability[from + i] ?? 0,
    })),
    days: d.daily.time.map((date: string, i: number) => ({
      date, code: d.daily.weather_code[i], high: d.daily.temperature_2m_max[i], low: d.daily.temperature_2m_min[i], rain: d.daily.precipitation_probability_max[i] ?? 0,
    })),
  };
  // Another city may have been picked meanwhile.
  const now = place();
  if (now?.lat !== p.lat || now?.lon !== p.lon) return;
  localStorage.setItem(CACHE, JSON.stringify({ lat: p.lat, lon: p.lon, weather }));
  changed.dispatchEvent(new Event('change'));
}

const FAHRENHEIT = /-(US|LR|BS|BZ|KY|PW)\b/.test(navigator.language);
export const degrees = (celsius: number) => `${(Math.round(FAHRENHEIT ? celsius * 1.8 + 32 : celsius) || 0).toLocaleString(locale())}°`;

type Sky = 'clear' | 'partly' | 'cloudy' | 'fog' | 'drizzle' | 'rain' | 'snow' | 'storm';
/** The eight skies the WMO codes come down to. */
export function skyOf(code: number): Sky {
  if (code <= 1) return 'clear';
  if (code === 2) return 'partly';
  if (code === 3) return 'cloudy';
  if (code === 45 || code === 48) return 'fog';
  if (code >= 51 && code <= 57) return 'drizzle';
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return 'snow';
  if (code >= 95) return 'storm';
  return 'rain';
}
export const skyLabel = (code: number) => ({
  clear: t('weather.acik'), partly: t('weather.parcali_bulutlu'), cloudy: t('weather.bulutlu'), fog: t('weather.sisli'),
  drizzle: t('weather.ciseleme'), rain: t('weather.yagmurlu'), snow: t('weather.karli'), storm: t('weather.firtina'),
})[skyOf(code)];
export function skyIcon(code: number, day = true) {
  const sky = skyOf(code);
  const icon = { clear: day ? icons.sun : icons.moon, partly: day ? icons.cloudSun : icons.cloudMoon, cloudy: icons.cloud, fog: icons.fog, drizzle: icons.drizzle, rain: icons.rain, snow: icons.snow, storm: icons.storm }[sky];
  return `<span class="sky sky-${sky}${day ? '' : ' night'}">${icon}</span>`;
}

/** Asks for a city and keeps the one that is chosen. */
export function pickPlace() {
  const dlg = formDialog({
    title: t('weather.sehir_sec'),
    submitLabel: t('main.ara'),
    body: `<label class="field">${esc(t('weather.sehir'))}<input name="city" type="search" required maxlength="80" autocomplete="off" value="${esc(place()?.name ?? '')}"></label>
      <div class="place-list" role="status"></div>
      <p class="hint">${esc(t('weather.gizlilik'))}</p>`,
    onSubmit: (form) => {
      void search(val(form, 'city'));
      return false;
    },
  });
  const list = dlg.querySelector<HTMLElement>('.place-list')!;
  async function search(name: string) {
    list.textContent = '…';
    try {
      const { results = [] } = await answer('https://geocoding-api.open-meteo.com/v1/search?' + new URLSearchParams({ name, count: '6', language: locale().slice(0, 2) }));
      list.innerHTML = results.length ? '' : `<p>${esc(t('weather.sehir_yok'))}</p>`;
      for (const r of results) {
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'folder-choice';
        button.innerHTML = `${icons.mapPin}<span>${esc(r.name)}<small>${esc([r.admin1, r.country].filter((x) => x && x !== r.name).join(', '))}</small></span>`;
        button.addEventListener('click', () => {
          const round = (n: number) => Math.round(n * 100) / 100;
          localStorage.setItem(PLACE, JSON.stringify({ name: r.name, lat: round(r.latitude), lon: round(r.longitude) } satisfies Place));
          changed.dispatchEvent(new Event('change'));
          void refreshWeather().catch(() => {});
          dlg.close();
        });
        list.append(button);
      }
    } catch {
      list.innerHTML = `<p class="error">${esc(t('weather.alinamadi'))}</p>`;
    }
  }
}
