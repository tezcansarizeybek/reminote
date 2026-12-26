// Writes the open agenda to a calendar file. Only titles, times and boards go in, not the texts.
import { agendaItems } from './agenda';
import { offerFile } from './backup';
import { calendarFile, type CalendarEvent } from './ics';
import { t } from './i18n';
import type { Plan } from './planning';
import { loaded, type NoteDoc } from './sync';
import { asRemind } from './tasks';
import { toast } from './ui';

export async function exportAgenda() {
  const [notes, plans] = await Promise.all([loaded<NoteDoc>('notes'), loaded<Plan>('plans')]);
  const reminds = new Map<string, unknown>([...notes, ...plans].map((r) => [r.id, r.remind]));
  const events: CalendarEvent[] = agendaItems(notes, plans, false).flatMap((i) => (i.due ? [{
    id: i.id, title: i.title, start: i.due, wholeDay: i.wholeDay, repeat: i.repeat, minutes: i.estimate, remind: asRemind(reminds.get(i.id)), where: i.where,
  }] : []));
  if (!events.length) return toast(t('agenda.aktarilacak_yok'));
  await offerFile('reminote-ajanda.ics', calendarFile(events), 'text/calendar');
}
