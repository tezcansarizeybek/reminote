// Day counters: how long since a date (or until one), live, with the next round number
// or anniversary coming up.

import './counters.css';
import { asColor, colorClass, readSwatch, swatches } from './colors';
import { calendarDays, counterAlerts, formatUnit, nextMilestone, parseMoment, span, type CounterRemind, type Milestone } from './elapsed';
import { locale, t } from './i18n';
import { icons } from './icons';
import { basicActions, bindRecordMenu, recordMenuButton, type MenuAction } from './record-menu';
import { routes } from './routes';
import { draft, save, snapshot, watch, type Doc } from './sync';
import { background, esc, formDialog, toLocalInput, val } from './ui';
import { empty } from './widget';

export type Counter = Doc & {
  title: string;
  /** Local 'YYYY-MM-DD', or 'YYYY-MM-DDTHH:MM' with a time. */
  date: string;
  /** Set when saved; what is shown follows the clock, so a countdown turns into "since" once it passes. */
  direction: 'since' | 'until';
  emoji: string;
  color: string;
  pinned: boolean;
  /** Days before the day or the next milestone, or 'daily'; null (and older records): no reminder. */
  remind?: CounterRemind;
  /** 'HH:MM' */
  remind_time?: string;
};

const EMOJIS = ['🎂', '💍', '❤️', '👶', '🏠', '✈️', '🎓', '💼', '🚭', '🏋️', '🎉', '🐶'];

const asCounter = (d: Doc): Counter => ({ title: '', date: '', direction: 'since', emoji: '', color: 'default', pinned: false, ...d }) as Counter;

const REMIND_CHOICES: CounterRemind[] = [null, 0, 1, 3, 7, 'daily'];
const remindOf = (c: Counter): CounterRemind => (REMIND_CHOICES.includes(c.remind ?? null) ? c.remind ?? null : null);
const remindTime = (c: Counter) => (/^\d{2}:\d{2}$/.test(c.remind_time ?? '') ? c.remind_time! : '09:00');
const remindLabel = (r: CounterRemind) =>
  (r === null ? t('tasks.hatirlatma_yok') : r === 'daily' ? t('tasks.her_gun') : r === 0 ? t('counters.gununde') : t('tasks.gun_once', { p0: r }));

const hasTime = (c: Counter) => c.date.includes('T');
const directionAt = (at: Date, now: Date): Counter['direction'] => (at > now ? 'until' : 'since');
const number = (n: number) => n.toLocaleString(locale());

