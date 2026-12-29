// Where the sun and the moon stand, worked out here so that it needs no network. No browser imports.

const RAD = Math.PI / 180, DAY = 86_400_000;
const J2000 = Date.UTC(2000, 0, 1, 12);

export type SunDay = { rise: Date | null; set: Date | null; noon: Date; /** Minutes between sunrise and sunset. */ length: number };

/**
 * Sunrise and sunset of a local calendar day, within about a minute; at the poles the sun may do neither.
 * With a `height` in degrees: when the sun passes it.
 */
export function sunTimes(day: Date, lat: number, lon: number, height = -0.833): SunDay {
  const noonUtc = Date.UTC(day.getFullYear(), day.getMonth(), day.getDate(), 12);
  const n = Math.round((noonUtc - J2000) / DAY) - lon / 360;
  const anomaly = (357.5291 + 0.98560028 * n) * RAD;
  const center = 1.9148 * Math.sin(anomaly) + 0.02 * Math.sin(2 * anomaly) + 0.0003 * Math.sin(3 * anomaly);
  const ecliptic = anomaly + (center + 180 + 102.9372) * RAD;
  const transit = J2000 + (n + 0.0053 * Math.sin(anomaly) - 0.0069 * Math.sin(2 * ecliptic)) * DAY;
  const tilt = Math.asin(Math.sin(ecliptic) * Math.sin(23.4397 * RAD));
  // The rim shows a little before the centre, and the air bends its light over the horizon.
  const cos = (Math.sin(height * RAD) - Math.sin(lat * RAD) * Math.sin(tilt)) / (Math.cos(lat * RAD) * Math.cos(tilt));
  if (cos > 1) return { rise: null, set: null, noon: new Date(transit), length: 0 };
  if (cos < -1) return { rise: null, set: null, noon: new Date(transit), length: 1440 };
  const half = (Math.acos(cos) / (2 * Math.PI)) * DAY;
  return { rise: new Date(transit - half), set: new Date(transit + half), noon: new Date(transit), length: Math.round((2 * half) / 60_000) };
}

const MONTH = 29.530588853;
const NEW_MOON = Date.UTC(2000, 0, 6, 18, 14);

/** Days since the new moon and how much of the disc is lit (0–1). Good to a few hours. */
export function moonAt(now: Date) {
  const age = ((((now.getTime() - NEW_MOON) / DAY) % MONTH) + MONTH) % MONTH;
  const lit = (1 - Math.cos((age / MONTH) * 2 * Math.PI)) / 2;
  /** 0 new, 1 crescent, 2 first quarter, 3 gibbous, 4 full, 5 gibbous, 6 last quarter, 7 crescent. */
  const phase = Math.round((age / MONTH) * 8) % 8;
  const next = (at: number) => new Date(now.getTime() + ((((at - age) % MONTH) + MONTH) % MONTH) * DAY);
  return { age, lit, phase, waxing: age < MONTH / 2, nextFull: next(MONTH / 2), nextNew: next(0) };
}

/** The lit part as an SVG path in a disc of radius 1 at the origin; the southern sky sees it mirrored. */
export function moonPath(lit: number, waxing: boolean, south = false) {
  const right = waxing !== south;
  const bulge = Math.abs(1 - 2 * lit).toFixed(3);
  // The outer edge from top to bottom, then back along the edge of the shadow.
  const outer = right ? 1 : 0;
  const inner = lit > 0.5 ? outer : 1 - outer;
  return `M0-1A1 1 0 0 ${outer} 0 1A${bulge} 1 0 0 ${inner} 0-1Z`;
}
