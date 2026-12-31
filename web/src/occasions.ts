// Birthdays, anniversaries and other yearly days, and bringing them (and calendar events) in from Google.
// An occasion is a repeating to-do: it reminds before the day and moves on to next year by itself,
// even when nobody ticks it.
import { t } from './i18n';
import { icons } from './icons';
import { defaultSpace, draft, remove, save, snapshot, watch, type NoteDoc } from './sync';
import { background, dialog, esc, formDialog, toast } from './ui';
import { repeatLabel } from './tasks';
import { browserGoogle, isTauri } from './tauri';
import { isDayOf, isWholeDay, keyOf, kindOf, repeatOf, startOf, type GoogleEvent } from './google-events';
import { nextOccurrence, type Repeat } from './recurrence';

type Kind = 'birthday' | 'anniversary' | 'other';
type Occasion = { type: Kind; name: string; month: number; day: number; year: number | null };
const EMOJI: Record<Kind, string> = { birthday: '🎂', anniversary: '💍', other: '⭐' };
/** The web OAuth client of the Firebase project (Google Cloud → Credentials). */
const GOOGLE_CLIENT = String(import.meta.env.VITE_GOOGLE_CLIENT_ID ?? '');

const pad = (n: number) => String(n).padStart(2, '0');

/** The next time the day comes round (today counts), at 09:00. 29 February falls on the 28th in other years. */
export function nextDate(month: number, day: number, from = new Date()): Date {
  const start = new Date(from.getFullYear(), from.getMonth(), from.getDate());
  for (let y = from.getFullYear(); ; y++) {
    const leap = new Date(y, 1, 29).getMonth() === 1;
    const d = new Date(y, month - 1, month === 2 && day === 29 && !leap ? 28 : day, 9, 0);
    if (d >= start) return d;
  }
}

function titleOf(o: Occasion, on: Date) {
  const age = o.year ? on.getFullYear() - o.year : null;
  const suffix = age && age > 0 ? ` (${o.type === 'birthday' ? t('occasions.yasina_giriyor', { p0: age }) : t('occasions.yil', { p0: age })})` : '';
  return `${EMOJI[o.type]} ${o.name}${suffix}`;
}

function occasionNote(o: Occasion, remind: number, extra: Partial<NoteDoc> = {}): NoteDoc {
  const on = nextDate(o.month, o.day);
  return draft<NoteDoc>('notes', {
    kind: 'todo', title: titleOf(o, on), due_at: on.toISOString(), repeat: 'yearly', remind,
    tags: [o.type === 'birthday' ? t('occasions.etiket_dogum_gunu') : t('occasions.etiket_ozel_gun')],
    occasion: o, _space: defaultSpace('notes'), ...extra,
  } as Partial<NoteDoc>);
}

const occasionOf = (n: NoteDoc) => (n.occasion && typeof n.occasion === 'object' ? (n.occasion as Occasion) : null);

/** The occasion's next day after the one its note stands at, with that year's title; null for other notes. */
export function nextOccasion(n: NoteDoc): { due_at: string; title: string } | null {
  const o = occasionOf(n);
  if (!o || !n.due_at) return null;
  const from = new Date(Math.max(Date.parse(n.due_at), Date.now()));
  // Ticked on (or before) its day: that day is done, so the search starts the day after.
  if (new Date(n.due_at).toDateString() === from.toDateString()) from.setDate(from.getDate() + 1);
  const on = nextDate(o.month, o.day, from);
  return { due_at: on.toISOString(), title: titleOf(o, on) };
}

/** Notes being moved on: every save shows the notes again, and each needs only one. */
const rolling = new Set<string>();
function roll(n: NoteDoc) {
  rolling.add(n.id);
  void background(save('notes', n)).finally(() => rolling.delete(n.id));
}

/** Days already past move on to next year (with the new age); runs whenever notes change. */
function rollOver(notes: NoteDoc[]) {
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  for (const n of notes) {
    if (rolling.has(n.id)) continue;
    // A calendar event that has passed is over: it should not wait as "late".
    if (typeof n.source === 'string' && n.source.startsWith('google:event:') && !n.is_done && n.due_at && new Date(n.due_at) < today) {
      // One of a series goes on to its next day instead.
      const next = n.repeat && n.repeat !== 'none' && !n.occasion ? nextOccurrence(n.due_at, n.repeat as Repeat, new Date(today.getTime() - 1), n.repeat_day) : null;
      if (!n.occasion) {
        roll(next ? { ...n, due_at: next } : { ...n, is_done: true });
        continue;
      }
    }
    const o = occasionOf(n);
    if (!o || !n.due_at || new Date(n.due_at) >= today) continue;
    const on = nextDate(o.month, o.day);
    roll({ ...n, due_at: on.toISOString(), is_done: false, title: titleOf(o, on) });
  }
}

