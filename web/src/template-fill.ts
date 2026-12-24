// Placeholders a note template may contain, filled in when a note is made from it.
// Turkish names are the canonical ones; the English names work too.

/** ISO 8601 week number (weeks start on Monday, week 1 holds the first Thursday). */
export function isoWeek(date: Date) {
  const d = new Date(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()));
  const day = d.getUTCDay() || 7;
  d.setUTCDate(d.getUTCDate() + 4 - day);
  const yearStart = Date.UTC(d.getUTCFullYear(), 0, 1);
  return Math.ceil(((d.getTime() - yearStart) / 86400000 + 1) / 7);
}

const NAMES: Record<string, 'date' | 'time' | 'day' | 'week'> = {
  tarih: 'date', date: 'date',
  saat: 'time', time: 'time',
  gun: 'day', 'gün': 'day', day: 'day',
  hafta: 'week', week: 'week',
};

/** Replaces {{tarih}}, {{saat}}, {{gun}} and {{hafta}} (any case, spaces allowed inside the braces). */
export function fillPlaceholders(text: string, now: Date, locale: string) {
  const values = {
    date: () => now.toLocaleDateString(locale, { day: 'numeric', month: 'long', year: 'numeric' }),
    time: () => now.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' }),
    day: () => now.toLocaleDateString(locale, { weekday: 'long' }),
    week: () => new Intl.NumberFormat(locale, { useGrouping: false }).format(isoWeek(now)),
  };
  return text.replace(/\{\{\s*([\p{L}]+)\s*\}\}/gu, (match, name: string) => {
    const kind = NAMES[name.toLocaleLowerCase('tr')];
    return kind ? values[kind]() : match;
  });
}
