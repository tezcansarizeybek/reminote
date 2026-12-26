// Habits: a big check per habit for today, streaks that respect the schedule, and a
// small heat map of the last weeks where any past day can be ticked.

import './habits.css';
import { asColor, colorClass, readSwatch, swatches } from './colors';
import { clockText, minutesOf, openSlots, spreadTimes } from './daily-times';
import { formatUnit } from './elapsed';
import { locale, t } from './i18n';
import { icons } from './icons';
import { haptic } from './native';
import { basicActions, bindRecordMenu, recordMenuButton, type MenuAction } from './record-menu';
import { routes } from './routes';
import { draft, save, snapshot, watch, type Doc } from './sync';
import {
  addDays, completion, countOn, dayKey, isDone, isDueOn, isScheduled, level, streaks, targetOf, timesOf,
  weekStart, type HabitPlan, type Schedule,
} from './streaks';
import { background, esc, formDialog, num, toast, val } from './ui';
import { empty } from './widget';

export type Habit = Doc & HabitPlan & {
  name: string;
  emoji: string;
  color: string;
  /** 'HH:MM' or null. */
  remind_at: string | null;
  /** With a last time, one reminder for each of the day's `target`, spread from `remind_at` to it. */
  remind_until?: string | null;
  archived: boolean;
  order?: number;
};

const WEEKS = 16;
const EMOJIS = ['💧', '🏃', '📚', '🧘', '💊', '🥗', '😴', '✍️', '🦷', '🚶', '🎸', '🧹'];

/** Fills in what older or partial records lack. */
const asHabit = (d: Doc): Habit => ({
  name: '', emoji: '', color: 'default', schedule: 'daily', days: [], times: 3, target: 1, remind_at: null, archived: false,
  ...d,
  done: d.done && typeof d.done === 'object' ? (d.done as Record<string, number>) : {},
}) as Habit;

const sorted = (list: Habit[]) =>
  [...list].sort((a, b) => (a.order ?? 0) - (b.order ?? 0) || a.created_at.localeCompare(b.created_at));

const since = (h: Habit) => {
  const d = new Date(h.created_at);
  return Number.isFinite(d.getTime()) ? dayKey(d) : null;
};

/** Weekday names Monday first, with their getDay() number. */
const weekdays = () =>
  Array.from({ length: 7 }, (_, i) => {
    const d = new Date(2024, 0, 1 + i); // 1 Jan 2024 was a Monday
    return { day: d.getDay(), short: d.toLocaleDateString(locale(), { weekday: 'short' }) };
  });

function scheduleText(h: Habit) {
  if (h.schedule === 'weekly') return t('habits.haftada_n_gun', { p0: timesOf(h) });
  if (h.schedule === 'weekdays') {
    const names = weekdays().filter((w) => h.days.includes(w.day)).map((w) => w.short);
    return names.length ? names.join(', ') : t('habits.gun_secilmedi');
  }
  return t('habits.her_gun');
}

/** The day's reminder times, in minutes after midnight. */
const remindTimes = (h: Habit) =>
  spreadTimes(h.remind_at, h.remind_until, h.remind_until ? targetOf(h) : 1);

function remindText(h: Habit) {
  const times = remindTimes(h);
  if (!times.length) return '';
  return times.length === 1 ? clockText(times[0]) : `${clockText(times[0])}–${clockText(times.at(-1)!)} · ${times.length}×`;
}

const percent = (n: number) => new Intl.NumberFormat(locale(), { style: 'percent', maximumFractionDigits: 0 }).format(n);

// Ticking

const dueToday = (list: Habit[], today: string) => list.filter((h) => !h.archived && isDueOn(h, today));
const allDone = (list: Habit[], today: string) => {
  const due = dueToday(list, today);
  return due.length > 0 && due.every((h) => isDone(h, today));
};

function setCount(h: Habit, key: string, n: number) {
  const done = { ...h.done };
  if (n > 0) done[key] = n;
  else delete done[key];
  const next = { ...h, done };
  const today = dayKey();
  if (key === today && n > countOn(h, key)) {
    haptic();
    const others = snapshot('habits').map(asHabit).filter((x) => x.id !== h.id);
    if (!allDone([...others, h], today) && allDone([...others, next], today)) celebrate();
  }
  background(save('habits', next));
}

/** Tap: toggles a plain habit, counts a counted one up to its target. */
function tap(h: Habit, key = dayKey()) {
  const n = countOn(h, key);
  const goal = targetOf(h);
  if (goal === 1) setCount(h, key, n ? 0 : 1);
  else if (n < goal) setCount(h, key, n + 1);
  else toast(t('habits.geri_almak_icin_basili_tutun'));
}