let stopRoll: (() => void) | null = null;
export function startOccasions() {
  stopRoll?.();
  stopRoll = watch<NoteDoc>('notes', rollOver);
}
export function stopOccasions() {
  stopRoll?.();
  stopRoll = null;
}

const REMIND_CHOICES: [number, () => string][] = [
  [0, () => t('occasions.o_gun')],
  [1440, () => t('occasions.bir_gun_once')],
  [10080, () => t('occasions.bir_hafta_once')],
];

/** Birthday, anniversary or another yearly day. */
export function openOccasionEditor() {
  formDialog({
    title: t('occasions.ozel_gun_ekle'),
    body: `<label class="field">${t('occasions.ne')} <select name="type">
        <option value="birthday">🎂 ${esc(t('occasions.dogum_gunu'))}</option>
        <option value="anniversary">💍 ${esc(t('occasions.yil_donumu'))}</option>
        <option value="other">⭐ ${esc(t('occasions.diger'))}</option></select></label>
      <label class="field">${t('occasions.kimin_ne')} <input name="name" required maxlength="120" placeholder="${esc(t('occasions.ornek_annem'))}"></label>
      <label class="field">${t('occasions.tarih')} <input name="date" type="date" required></label>
      <label class="check-row"><input type="checkbox" name="noYear"> ${t('occasions.yili_bilmiyorum')}</label>
      <label class="field">${t('tasks.hatirlatici')} <select name="remind">${REMIND_CHOICES.map(([v, l]) => `<option value="${v}" ${v === 1440 ? 'selected' : ''}>${esc(l())}</option>`).join('')}</select></label>`,
    onSubmit: (form) => {
      const data = new FormData(form);
      const [y, m, d] = String(data.get('date')).split('-').map(Number);
      if (!m || !d) return;
      const o: Occasion = { type: String(data.get('type')) as Kind, name: String(data.get('name')).trim(), month: m, day: d, year: data.get('noYear') ? null : y || null };
      background(save('notes', occasionNote(o, Number(data.get('remind')))));
      toast(t('occasions.eklendi', { p0: o.name }));
    },
  });
}

// From Google: birthdays in Contacts, events in Calendar

type GisToken = { access_token?: string; error?: string };
declare const google: { accounts: { oauth2: { initTokenClient(o: { client_id: string; scope: string; callback: (r: GisToken) => void; error_callback?: (e: { type: string }) => void }): { requestAccessToken(): void } } } };

function loadGis(): Promise<void> {
  if (typeof google !== 'undefined' && google?.accounts?.oauth2) return Promise.resolve();
  return new Promise((resolve, reject) => {
    const s = document.createElement('script');
    s.src = 'https://accounts.google.com/gsi/client';
    s.onload = () => resolve();
    s.onerror = () => reject(new Error('gis'));
    document.head.append(s);
  });
}

/** A short-lived Google access token for read-only scopes; the user picks the account and agrees each time. */
async function googleToken(scopes: string[]): Promise<string> {
  if (isTauri) {
    const { access_token } = await browserGoogle(scopes);
    if (!access_token) throw new Error('denied');
    return access_token;
  }
  await loadGis();
  return new Promise((resolve, reject) => {
    const client = google.accounts.oauth2.initTokenClient({
      client_id: GOOGLE_CLIENT,
      scope: scopes.join(' '),
      callback: (r) => (r.access_token ? resolve(r.access_token) : reject(new Error(r.error ?? 'denied'))),
      error_callback: (e) => reject(new Error(e.type)),
    });
    client.requestAccessToken();
  });
}

async function getJson(url: string, token: string) {
  const res = await fetch(url, { headers: { Authorization: `Bearer ${token}` } });
  if (!res.ok) throw new Error(`google ${res.status}`);
  return res.json();
}

type Found = { key: string; label: string; detail: string; make: () => NoteDoc; /** Its single days from an earlier import, which it takes the place of. */ replaces?: NoteDoc[] };

const dayText = (o: Occasion) => `${pad(o.day)}.${pad(o.month)}${o.year ? `.${o.year}` : ''}`;

