// What the calculator, the unit converter and the year's progress work out. No browser imports.

/** The value of a sum like 2+3×(4−1)%, or null when it is not one. */
export function calculate(text: string): number | null {
  const tokens = text.replace(/,/g, '.').match(/\d+\.?\d*|\.\d+|[-+*/×÷−()%]|\S/g) ?? [];
  let at = 0;
  const take = (...what: string[]) => (what.includes(tokens[at]) ? tokens[at++] : null);
  const part = (): number => {
    if (take('-', '−')) return -part();
    if (take('+')) return part();
    let n: number;
    if (take('(')) {
      n = sum();
      // One left open at the end is closed by itself.
      if (!take(')') && at < tokens.length) return NaN;
    } else n = /^[\d.]+$/.test(tokens[at] ?? '') ? Number(tokens[at++]) : NaN;
    while (take('%')) n /= 100;
    return n;
  };
  const product = (): number => {
    let n = part();
    for (let op; (op = take('*', '×', '/', '÷'));) {
      const by = part();
      n = op === '*' || op === '×' ? n * by : n / by;
    }
    return n;
  };
  const sum = (): number => {
    let n = product();
    for (let op; (op = take('+', '-', '−'));) {
      const by = product();
      n = op === '+' ? n + by : n - by;
    }
    return n;
  };
  const n = sum();
  // 0.1 + 0.2 is 0.3 here.
  return at === tokens.length && Number.isFinite(n) ? Number(n.toPrecision(12)) : null;
}

/** Units that turn into each other: how much of the first one each is (temperatures aside). The names are Intl's. */
export const UNITS: Record<string, Record<string, number>> = {
  length: { meter: 1, kilometer: 1000, centimeter: 0.01, millimeter: 0.001, mile: 1609.344, yard: 0.9144, foot: 0.3048, inch: 0.0254 },
  mass: { kilogram: 1, gram: 0.001, pound: 0.45359237, ounce: 0.028349523125, stone: 6.35029318 },
  temperature: { celsius: 1, fahrenheit: 1 },
  volume: { liter: 1, milliliter: 0.001, gallon: 3.785411784, 'fluid-ounce': 0.0295735295625 },
  area: { acre: 4046.8564224, hectare: 10_000 },
  speed: { 'kilometer-per-hour': 1, 'mile-per-hour': 1.609344, 'meter-per-second': 3.6 },
  digital: { megabyte: 1, kilobyte: 0.001, gigabyte: 1000, terabyte: 1_000_000, megabit: 0.125 },
};
export const kindOf = (unit: string) => Object.keys(UNITS).find((k) => unit in UNITS[k]);
export function convert(n: number, from: string, to: string): number | null {
  const kind = kindOf(from);
  if (!kind || !(to in UNITS[kind])) return null;
  if (from === to) return n;
  if (kind === 'temperature') return from === 'celsius' ? n * 1.8 + 32 : (n - 32) / 1.8;
  return (n * UNITS[kind][from]) / UNITS[kind][to];
}

/** How much of the year, month, week and day has gone, 0–1. */
export function gone(now: Date, firstDay: number) {
  const [y, m, d] = [now.getFullYear(), now.getMonth(), now.getDate()];
  const share = (from: Date, to: Date) => (now.getTime() - from.getTime()) / (to.getTime() - from.getTime());
  const week = d - ((now.getDay() - firstDay + 7) % 7);
  return {
    year: share(new Date(y, 0, 1), new Date(y + 1, 0, 1)),
    month: share(new Date(y, m, 1), new Date(y, m + 1, 1)),
    week: share(new Date(y, m, week), new Date(y, m, week + 7)),
    day: share(new Date(y, m, d), new Date(y, m, d + 1)),
  };
}
