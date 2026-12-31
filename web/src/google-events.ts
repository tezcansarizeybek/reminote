// What Google Calendar's events become here. No browser imports, so it runs under node's tests.
import type { Repeat } from './recurrence';

export type GoogleEvent = {
  id: string;
  summary?: string;
  status?: string;
  location?: string;
  description?: string;
  eventType?: string;
  recurringEventId?: string;
  recurrence?: string[];
  start?: { date?: string; dateTime?: string };
  birthdayProperties?: { type?: string; contact?: string };
};

const DAYS = ['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA'];

export const isWholeDay = (e: GoogleEvent) => !e.start?.dateTime;
/** When it (first) takes place; whole days are kept at 09:00. */
export function startOf(e: GoogleEvent): Date | null {
  const d = new Date(e.start?.dateTime ?? `${e.start?.date}T09:00:00`);
  return Number.isFinite(d.getTime()) ? d : null;
}

/**
 * The repeat that stands for a series here, or null when none does (every other week, the second Sunday of
 * May, a series with an end or with days left out): those come in as single days.
 */
export function repeatOf(e: GoogleEvent): Repeat | null {
  const start = startOf(e);
  if (!start || e.recurrence?.length !== 1 || !e.recurrence[0].startsWith('RRULE:')) return null;
  const rule = new Map(e.recurrence[0].slice(6).split(';').map((p) => p.split('=') as [string, string]));
  const freq = rule.get('FREQ');
  const allowed = new Set(['FREQ', 'WKST', 'INTERVAL', 'BYDAY', 'BYMONTHDAY', 'BYMONTH']);
  if ([...rule.keys()].some((k) => !allowed.has(k)) || (rule.get('INTERVAL') ?? '1') !== '1') return null;
  const byDay = rule.get('BYDAY')?.split(',');
  const sameDate = (rule.get('BYMONTHDAY') ?? String(start.getDate())) === String(start.getDate())
    && (rule.get('BYMONTH') ?? String(start.getMonth() + 1)) === String(start.getMonth() + 1);
  if (freq === 'WEEKLY') {
    if (!byDay || (byDay.length === 1 && byDay[0] === DAYS[start.getDay()])) return 'weekly';
    return [...byDay].sort().join() === 'FR,MO,TH,TU,WE' ? 'weekdays' : null;
  }
  if (byDay) return null;
  if (freq === 'DAILY') return rule.has('BYMONTH') || rule.has('BYMONTHDAY') ? null : 'daily';
  if (freq === 'MONTHLY') return sameDate && !rule.has('BYMONTH') ? 'monthly' : null;
  return freq === 'YEARLY' && sameDate ? 'yearly' : null;
}

/** What a yearly day is about, from what Google says or else from its name. */
export function kindOf(e: GoogleEvent): 'birthday' | 'anniversary' | 'other' {
  const said = e.birthdayProperties?.type;
  if (said === 'birthday' || said === 'self') return 'birthday';
  if (said === 'anniversary') return 'anniversary';
  const name = (e.summary ?? '').toLocaleLowerCase('tr');
  if (/doğum ?günü|dogum ?gunu|birthday|geburtstag/.test(name)) return 'birthday';
  if (/yıl ?dönümü|yil ?donumu|anniversary/.test(name)) return 'anniversary';
  return 'other';
}

/** The key of an imported record. A contact's birthday has the same one from Contacts and from Calendar. */
export function keyOf(e: GoogleEvent): string {
  const { contact, type } = e.birthdayProperties ?? {};
  return contact && (type === 'birthday' || !type) ? `google:${contact}` : `google:event:${e.id}`;
}

/** Whether `source` is one day of this series, brought in on its own by an earlier version. */
export const isDayOf = (source: unknown, series: string) =>
  typeof source === 'string' && source.startsWith(`google:event:${series}_`);