async function contactsBirthdays(token: string): Promise<Found[]> {
  const out: Found[] = [];
  let page = '';
  for (let i = 0; i < 10; i++) {
    const r = await getJson(`https://people.googleapis.com/v1/people/me/connections?personFields=names,birthdays,events&pageSize=1000${page ? `&pageToken=${page}` : ''}`, token);
    for (const p of r.connections ?? []) {
      const name = p.names?.[0]?.displayName;
      const date = (p.birthdays ?? []).map((b: { date?: { year?: number; month?: number; day?: number } }) => b.date).find((d: { month?: number; day?: number } | undefined) => d?.month && d?.day);
      if (!name) continue;
      (p.events ?? []).forEach((e: { type?: string; formattedType?: string; date?: { year?: number; month?: number; day?: number } }, i: number) => {
        if (!e.date?.month || !e.date.day) return;
        const anniversary = e.type === 'anniversary';
        const day: Occasion = { type: anniversary ? 'anniversary' : 'other', name: anniversary || !e.formattedType ? name : `${name} · ${e.formattedType}`, month: e.date.month, day: e.date.day, year: e.date.year ?? null };
        const id = `google:${p.resourceName}:${e.type ?? i}:${day.month}-${day.day}`;
        out.push({ key: id, label: `${EMOJI[day.type]} ${day.name}`, detail: dayText(day), make: () => occasionNote(day, 1440, { source: id } as Partial<NoteDoc>) });
      });
      if (!date) continue;
      const o: Occasion = { type: 'birthday', name, month: date.month, day: date.day, year: date.year ?? null };
      const key = `google:${p.resourceName}`;
      out.push({ key, label: `🎂 ${name}`, detail: dayText(o), make: () => occasionNote(o, 1440, { source: key } as Partial<NoteDoc>) });
    }
    page = r.nextPageToken ?? '';
    if (!page) break;
  }
  return out;
}

/** All of a query's events, page after page. */
async function listEvents(token: string, query: string): Promise<GoogleEvent[]> {
  const out: GoogleEvent[] = [];
  let page = '';
  for (let i = 0; i < 10; i++) {
    const r = await getJson(`https://www.googleapis.com/calendar/v3/calendars/primary/events?maxResults=2500&${query}${page ? `&pageToken=${encodeURIComponent(page)}` : ''}`, token);
    out.push(...(r.items ?? []));
    page = r.nextPageToken ?? '';
    if (!page) break;
  }
  return out.filter((e) => e.status !== 'cancelled' && e.summary);
}

/** Series come in once and repeat here; everything else as the single days of the next year. */
async function calendarEvents(token: string): Promise<Found[]> {
  const now = new Date();
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const from = `timeMin=${today.toISOString()}`;
  const to = new Date(today.getFullYear() + 1, today.getMonth(), today.getDate());
  const notes = snapshot<NoteDoc>('notes');
  const out: Found[] = [];
  const series = new Set<string>();
  const event = (e: GoogleEvent, start: Date, repeat: Repeat, day?: number) => draft<NoteDoc>('notes', {
    kind: 'todo', title: e.summary, content: [e.location, e.description].filter(Boolean).join('\n\n').slice(0, 4000),
    due_at: start.toISOString(), repeat, ...(day ? { repeat_day: day } : {}), remind: isWholeDay(e) ? 0 : 30, all_day: isWholeDay(e), source: keyOf(e), _space: defaultSpace('notes'),
  } as Partial<NoteDoc>);
  const when = (d: Date, e: GoogleEvent) => d.toLocaleString(undefined, isWholeDay(e) ? { dateStyle: 'medium' } : { dateStyle: 'medium', timeStyle: 'short' });
  for (const e of await listEvents(token, `singleEvents=false&${from}`)) {
    const first = startOf(e), repeat = repeatOf(e);
    if (!first || !repeat) continue;
    series.add(e.id);
    const replaces = notes.filter((n) => isDayOf(n.source, e.id));
    if (repeat === 'yearly' && isWholeDay(e)) {
      // The year of the first event is not always the year of birth, so no age is made up from it.
      const o: Occasion = { type: kindOf(e), name: e.summary!, month: first.getMonth() + 1, day: first.getDate(), year: null };
      out.push({ key: keyOf(e), label: `${EMOJI[o.type]} ${o.name}`, detail: `${dayText(o)} · ${repeatLabel('yearly')}`, replaces, make: () => occasionNote(o, 1440, { source: keyOf(e) } as Partial<NoteDoc>) });
      continue;
    }
    const next = first >= today ? first : new Date(nextOccurrence(first.toISOString(), repeat, new Date(today.getTime() - 1))!);
    out.push({ key: keyOf(e), label: `📅 ${e.summary}`, detail: `${when(next, e)} · ${repeatLabel(repeat)}`, replaces, make: () => event(e, next, repeat, repeat === 'monthly' || repeat === 'yearly' ? first.getDate() : undefined) });
  }
  for (const e of await listEvents(token, `singleEvents=true&orderBy=startTime&${from}&timeMax=${to.toISOString()}`)) {
    const start = startOf(e);
    if (!start || (e.recurringEventId && series.has(e.recurringEventId))) continue;
    out.push({ key: `google:event:${e.id}`, label: `📅 ${e.summary}`, detail: when(start, e), make: () => ({ ...event(e, start, 'none'), source: `google:event:${e.id}` }) });
  }
  return out;
}