function dateText(c: Counter, at: Date) {
  return at.toLocaleString(locale(), hasTime(c)
    ? { day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit' }
    : { day: 'numeric', month: 'long', year: 'numeric', weekday: 'short' });
}

function milestoneText(m: Milestone) {
  const what = m.kind === 'days' ? t('counters.n_gun_kilometre', { p0: number(m.n) })
    : m.kind === 'months' ? t('counters.n_ay_kilometre', { p0: m.n })
    : t('counters.n_yil_donumu', { p0: m.n });
  const when = new Intl.RelativeTimeFormat(locale(), { numeric: 'auto' }).format(m.inDays, 'day');
  return t('counters.kilometre_tasi_satiri', { p0: what, p1: when });
}

/** What sorts a counter: days to its next milestone, or to the date it counts down to. */
function soonest(c: Counter, now: Date) {
  const at = parseMoment(c.date);
  if (!at) return Infinity;
  if (at > now) return calendarDays(now, at);
  return nextMilestone(at, now)?.inDays ?? Infinity;
}

/** The parts that change with the clock: the big number, the breakdown and the next milestone. */
function live(c: Counter, now: Date, compact = false) {
  const at = parseMoment(c.date);
  if (!at) return `<div class="counter-big">—</div>`;
  const dir = directionAt(at, now);
  const s = span(at, now);
  const lang = locale();
  const lines: string[] = [];
  let big: string;
  const today = !hasTime(c) && calendarDays(at, now) === 0;
  if (today) {
    big = t('tasks.bugun');
  } else if (s.totalDays < 2) {
    const hours = s.days * 24 + s.hours;
    const parts = [hours ? formatUnit(hours, 'hour', lang, 'short') : '', formatUnit(s.minutes, 'minute', lang, 'short')];
    if (dir === 'until') parts.push(formatUnit(s.seconds, 'second', lang, 'short'));
    big = parts.filter(Boolean).join(' ');
  } else {
    big = formatUnit(s.totalDays, 'day', lang);
    const ymd = [
      s.years ? formatUnit(s.years, 'year', lang) : '',
      s.months ? formatUnit(s.months, 'month', lang) : '',
      s.days ? formatUnit(s.days, 'day', lang) : '',
    ].filter(Boolean).join(' ');
    if ((s.years || s.months) && ymd) lines.push(ymd);
    if (!compact && s.totalDays >= 7) {
      const rest = s.totalDays % 7;
      lines.push(`${formatUnit(Math.floor(s.totalDays / 7), 'week', lang)}${rest ? ` ${formatUnit(rest, 'day', lang)}` : ''}`);
    }
  }
  const label = today ? '' : dir === 'since' ? t('counters.gecti') : t('counters.kaldi');
  const m = dir === 'since' ? nextMilestone(at, now) : null;
  return `<div class="counter-big"><span class="counter-number">${esc(big)}</span> <span class="counter-dir">${esc(label)}</span></div>
    ${lines.length ? `<div class="counter-breakdown">${lines.map((l) => `<span>${esc(l)}</span>`).join('')}</div>` : ''}
    ${m && !compact ? `<div class="counter-milestone${m.inDays === 0 ? ' today' : ''}">${icons.flag}<span>${esc(milestoneText(m))}</span></div>` : ''}`;
}

function card(c: Counter, now: Date) {
  const at = parseMoment(c.date);
  const dir = at ? directionAt(at, now) : 'since';
  return `<article class="counter ${colorClass(c.color)}${c.pinned ? ' pinned' : ''} ${dir}" data-id="${c.id}" tabindex="0">
    <div class="counter-head">
      ${c.emoji ? `<span class="counter-emoji" aria-hidden="true">${esc(c.emoji)}</span>` : ''}
      <h3 class="counter-title">${esc(c.title)}</h3>
      ${remindOf(c) !== null ? `<span class="counter-bell" title="${esc(`${remindLabel(remindOf(c))} · ${remindTime(c)}`)}">${icons.bell}</span>` : ''}
      ${c.pinned ? `<span class="counter-pin" title="${esc(t('counters.sabitlendi'))}">${icons.pin}</span>` : ''}
      ${recordMenuButton()}
    </div>
    <div class="counter-live" data-live aria-live="off">${live(c, now)}</div>
    <div class="counter-date">${at ? esc(dir === 'since' ? t('counters.tarihinden_beri', { p0: dateText(c, at) }) : t('counters.tarihine_kadar', { p0: dateText(c, at) })) : ''}</div>
  </article>`;
}

/** Refreshes the live parts of every counter in `root` that changed. */
function tick(root: HTMLElement, find: (id: string) => Counter | undefined, compact = false) {
  const now = new Date();
  root.querySelectorAll<HTMLElement>('[data-id]').forEach((el) => {
    const c = find(el.dataset.id!);
    const box = el.querySelector<HTMLElement>('[data-live]');
    if (!c || !box) return;
    const html = live(c, now, compact);
    if (box.dataset.html !== html) {
      box.innerHTML = html;
      box.dataset.html = html;
    }
  });
}

// Editing

export function openCounterEditor(existing?: Counter) {
  const c = existing ?? asCounter(draft('counters', { date: toLocalInput(new Date().toISOString(), true) }));
  const [day, time] = c.date.split('T');
  const dlg = formDialog({
    title: existing ? t('counters.sayaci_duzenle') : t('counters.yeni_sayac'),
    body: `<div class="form-grid counter-form">
      <label class="field full">${t('counters.baslik')}<input name="title" required maxlength="80" value="${esc(c.title)}" placeholder="${esc(t('counters.orn_sigarayi_biraktim'))}"></label>
      <div class="field full">${t('habits.simge')}
        <div class="counter-emoji-row">
          <input name="emoji" maxlength="8" value="${esc(c.emoji)}" aria-label="${esc(t('habits.simge'))}" class="counter-emoji-input">
          ${EMOJIS.map((e) => `<button type="button" class="counter-emoji-pick" data-emoji="${e}" aria-label="${e}">${e}</button>`).join('')}
        </div>
      </div>
      <label class="field">${t('counters.tarih')}<input name="day" type="date" required value="${esc(day ?? '')}"></label>
      <label class="field">${t('counters.saat_istege_bagli')}<input name="time" type="time" value="${esc(time ?? '')}"></label>
      <p class="hint full counter-preview" role="status"></p>
      <label class="field">${t('tasks.hatirlatici')}<select name="remind">${REMIND_CHOICES.map((r) =>
        `<option value="${r ?? ''}" ${r === remindOf(c) ? 'selected' : ''}>${esc(remindLabel(r))}</option>`).join('')}</select></label>
      <label class="field" data-remind-time>${t('habits.saat')}<input name="remind_time" type="time" value="${esc(remindTime(c))}"></label>
      <p class="hint full counter-remind-hint">${t('counters.hatirlatma_ipucu')}</p>
      <label class="full counter-pin-field"><input type="checkbox" name="pinned" ${c.pinned ? 'checked' : ''}> ${t('counters.ana_sayfaya_sabitle')}</label>
      <div class="field full">${t('colors.renk')}${swatches(c.color)}</div>
    </div>`,
    onSubmit: (form) => {
      const title = val(form, 'title');
      const date = moment(form);
      const at = date && parseMoment(date);
      if (!title || !at) return false;
      background(save('counters', {
        ...c,
        title,
        date,
        direction: directionAt(at, new Date()),
        emoji: val(form, 'emoji'),
        remind: readRemind(form),
        remind_time: val(form, 'remind_time') || '09:00',
        color: asColor(readSwatch(form)),
        pinned: (form.elements.namedItem('pinned') as HTMLInputElement).checked,
      }));
    },
  });
  const form = dlg.querySelector('form')!;
  const preview = form.querySelector<HTMLElement>('.counter-preview')!;
  // Both readings, so it's clear which way the counter will run.
  const update = () => {
    const remind = readRemind(form);
    form.querySelector('[data-remind-time]')!.classList.toggle('hidden', remind === null);
    form.querySelector('.counter-remind-hint')!.classList.toggle('hidden', typeof remind !== 'number');
    const at = parseMoment(moment(form) ?? '');
    if (!at) {
      preview.textContent = '';
      return;
    }
    const now = new Date();
    const days = calendarDays(now, at);
    const rel = new Intl.RelativeTimeFormat(locale(), { numeric: 'auto' }).format(days, 'day');
    preview.textContent = `${rel} · ${at > now ? t('counters.geri_sayim_olarak_sayilir') : t('counters.gecen_sure_olarak_sayilir')}`;
  };
  form.addEventListener('input', update);
  update();
  form.addEventListener('click', (e) => {
    const pick = (e.target as Element).closest<HTMLElement>('[data-emoji]');
    if (pick) (form.elements.namedItem('emoji') as HTMLInputElement).value = pick.dataset.emoji!;
  });
}

const readRemind = (form: HTMLFormElement): CounterRemind => {
  const v = val(form, 'remind');
  return v === '' ? null : v === 'daily' ? v : Number(v);
};

function moment(form: HTMLFormElement) {
  const day = val(form, 'day');
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day)) return null;
  const time = val(form, 'time');
  return /^\d{2}:\d{2}$/.test(time) ? `${day}T${time}` : day;
}