const undo = (h: Habit, key = dayKey()) => {
  const n = countOn(h, key);
  if (n) setCount(h, key, n - 1);
};

function celebrate() {
  haptic('medium');
  toast(t('habits.bugunun_hepsi_tamam'));
  document.querySelectorAll<HTMLElement>('[data-habit-celebrate]').forEach((el) => {
    el.classList.remove('celebrate');
    void el.offsetWidth; // restart the animation
    el.classList.add('celebrate');
  });
}

/**
 * Long press on a check takes one back; the click that follows it is swallowed. The undo
 * re-renders the list, so the press is remembered by time rather than on the element.
 */
function bindLongPress(root: HTMLElement, selector: string, find: (id: string) => Habit | undefined, signal?: AbortSignal) {
  let timer = 0;
  let pressed: HTMLElement | null = null;
  let firedAt = 0;
  const cancel = () => {
    clearTimeout(timer);
    pressed = null;
  };
  root.addEventListener('pointerdown', (e: PointerEvent) => {
    const el = (e.target as Element).closest<HTMLElement>(selector);
    firedAt = 0;
    if (!el || e.button !== 0) return;
    pressed = el;
    timer = window.setTimeout(() => {
      const h = find(el.closest<HTMLElement>('[data-id]')?.dataset.id ?? '');
      if (!h) return;
      firedAt = Date.now();
      undo(h);
      haptic('medium');
    }, 550);
  }, { signal });
  for (const type of ['pointerup', 'pointerleave', 'pointercancel'] as const) root.addEventListener(type, cancel, { signal });
  root.addEventListener('pointermove', (e) => {
    if (pressed && !pressed.contains(e.target as Node)) cancel();
  }, { signal });
  // Stop the long press opening the browser's or the row's menu.
  root.addEventListener('contextmenu', (e) => {
    if ((e.target as Element).closest(selector)) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, { capture: true, signal });
  return () => {
    const long = Date.now() - firedAt < 1500;
    firedAt = 0;
    return long;
  };
}

// Rendering

function ring(h: Habit, today: string) {
  const goal = targetOf(h);
  const n = countOn(h, today);
  const share = Math.min(1, n / goal);
  return `<svg class="habit-ring" viewBox="0 0 36 36" aria-hidden="true"><circle cx="18" cy="18" r="16" pathLength="100"></circle>
    <circle class="fill" cx="18" cy="18" r="16" pathLength="100" stroke-dasharray="${share * 100} 100"></circle></svg>`;
}

function checkButton(h: Habit, today: string) {
  const goal = targetOf(h);
  const n = countOn(h, today);
  const done = isDone(h, today);
  const label = goal > 1 ? t('habits.sayi_hedef', { p0: n, p1: goal }) : done ? t('habits.yapildi') : t('habits.yapilmadi');
  return `<button type="button" class="habit-check${done ? ' done' : ''}" data-check aria-pressed="${done}"
      aria-label="${esc(`${h.name}: ${label}`)}" title="${esc(t('habits.dokun_isaretle_basili_tut_geri_al'))}" ${h.archived ? 'disabled' : ''}>
    ${ring(h, today)}
    <span class="habit-check-face">${done ? icons.check : h.emoji ? esc(h.emoji) : icons.habit}</span>
    ${goal > 1 ? `<span class="habit-check-count">${n}/${goal}</span>` : ''}
  </button>`;
}

function heatMap(h: Habit, today: string) {
  const first = addDays(weekStart(today), -7 * (WEEKS - 1));
  const created = since(h);
  const cells: string[] = [];
  for (let i = 0; i < WEEKS * 7; i++) {
    const key = addDays(first, i);
    if (key > today) {
      cells.push('<span class="hm-cell future"></span>');
      continue;
    }
    const n = countOn(h, key);
    const off = h.schedule !== 'weekly' && !isScheduled(h, key);
    const date = new Date(`${key}T12:00`).toLocaleDateString(locale(), { weekday: 'short', day: 'numeric', month: 'short' });
    const state = targetOf(h) > 1 ? `${n}/${targetOf(h)}` : isDone(h, key) ? t('habits.yapildi') : t('habits.yapilmadi');
    const before = created && key < created && !n;
    cells.push(`<button type="button" class="hm-cell l${level(h, key)}${off ? ' off' : ''}${before ? ' before' : ''}${key === today ? ' today' : ''}"
      data-day="${key}" title="${esc(`${date} · ${state}`)}" aria-label="${esc(`${date}: ${state}`)}" ${h.archived ? 'disabled' : ''}></button>`);
  }
  return `<div class="habit-heat" role="group" aria-label="${esc(t('habits.son_haftalar', { p0: WEEKS }))}">${cells.join('')}</div>`;
}

function card(h: Habit, today: string) {
  const { current: streak, best } = streaks(h, today);
  const unit = h.schedule === 'weekly' ? 'week' : 'day';
  const rate = completion(h, today, 30, since(h));
  const goal = targetOf(h);
  return `<article class="habit ${colorClass(h.color)}${isDone(h, today) ? ' is-done' : ''}${h.archived ? ' archived' : ''}" data-id="${h.id}" tabindex="0">
    ${checkButton(h, today)}
    <div class="habit-main">
      <h3 class="habit-name">${h.emoji ? `<span class="habit-emoji">${esc(h.emoji)}</span>` : ''}<span>${esc(h.name)}</span></h3>
      <div class="habit-sub">${esc(scheduleText(h))}${goal > 1 ? ` · ${esc(t('habits.gunde_n', { p0: goal }))}` : ''}${h.remind_at ? ` · ${icons.bell}${esc(remindText(h))}` : ''}</div>
      <div class="habit-stats">
        <span class="habit-stat streak${streak ? ' hot' : ''}" title="${esc(t('habits.seri'))}">${icons.flame}${esc(formatUnit(streak, unit, locale(), 'short'))}</span>
        <span class="habit-stat" title="${esc(t('habits.en_iyi_seri'))}">${esc(t('habits.en_iyi', { p0: formatUnit(best, unit, locale(), 'short') }))}</span>
        <span class="habit-stat" title="${esc(t('habits.son_30_gun_tamamlama'))}">${esc(t('habits.son_30_gun', { p0: rate == null ? '—' : percent(rate) }))}</span>
      </div>
    </div>
    ${recordMenuButton()}
    ${heatMap(h, today)}
  </article>`;
}

// Editing

export function openHabitEditor(existing?: Habit) {
  const h = existing ?? asHabit(draft('habits', { name: '', done: {} }));
  const picked = new Set(h.schedule === 'weekdays' ? h.days : [1, 2, 3, 4, 5]);
  const dlg = formDialog({
    title: existing ? t('habits.aliskanligi_duzenle') : t('habits.yeni_aliskanlik'),
    body: `<div class="form-grid habit-form">
      <label class="field full">${t('habits.ad')}<input name="name" required maxlength="80" value="${esc(h.name)}" placeholder="${esc(t('habits.orn_su_ic'))}"></label>
      <div class="field full">${t('habits.simge')}
        <div class="habit-emoji-row">
          <input name="emoji" maxlength="8" value="${esc(h.emoji)}" aria-label="${esc(t('habits.simge'))}" class="habit-emoji-input">
          ${EMOJIS.map((e) => `<button type="button" class="habit-emoji-pick" data-emoji="${e}" aria-label="${e}">${e}</button>`).join('')}
        </div>
      </div>
      <label class="field full">${t('habits.siklik')}<select name="schedule">
        <option value="daily" ${h.schedule === 'daily' ? 'selected' : ''}>${t('habits.her_gun')}</option>
        <option value="weekdays" ${h.schedule === 'weekdays' ? 'selected' : ''}>${t('habits.belirli_gunler')}</option>
        <option value="weekly" ${h.schedule === 'weekly' ? 'selected' : ''}>${t('habits.haftada_birkac_gun')}</option>
      </select></label>
      <fieldset class="field full habit-days" data-when="weekdays"><legend>${t('habits.gunler')}</legend>
        ${weekdays().map((w) => `<label class="habit-day"><input type="checkbox" name="day" value="${w.day}" ${picked.has(w.day) ? 'checked' : ''}><span>${esc(w.short)}</span></label>`).join('')}
      </fieldset>
      <label class="field" data-when="weekly">${t('habits.haftada_kac_gun')}<input name="times" type="number" min="1" max="7" inputmode="numeric" value="${timesOf(h)}"></label>
      <label class="field">${t('habits.gunluk_hedef')}<input name="target" type="number" min="1" max="999" inputmode="numeric" value="${targetOf(h)}">
        <span class="hint">${t('habits.gunluk_hedef_ipucu')}</span></label>
      <label class="field">${t('habits.hatirlatma')}<select name="remind_mode">
        <option value="none" ${h.remind_at ? '' : 'selected'}>${t('tasks.hatirlatma_yok')}</option>
        <option value="once" ${h.remind_at && !h.remind_until ? 'selected' : ''}>${t('habits.gunde_bir_kez')}</option>
        <option value="spread" ${h.remind_at && h.remind_until ? 'selected' : ''}>${t('habits.hedef_kadar_yay')}</option>
      </select></label>
      <label class="field" data-remind="once spread"><span data-from></span><input name="remind_at" type="time" value="${esc(h.remind_at ?? '09:00')}"></label>
      <label class="field" data-remind="spread">${t('habits.bitis')}<input name="remind_until" type="time" value="${esc(h.remind_until ?? '21:00')}"></label>
      <p class="hint full" data-remind="spread" data-times role="status"></p>
      <div class="field full">${t('colors.renk')}${swatches(h.color)}</div>
    </div>`,
    onSubmit: (form) => {
      const name = val(form, 'name');
      if (!name) return false;
      const schedule = val(form, 'schedule') as Schedule;
      const days = [...form.querySelectorAll<HTMLInputElement>('input[name=day]:checked')].map((i) => Number(i.value));
      if (schedule === 'weekdays' && !days.length) {
        toast(t('habits.en_az_bir_gun_secin'));
        return false;
      }
      const mode = val(form, 'remind_mode');
      const from = minutesOf(val(form, 'remind_at')), until = minutesOf(val(form, 'remind_until'));
      if (mode === 'spread' && (from === null || until === null || until <= from)) {
        toast(t('habits.bitis_sonra_olmali'));
        return false;
      }
      const list = snapshot('habits').map(asHabit);
      background(save('habits', {
        ...h,
        name,
        emoji: val(form, 'emoji'),
        color: asColor(readSwatch(form)),
        schedule,
        days: schedule === 'weekdays' ? days.sort() : [],
        times: Math.min(7, Math.max(1, Math.round(num(form, 'times') ?? 3))),
        target: Math.min(999, Math.max(1, Math.round(num(form, 'target') ?? 1))),
        remind_at: mode === 'none' ? null : val(form, 'remind_at') || null,
        remind_until: mode === 'spread' ? val(form, 'remind_until') : null,
        order: existing ? h.order : Math.max(0, ...list.map((x) => x.order ?? 0)) + 1,
      }));
    },
  });
  const form = dlg.querySelector('form')!;
  const schedule = form.elements.namedItem('schedule') as HTMLSelectElement;
  const show = () => form.querySelectorAll<HTMLElement>('[data-when]').forEach((el) => el.classList.toggle('hidden', el.dataset.when !== schedule.value));
  schedule.addEventListener('change', show);
  show();
  const times = form.querySelector<HTMLElement>('[data-times]')!;
  const showTimes = () => {
    const mode = val(form, 'remind_mode');
    form.querySelectorAll<HTMLElement>('[data-remind]').forEach((el) => el.classList.toggle('hidden', !el.dataset.remind!.split(' ').includes(mode)));
    form.querySelector('[data-from]')!.textContent = mode === 'spread' ? t('habits.baslangic') : t('habits.saat');
    if (mode !== 'spread') return;
    const goal = num(form, 'target') ?? 1;
    const list = spreadTimes(val(form, 'remind_at'), val(form, 'remind_until'), goal);
    times.textContent = goal < 2 ? t('habits.hedefi_artirin') : list.length < 2 ? t('habits.bitis_sonra_olmali')
      : t('habits.saatler_onizleme', { p0: list.length, p1: list.map(clockText).join(', ') });
  };
  form.addEventListener('input', showTimes);
  form.addEventListener('change', showTimes);
  showTimes();
  form.addEventListener('click', (e) => {
    const pick = (e.target as Element).closest<HTMLElement>('[data-emoji]');
    if (pick) (form.elements.namedItem('emoji') as HTMLInputElement).value = pick.dataset.emoji!;
  });
}

const setArchived = (h: Habit, archived: boolean) => background(save('habits', { ...h, archived }));

function actions(h: Habit): MenuAction[] {
  const [edit, del] = basicActions('habits', h, openHabitEditor);
  const today = dayKey();
  return [
    edit,
    ...(countOn(h, today) && !h.archived ? [{ label: t('habits.bugunu_geri_al'), icon: icons.undo, hint: 'U', run: () => undo(h) }] : []),
    h.archived
      ? { label: t('habits.arsivden_cikar'), icon: icons.refresh, hint: 'A', run: () => setArchived(h, false) }
      : { label: t('habits.arsivle'), icon: icons.folder, hint: 'A', run: () => setArchived(h, true) },
    del,
  ];
}

// Screen

routes['habits'] = (host, ctx) => {
  let habits: Habit[] = [];
  let today = dayKey();
  host.innerHTML = `
    <div class="page-head">
      <h2 class="module-heading">${icons.habit}${esc(t('nav.aliskanliklar'))}</h2>
      <button type="button" class="btn primary" id="addHabit">${icons.plus}<span>${esc(t('habits.yeni_aliskanlik'))}</span></button>
    </div>
    <div class="habit-today" data-habit-celebrate aria-live="polite"></div>
    <div id="habitList"></div>`;
  const summary = host.querySelector<HTMLElement>('.habit-today')!;
  const list = host.querySelector<HTMLElement>('#habitList')!;
  const find = (id: string) => habits.find((h) => h.id === id);

  const render = () => {
    today = dayKey();
    const q = ctx.query().toLocaleLowerCase(locale());
    const shown = sorted(habits).filter((h) => !q || h.name.toLocaleLowerCase(locale()).includes(q));
    const active = shown.filter((h) => !h.archived);
    const due = active.filter((h) => isDueOn(h, today));
    const rest = active.filter((h) => !isDueOn(h, today));
    const archived = shown.filter((h) => h.archived);

    const all = dueToday(habits, today);
    const doneCount = all.filter((h) => isDone(h, today)).length;
    summary.classList.toggle('hidden', !all.length);
    summary.classList.toggle('complete', all.length > 0 && doneCount === all.length);
    summary.innerHTML = `<div class="habit-today-text"><b>${esc(t('tasks.bugun'))}</b>
        <span>${esc(doneCount === all.length ? t('habits.bugunun_hepsi_tamam') : t('habits.n_tamamlandi', { p0: doneCount, p1: all.length }))}</span></div>
      <div class="habit-bar"><span style="width:${all.length ? (doneCount / all.length) * 100 : 0}%"></span></div>`;

    if (!habits.length) {
      list.innerHTML = `<div class="empty habit-empty">${icons.habit}<p>${esc(t('habits.henuz_aliskanlik_yok'))}</p>
        <button type="button" class="btn primary" data-add>${esc(t('habits.ilk_aliskanligi_ekle'))}</button></div>`;
      return;
    }
    if (!shown.length) {
      list.innerHTML = `<div class="empty">${esc(t('habits.eslesen_aliskanlik_yok'))}</div>`;
      return;
    }
    const section = (title: string, items: Habit[]) =>
      items.length ? `<h3 class="section-title">${esc(title)} <span>${items.length}</span></h3><div class="habit-list">${items.map((h) => card(h, today)).join('')}</div>` : '';
    list.innerHTML = section(t('habits.bugun_yapilacaklar'), due) + section(t('habits.bugun_serbest'), rest) +
      (archived.length ? `<details class="habit-archive"><summary>${esc(t('habits.arsiv'))} <span>${archived.length}</span></summary>
        <div class="habit-list">${archived.map((h) => card(h, today)).join('')}</div></details>` : '');
  };

  const wasLongPress = bindLongPress(list, '[data-check]', find);
  bindRecordMenu(list, 'habits', find, openHabitEditor, actions);
  list.addEventListener('click', (e) => {
    const target = e.target as Element;
    if (target.closest('[data-add]')) return openHabitEditor();
    const row = target.closest<HTMLElement>('[data-id]');
    const h = row && find(row.dataset.id!);
    if (!h || h.archived) return;
    const check = target.closest<HTMLElement>('[data-check]');
    if (check) {
      if (!wasLongPress()) tap(h);
      return;
    }
    const cell = target.closest<HTMLElement>('[data-day]');
    if (cell) {
      const key = cell.dataset.day!;
      setCount(h, key, isDone(h, key) ? 0 : targetOf(h));
      return;
    }
    if (target.closest('.habit-main')) openHabitEditor(h);
  });
  list.addEventListener('keydown', (e) => {
    const row = e.target instanceof HTMLElement && e.target.matches('.habit[data-id]') ? e.target : null;
    const h = row && find(row.dataset.id!);
    if (h && !h.archived && e.key === ' ') {
      e.preventDefault();
      tap(h);
    }
  });
  host.querySelector('#addHabit')!.addEventListener('click', () => openHabitEditor());
  summary.addEventListener('animationend', () => summary.classList.remove('celebrate'));

  const stop = watch('habits', (docs) => {
    habits = docs.map(asHabit);
    render();
  });
  // A new day starts a new list.
  const clock = window.setInterval(() => {
    if (dayKey() !== today) render();
  }, 60000);
  return {
    stop: () => {
      stop();
      clearInterval(clock);
    },
    refresh: render,
    searchPlaceholder: t('habits.aliskanliklarda_ara'),
  };
};

// Home screen and reminders

/** Today's due habits as chips to tick off from the home screen. Returns a cleanup. */
export function mountHabitStrip(host: HTMLElement): () => void {
  let habits: Habit[] = [];
  let today = dayKey();
  const render = () => {
    today = dayKey();
    const due = sorted(dueToday(habits, today));
    if (!due.length) {
      host.innerHTML = empty(habits.some((h) => !h.archived) ? t('habits.bugun_serbest') : t('habits.henuz_aliskanlik_yok'));
      return;
    }
    const done = due.filter((h) => isDone(h, today)).length;
    host.innerHTML = `<section class="habit-strip" data-habit-celebrate aria-label="${esc(t('nav.aliskanliklar'))}">
      <div class="habit-strip-head"><div class="habit-bar"><span style="width:${(done / due.length) * 100}%"></span></div><b>${done}/${due.length}</b></div>
      <div class="habit-chips">${due.map((h) => {
        const ok = isDone(h, today);
        const goal = targetOf(h);
        return `<button type="button" class="habit-chip ${colorClass(h.color)}${ok ? ' done' : ''}" data-id="${h.id}" data-check aria-pressed="${ok}">
          <span class="habit-chip-icon">${ok ? icons.check : h.emoji ? esc(h.emoji) : icons.habit}</span>
          <span class="habit-chip-name">${esc(h.name)}</span>
          ${goal > 1 ? `<span class="habit-chip-count">${countOn(h, today)}/${goal}</span>` : ''}
        </button>`;
      }).join('')}</div>
    </section>`;
  };
  const find = (id: string) => habits.find((h) => h.id === id);
  const listeners = new AbortController();
  const wasLongPress = bindLongPress(host, '[data-check]', find, listeners.signal);
  host.addEventListener('click', (e) => {
    const chip = (e.target as Element).closest<HTMLElement>('[data-check]');
    const h = chip && find(chip.dataset.id!);
    if (h && !wasLongPress()) tap(h);
  }, { signal: listeners.signal });
  const stop = watch('habits', (docs) => {
    habits = docs.map(asHabit);
    render();
  });
  const clock = window.setInterval(() => {
    if (dayKey() !== today) render();
  }, 60000);
  return () => {
    stop();
    clearInterval(clock);
    listeners.abort();
    host.innerHTML = '';
  };
}

/** Several times a day fills the phone's alarm list sooner, so those are set for fewer days ahead. */
const DAYS_AHEAD = 7, DAYS_AHEAD_SPREAD = 3;

/** Reminder times of habits due and not done, for today and the days after: the phone rings with the app closed. */
export function habitReminders(now = new Date()): { id: string; title: string; body: string; at: Date }[] {
  return snapshot('habits').map(asHabit).filter((h) => !h.archived).flatMap((h) => {
    const times = remindTimes(h);
    const title = `${h.emoji ? `${h.emoji} ` : ''}${h.name}`;
    const goal = targetOf(h);
    const out: { id: string; title: string; body: string; at: Date }[] = [];
    for (let n = 0; times.length && n <= (times.length > 1 ? DAYS_AHEAD_SPREAD : DAYS_AHEAD); n++) {
      const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() + n);
      const key = dayKey(d);
      if (!isDueOn(h, key) || isDone(h, key)) continue;
      const at = (minutes: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate(), 0, minutes);
      if (times.length === 1) {
        out.push({ id: `habit:${h.id}:${key}`, title, body: t('habits.hatirlatma'), at: at(times[0]) });
        continue;
      }
      // The third reminder is for the third glass: drinking ahead of time keeps the next ones quiet.
      const reached = Math.floor((countOn(h, key) * times.length) / goal);
      for (const i of openSlots(times, reached, n ? null : now.getHours() * 60 + now.getMinutes())) {
        out.push({ id: `habit:${h.id}:${key}:${i}`, title, body: `${t('habits.hatirlatma')} · ${i + 1}/${times.length}`, at: at(times[i]) });
      }
    }
    return out;
  });
}
