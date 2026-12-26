// Reads a day and time out of a task's title, in Turkish and English: "yarın 9'da dişçi",
// "cuma akşamı", "3 gün sonra", "15 ocak 14:30", "next monday at 5pm". No browser imports.

export type When = { due: Date; rest: string };

const WEEKDAYS: Record<string, number> = {
  pazartesi: 1, salı: 2, çarşamba: 3, perşembe: 4, cumartesi: 6, cuma: 5, pazar: 0,
  monday: 1, tuesday: 2, wednesday: 3, thursday: 4, friday: 5, saturday: 6, sunday: 0,
};
const MONTHS: Record<string, number> = {
  ocak: 0, şubat: 1, mart: 2, nisan: 3, mayıs: 4, haziran: 5, temmuz: 6, ağustos: 7, eylül: 8, ekim: 9, kasım: 10, aralık: 11,
  january: 0, february: 1, march: 2, april: 3, may: 4, june: 5, july: 6, august: 7, september: 8, october: 9, november: 10, december: 11,
  jan: 0, feb: 1, mar: 2, apr: 3, jun: 5, jul: 6, aug: 7, sep: 8, oct: 9, nov: 10, dec: 11,
};
const oneOf = (o: Record<string, number>) => Object.keys(o).sort((a, b) => b.length - a.length).join('|');
/** Turkish case endings: "yarına", "cumaya", "ocak'ta", "9'da". */
const END = "(?:['’]?(?:[yn]?[ae]|[dt][ae]))?";
const re = (body: string) => new RegExp(`(?<![\\p{L}\\p{N}])(?:${body})(?![\\p{L}\\p{N}])`, 'u');

const IN = re(`(\\d{1,3}) (dakika|dk|saat|gün|hafta|ay) sonra${END}|in (\\d{1,3}) (minutes?|hours?|days?|weeks?|months?)`);
const DAY = re(`bugün${END}|today|öbür gün${END}|yarın${END}|tomorrow`);
const WEEKDAY = re(`(?:(haftaya|gelecek|önümüzdeki|next)(?: hafta)? |bu |on |this )?(${oneOf(WEEKDAYS)})(?: günü${END}|${END})`);
const NEXT_WEEK = re('haftaya|gelecek hafta|next week');
const DATE = re(`(\\d{1,2})(?:st|nd|rd|th)? (${oneOf(MONTHS)})${END}(?: (\\d{4}))?|(${oneOf(MONTHS)}) (\\d{1,2})(?:st|nd|rd|th)?(?:,? (\\d{4}))?`);
const NUMERIC = re(`(\\d{1,2})[./](\\d{1,2})[./](\\d{4})${END}`);
const PART = re(`(sabah|öğleden sonra|öğlen|öğle|akşam|gece|morning|noon|afternoon|evening|tonight)(?:ları|leri|ı|i|a|e|ya|ye|in|ın)?`);
const CLOCK = re(`(?:saat |at )?(\\d{1,2}):(\\d{2})(?: ?(am|pm))?${END}|(?:saat |at )(\\d{1,2})(?:\\.(\\d{2}))?(?: ?(am|pm))?${END}|(\\d{1,2}) ?(am|pm)|(\\d{1,2})(?:\\.(\\d{2}))?['’][dt][ae]`);

const PART_HOUR: Record<string, number> = {
  sabah: 9, morning: 9, öğle: 12, öğlen: 12, noon: 12, 'öğleden sonra': 15, afternoon: 15, akşam: 19, evening: 19, gece: 22, tonight: 20,
};
const LATE = new Set(['öğleden sonra', 'afternoon', 'akşam', 'evening', 'gece', 'tonight']);