function actions(c: Counter): MenuAction[] {
  const [edit, del] = basicActions('counters', c, openCounterEditor);
  return [
    edit,
    {
      label: c.pinned ? t('counters.sabitlemeyi_kaldir') : t('counters.ana_sayfaya_sabitle'),
      icon: c.pinned ? icons.pinOff : icons.pin,
      hint: 'P',
      run: () => background(save('counters', { ...c, pinned: !c.pinned })),
    },
    del,
  ];
}

const ordered = (list: Counter[], now: Date) =>
  [...list].sort((a, b) => Number(b.pinned) - Number(a.pinned) || soonest(a, now) - soonest(b, now) || a.title.localeCompare(b.title, locale()));

// Screen

routes['counters'] = (host, ctx) => {
  let counters: Counter[] = [];
  host.innerHTML = `
    <div class="page-head">
      <h2 class="module-heading">${icons.hourglass}${esc(t('nav.gun_sayaclari'))}</h2>
      <button type="button" class="btn primary" id="addCounter">${icons.plus}<span>${esc(t('counters.yeni_sayac'))}</span></button>
    </div>
    <div id="counterGrid"></div>`;
  const grid = host.querySelector<HTMLElement>('#counterGrid')!;
  const find = (id: string) => counters.find((c) => c.id === id);

  const render = () => {
    const now = new Date();
    const q = ctx.query().toLocaleLowerCase(locale());
    const shown = ordered(counters, now).filter((c) => !q || c.title.toLocaleLowerCase(locale()).includes(q));
    if (!counters.length) {
      grid.innerHTML = `<div class="empty counter-empty">${icons.hourglass}<p>${esc(t('counters.henuz_sayac_yok'))}</p>
        <button type="button" class="btn primary" data-add>${esc(t('counters.ilk_sayaci_ekle'))}</button></div>`;
      return;
    }
    grid.innerHTML = shown.length
      ? `<div class="counter-grid">${shown.map((c) => card(c, now)).join('')}</div>`
      : `<div class="empty">${esc(t('counters.eslesen_sayac_yok'))}</div>`;
  };

  bindRecordMenu(grid, 'counters', find, openCounterEditor, actions);
  grid.addEventListener('click', (e) => {
    if ((e.target as Element).closest('[data-add]')) return openCounterEditor();
    const c = find((e.target as Element).closest<HTMLElement>('[data-id]')?.dataset.id ?? '');
    if (c) openCounterEditor(c);
  });
  host.querySelector('#addCounter')!.addEventListener('click', () => openCounterEditor());

  const stop = watch('counters', (docs) => {
    counters = docs.map(asCounter);
    render();
  });
  let day = new Date().toDateString();
  const clock = window.setInterval(() => {
    // The order can change when a day passes; otherwise only the numbers move.
    if (new Date().toDateString() !== day) {
      day = new Date().toDateString();
      render();
    } else tick(grid, find);
  }, 1000);
  return {
    stop: () => {
      stop();
      clearInterval(clock);
    },
    refresh: render,
    searchPlaceholder: t('counters.sayaclarda_ara'),
  };
};