/** Asks what to bring in, gets permission from Google, then shows what was found to pick from. */
export function openGoogleImport() {
  // Loaded now, so Google's window can open straight from the button press below.
  if (!isTauri) void loadGis().catch(() => {});
  formDialog({
    title: t('occasions.googledan_aktar'),
    body: `<p class="hint">${esc(t('occasions.google_aciklama'))}</p>
      <label class="check-row"><input type="checkbox" name="contacts" checked> ${esc(t('occasions.kisilerdeki_dogum_gunleri'))}</label>
      <label class="check-row"><input type="checkbox" name="calendar" checked> ${esc(t('occasions.takvim_etkinlikleri'))}</label>`,
    submitLabel: t('occasions.devam'),
    onSubmit: (form) => {
      const contacts = (form.elements.namedItem('contacts') as HTMLInputElement).checked;
      const calendar = (form.elements.namedItem('calendar') as HTMLInputElement).checked;
      if (!contacts && !calendar) return;
      void (async () => {
        const scopes = [
          ...(contacts ? ['https://www.googleapis.com/auth/contacts.readonly'] : []),
          ...(calendar ? ['https://www.googleapis.com/auth/calendar.readonly'] : []),
        ];
        let found: Found[] = [];
        try {
          const token = await googleToken(scopes);
          toast(t('admin.yukleniyor'));
          if (contacts) found.push(...(await contactsBirthdays(token)));
          if (calendar) found.push(...(await calendarEvents(token)));
        } catch (e) {
          const msg = (e as Error).message;
          toast(msg.includes('popup') || msg.includes('denied') || msg === 'access_denied' ? t('occasions.izin_verilmedi') : t('occasions.google_hatasi'));
          return;
        }
        const have = new Set(snapshot<NoteDoc>('notes').map((n) => String(n.source ?? '')).filter(Boolean));
        // A contact's birthday is in Contacts and in Calendar; the first, with the year, counts.
        found = found.filter((f) => !have.has(f.key) && have.add(f.key));
        if (!found.length) return toast(t('occasions.yeni_bir_sey_yok'));
        pickAndImport(found);
      })();
    },
  });
}

function pickAndImport(found: Found[]) {
  const dlg = dialog(`<form method="dialog" class="google-pick">
    <header><h2>${esc(t('occasions.bulunanlar', { p0: found.length }))}</h2></header>
    <label class="check-row all"><input type="checkbox" data-all checked> ${esc(t('fridge.tumu'))}</label>
    <ul>${found.map((f, i) => `<li><label class="check-row"><input type="checkbox" name="pick" value="${i}" checked><span>${esc(f.label)}</span><span class="muted">${esc(f.detail)}</span></label></li>`).join('')}</ul>
    <div class="foot"><button type="button" class="btn" data-close>${esc(t('ai.vazgec'))}</button><button class="btn primary">${icons.plus} ${esc(t('occasions.aktar'))}</button></div></form>`, 'wide');
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  dlg.querySelector<HTMLInputElement>('[data-all]')!.addEventListener('change', (e) => {
    dlg.querySelectorAll<HTMLInputElement>('input[name=pick]').forEach((c) => (c.checked = (e.target as HTMLInputElement).checked));
  });
  dlg.querySelector('form')!.addEventListener('submit', (e) => {
    e.preventDefault();
    const chosen = [...dlg.querySelectorAll<HTMLInputElement>('input[name=pick]:checked')].map((c) => found[Number(c.value)]);
    chosen.forEach((f) => background(save('notes', f.make()).then(() => { f.replaces?.forEach((n) => background(remove('notes', n.id, n))); })));
    dlg.close();
    toast(t('occasions.aktarildi', { p0: chosen.length }));
  });
}