export function parseWhen(text: string, now = new Date()): When | null {
  // Same length as the text, so that what is found can be cut out of it.
  let left = [...text].map((c) => { const l = c.toLocaleLowerCase('tr'); return l.length === c.length ? l : c; }).join('');
  // "In 3 days": the Turkish small letter of I has no dot.
  left = left.replace(/(?<!\p{L})ı(?=n \d)/gu, 'i');
  let rest = text;
  const take = (pattern: RegExp) => {
    const m = pattern.exec(left);
    if (!m) return null;
    const gap = ' '.repeat(m[0].length);
    left = left.slice(0, m.index) + gap + left.slice(m.index + m[0].length);
    rest = rest.slice(0, m.index) + gap + rest.slice(m.index + m[0].length);
    return m;
  };
  const today = (days = 0) => new Date(now.getFullYear(), now.getMonth(), now.getDate() + days);
  const done = (due: Date): When => ({ due, rest: rest.replace(/\s+/g, ' ').replace(/^[\s,;:–-]+|[\s,;:–-]+$/g, '').trim() });
  /** A day that exists; without a year, the next time it comes. */
  const dated = (day: number, month: number, year?: string) => {
    const make = (y: number) => {
      const d = new Date(y, month, day);
      return d.getMonth() === month && d.getDate() === day ? d : null;
    };
    if (year) return make(Number(year));
    const d = make(now.getFullYear());
    return d && d < today() ? make(now.getFullYear() + 1) : d;
  };

  let day: Date | null = null;
  let m = take(IN);
  if (m) {
    const n = Number(m[1] ?? m[3]), unit = m[2] ?? m[4];
    if (/^(dakika|dk|minute)/.test(unit)) return done(new Date(now.getTime() + n * 60_000));
    if (/^(saat|hour)/.test(unit)) return done(new Date(now.getTime() + n * 3600_000));
    if (/^(ay|month)/.test(unit)) {
      const last = new Date(now.getFullYear(), now.getMonth() + n + 1, 0);
      day = new Date(last.getFullYear(), last.getMonth(), Math.min(now.getDate(), last.getDate()));
    } else day = today(/^(hafta|week)/.test(unit) ? n * 7 : n);
  }
  if (!day && (m = take(NUMERIC))) {
    day = dated(Number(m[1]), Number(m[2]) - 1, m[3]);
    if (!day) return null;
  }
  if (!day && (m = take(DATE))) {
    day = m[2] ? dated(Number(m[1]), MONTHS[m[2]], m[3]) : dated(Number(m[5]), MONTHS[m[4]], m[6]);
    if (!day) return null;
  }
  if (!day && (m = take(DAY))) day = today(/^(bugün|today)/.test(m[0]) ? 0 : /^öbür/.test(m[0]) ? 2 : 1);
  let sameDay = false;
  if (!day && (m = take(WEEKDAY))) {
    const wanted = WEEKDAYS[m[2]];
    const monday = (now.getDay() + 6) % 7;
    if (m[1]) day = today(7 - monday + ((wanted + 6) % 7));
    else {
      const ahead = (wanted - now.getDay() + 7) % 7;
      day = today(ahead);
      sameDay = !ahead;
    }
  }
  if (!day && take(NEXT_WEEK)) day = today(7);

  const clock = take(CLOCK);
  const part = take(PART)?.[1];
  if (!day && !clock && !part) return null;
  let hour = part ? PART_HOUR[part] : 9, minute = 0;
  if (clock) {
    hour = Number(clock[1] ?? clock[4] ?? clock[7] ?? clock[9]);
    minute = Number(clock[2] ?? clock[5] ?? clock[10] ?? 0);
    const half = clock[3] ?? clock[6] ?? clock[8];
    if (hour > 23 || minute > 59 || (half && (hour > 12 || !hour))) return null;
    if (half) hour = (hour % 12) + (half === 'pm' ? 12 : 0);
    // "akşam 8'de"; and nobody plans the dentist for three at night. 03:00 written out means it.
    else if (hour < 12 && ((part && LATE.has(part) && hour > 0) || (!part && hour >= 1 && hour <= 6 && !/^(saat |at )?0?\d:/.test(clock[0])))) hour += 12;
  }
  const due = day ?? today();
  due.setHours(hour, minute, 0, 0);
  if (due <= now && !day) due.setDate(due.getDate() + 1);
  if (due <= now && sameDay) due.setDate(due.getDate() + 7);
  return done(due);
}
