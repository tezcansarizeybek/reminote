// Reading typed amounts of money: "1.250", "1.250,50", "1,250.50", "1 250,5" and "1234.5".

/** The amount, or null when it is not a number. A lone separator before exactly three digits groups thousands. */
export function parseMoney(text: string): number | null {
  let s = text.replace(/\s/g, '');
  if (!/^\d[\d.,]*$/.test(s)) return null;
  const comma = s.lastIndexOf(','), dot = s.lastIndexOf('.');
  if (comma >= 0 && dot >= 0) {
    const decimal = comma > dot ? ',' : '.';
    const [whole, cents, ...rest] = s.split(decimal);
    if (rest.length || !/^\d{1,3}([.,]\d{3})+$/.test(whole)) return null;
    s = `${whole.replace(/[.,]/g, '')}.${cents}`;
  } else if (/^[1-9]\d{0,2}([.,]\d{3})+$/.test(s)) s = s.replace(/[.,]/g, '');
  else s = s.replace(',', '.');
  const n = Number(s);
  return Number.isFinite(n) ? n : null;
}
