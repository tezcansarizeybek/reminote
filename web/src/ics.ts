// The agenda as a calendar file (iCalendar, RFC 5545) that Google, Apple and Outlook can read.
// No browser imports.

export type CalendarEvent = {
  id: string; title: string; start: string; wholeDay: boolean; repeat: string; minutes?: number;
  /** Minutes before the start; null: no alarm. */
  remind: number | null;
  where?: string;
};

const two = (n: number) => String(n).padStart(2, '0');
const day = (d: Date) => `${d.getFullYear()}${two(d.getMonth() + 1)}${two(d.getDate())}`;
const local = (d: Date) => `${day(d)}T${two(d.getHours())}${two(d.getMinutes())}00`;
const utc = (d: Date) => d.toISOString().replace(/[-:]|\.\d{3}/g, '');
const text = (s: string) => s.replace(/\\/g, '\\\\').replace(/;/g, '\\;').replace(/,/g, '\\,').replace(/\r?\n/g, '\\n');

/** Lines hold 75 bytes; longer ones go on after a line break and a space. */
export function foldLine(line: string): string {
  const size = (s: string) => new TextEncoder().encode(s).length;
  const out: string[] = [];
  let part = '';
  for (const c of line) {
    if (size(part + c) > (out.length ? 74 : 75)) {
      out.push(part);
      part = '';
    }
    part += c;
  }
  return [...out, part].join('\r\n ');
}

function rule(repeat: string, d: Date): string | null {
  const date = d.getDate();
  // A month without that day has it on its last one, as in the app.
  const last = date > 28 ? `;BYMONTHDAY=${Array.from({ length: date - 27 }, (_, i) => 28 + i).join(',')};BYSETPOS=-1` : '';
  switch (repeat) {
    case 'daily': return 'FREQ=DAILY';
    case 'weekdays': return 'FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR';
    case 'weekly': return 'FREQ=WEEKLY';
    case 'monthly': return `FREQ=MONTHLY${last}`;
    case 'yearly': return date === 29 && d.getMonth() === 1 ? 'FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=28,29;BYSETPOS=-1' : 'FREQ=YEARLY';
    default: return null;
  }
}

export function calendarFile(events: CalendarEvent[], now = new Date()): string {
  const lines = ['BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:-//Reminote//Agenda//TR', 'CALSCALE:GREGORIAN', 'METHOD:PUBLISH', 'X-WR-CALNAME:Reminote'];
  for (const e of events) {
    const start = new Date(e.start);
    if (!Number.isFinite(start.getTime())) continue;
    const end = new Date(start.getTime() + (e.minutes || 30) * 60_000);
    const repeats = rule(e.repeat, start);
    lines.push('BEGIN:VEVENT', `UID:${e.id}@reminote`, `DTSTAMP:${utc(now)}`, `SUMMARY:${text(e.title)}`);
    if (e.wholeDay) lines.push(`DTSTART;VALUE=DATE:${day(start)}`, `DTEND;VALUE=DATE:${day(new Date(start.getFullYear(), start.getMonth(), start.getDate() + 1))}`);
    // Without a zone a repeating event stays at nine on both sides of a clock change.
    else if (repeats) lines.push(`DTSTART:${local(start)}`, `DTEND:${local(end)}`);
    else lines.push(`DTSTART:${utc(start)}`, `DTEND:${utc(end)}`);
    if (repeats) lines.push(`RRULE:${repeats}`);
    if (e.where) lines.push(`CATEGORIES:${text(e.where)}`);
    if (e.wholeDay) lines.push('TRANSP:TRANSPARENT');
    if (e.remind !== null) {
      // A whole day starts at midnight, its reminder at the time of the record.
      const ahead = e.wholeDay ? e.remind - (start.getHours() * 60 + start.getMinutes()) : e.remind;
      lines.push('BEGIN:VALARM', 'ACTION:DISPLAY', `DESCRIPTION:${text(e.title)}`, `TRIGGER:${ahead > 0 ? '-' : ''}PT${Math.abs(ahead)}M`, 'END:VALARM');
    }
    lines.push('END:VEVENT');
  }
  lines.push('END:VCALENDAR');
  return lines.map(foldLine).join('\r\n') + '\r\n';
}