// Home screen

/** Pinned counters as small live cards for the home screen. Returns a cleanup. */
export function mountPinnedCounters(host: HTMLElement): () => void {
  let pinned: Counter[] = [];
  const find = (id: string) => pinned.find((c) => c.id === id);
  const render = () => {
    const now = new Date();
    host.innerHTML = pinned.length
      ? `<section class="counter-strip" aria-label="${esc(t('nav.gun_sayaclari'))}">${ordered(pinned, now).map((c) => {
        const at = parseMoment(c.date);
        const m = at && at <= now ? nextMilestone(at, now) : null;
        return `<a class="counter-mini ${colorClass(c.color)}" href="#/counters" data-id="${c.id}">
          <span class="counter-mini-title">${c.emoji ? `<span aria-hidden="true">${esc(c.emoji)}</span>` : ''}${esc(c.title)}</span>
          <span class="counter-live" data-live>${live(c, now, true)}</span>
          ${m ? `<span class="counter-mini-next${m.inDays === 0 ? ' today' : ''}">${esc(milestoneText(m))}</span>` : ''}
        </a>`;
      }).join('')}</section>`
      : empty(t('widgets.sayac_sabitle'));
  };
  const stop = watch('counters', (docs) => {
    pinned = docs.map(asCounter).filter((c) => c.pinned);
    render();
  });
  let day = new Date().toDateString();
  const clock = window.setInterval(() => {
    if (new Date().toDateString() !== day) {
      day = new Date().toDateString();
      render();
    } else tick(host, find, true);
  }, 1000);
  return () => {
    stop();
    clearInterval(clock);
    host.innerHTML = '';
  };
}

/** What rings for counters with a reminder: before their day, before milestones, or every day. */
export function counterReminders(now = new Date()): { key: string; at: number; title: string; body: string; href: string }[] {
  return snapshot('counters').map(asCounter).flatMap((c) => {
    const start = parseMoment(c.date);
    const remind = remindOf(c);
    if (!start || remind === null) return [];
    const title = `${c.emoji ? `${c.emoji} ` : ''}${c.title}`;
    return counterAlerts(c.date, remind, remindTime(c), now).map((a) => {
      const days = calendarDays(start, a.at);
      const body = a.milestone ? milestoneText(a.milestone)
        : a.kind === 'day' ? `${new Intl.RelativeTimeFormat(locale(), { numeric: 'auto' }).format(Number(remind), 'day')} · ${dateText(c, start)}`
        : days === 0 ? t('tasks.bugun') : `${formatUnit(Math.abs(days), 'day', locale())} ${t(days > 0 ? 'counters.gecti' : 'counters.kaldi')}`;
      return { key: `counter:${c.id}:${a.kind}:${a.at.getTime()}`, at: a.at.getTime(), title, body, href: '#/counters' };
    });
  });
}
