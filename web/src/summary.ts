// The summary widgets: a month of spending, the current week's progress and how the budgets stand.
import './summary.css';
import { isTask } from './folders';
import { locale, t } from './i18n';
import { icons } from './icons';
import {
  byCategory, cleanEntries, countBetween, habitRate, largest, mainCurrency, minutesPerDay,
  percentChange, totalIn, weekStart, within, type Entry,
} from './budget-math';
import { editBudgets, progressFor, progressHtml, type Budget } from './budgets';
import { editExpense, type Expense } from './expenses';
import { EXPENSE, isIncome } from './food';
import { currentPeriod, periodBoundary, periodDay } from './period';
import { currentUid, watch, type Collection, type Doc } from './sync';
import { esc, fmtDate, money } from './ui';
import { once, type Widget, type WidgetContext } from './widget';

type Column = { label: string; value: number; text: string; active?: boolean; key?: string };

const CHART_HEIGHT = 150;
const TOP = 22;
const BOTTOM = 24;

/** Vertical bars in SVG; x in percent so it fills any width without stretching text. */
function columnChart(points: Column[], title: string, pick = false) {
  const max = Math.max(0, ...points.map((p) => p.value));
  const plot = CHART_HEIGHT - TOP - BOTTOM;
  const base = CHART_HEIGHT - BOTTOM;
  const slot = 100 / points.length;
  const active = points.find((p) => p.active) ?? points.at(-1)!;
  const cols = points.map((p, i) => {
    const h = max > 0 && p.value > 0 ? Math.max(3, (p.value / max) * plot) : 0;
    const x = i * slot + slot * 0.2;
    const width = slot * 0.6;
    const center = (i + 0.5) * slot;
    const name = `${p.label}: ${p.text}`;
    return `<g class="sum-col${p.active ? ' is-active' : ''}${pick ? ' is-pick' : ''}" tabindex="0" role="${pick ? 'button' : 'img'}"
        aria-label="${esc(name)}" data-text="${esc(name)}"${p.key ? ` data-key="${esc(p.key)}"` : ''}>
      <title>${esc(name)}</title>
      <rect class="hit" x="${(i * slot).toFixed(3)}%" y="0" width="${slot.toFixed(3)}%" height="${CHART_HEIGHT}"></rect>
      ${h ? `<rect class="fill" x="${x.toFixed(3)}%" y="${(base - h).toFixed(1)}" width="${width.toFixed(3)}%" height="${h.toFixed(1)}" rx="4"></rect>
        ${h > 4 ? `<rect class="fill" x="${x.toFixed(3)}%" y="${(base - 4).toFixed(1)}" width="${width.toFixed(3)}%" height="4"></rect>` : ''}` : ''}
      ${p.active && p.value > 0 ? `<text class="val" x="${center.toFixed(3)}%" y="${(base - h - 7).toFixed(1)}" text-anchor="middle">${esc(p.text)}</text>` : ''}
      <text class="lbl" x="${center.toFixed(3)}%" y="${CHART_HEIGHT - 6}" text-anchor="middle">${esc(p.label)}</text>
    </g>`;
  }).join('');
  return `<figure class="sum-chart">
    <svg width="100%" height="${CHART_HEIGHT}" role="group" aria-label="${esc(title)}"><title>${esc(title)}</title>
      <line class="axis" x1="0" x2="100%" y1="${base}" y2="${base}"></line>${cols}</svg>
    <figcaption class="sum-readout" aria-live="polite" data-default="${esc(`${active.label}: ${active.text}`)}">${esc(`${active.label}: ${active.text}`)}</figcaption>
  </figure>`;
}

function changeText(change: number | null, previous: string) {
  if (change === null) return '';
  const word = t('summary.gecen_aya_gore');
  if (change === 0) return `<div class="sub">${esc(word)}: ${esc(t('summary.ayni'))} · ${esc(previous)}</div>`;
  return `<div class="sub sum-change ${change > 0 ? 'is-up' : 'is-down'}">${change > 0 ? '▲' : '▼'} ${esc(t('budgets.yuzde', { p0: Math.abs(change) }))} ${esc(word)} · ${esc(previous)}</div>`;
}

const stat = (key: string, value: string, sub = '') =>
  `<div class="stat"><div class="k">${esc(key)}</div><div class="v">${value}</div>${sub}</div>`;

type Part = 'spend' | 'week' | 'budget';
const FEEDS: Record<Part, Collection[]> = { spend: ['expenses'], week: ['notes', 'plans', 'habits', 'focus'], budget: ['expenses', 'budgets'] };

function mountPart(host: HTMLElement, part: Part, ctx: WidgetContext): () => void {
  let expenses: Doc[] = [];
  let budgets: Budget[] = [];
  let notes: Doc[] = [];
  let plans: Doc[] = [];
  let habits: Doc[] = [];
  let focus: Doc[] = [];
  const day = periodDay(currentUid());
  let month = currentPeriod(new Date(), day);
  let currency = 'TRY';

  host.innerHTML = `${part === 'week' ? '' : `<div class="period-nav" aria-label="${esc(t('summary.ay_secimi'))}">
        <button type="button" class="icon-btn" data-prev aria-label="${esc(t('expenses.onceki_donem'))}">‹</button>
        <b data-month aria-live="polite"></b>
        <button type="button" class="icon-btn" data-next aria-label="${esc(t('expenses.sonraki_donem'))}">›</button>
      </div>`}<div data-part></div>`;
  const body = host.querySelector<HTMLElement>('[data-part]')!;
  const $ = (s: string) => host.querySelector<HTMLElement>(s)!;
  const range = (offset = 0) => [periodBoundary(month, day, offset), periodBoundary(month, day, offset + 1)] as const;
  const monthName = (date: Date, style: 'short' | 'long' = 'short') =>
    new Intl.DateTimeFormat(locale(), { month: style, ...(style === 'long' ? { year: 'numeric' } : {}) }).format(date);
  const isCurrent = () => month >= currentPeriod(new Date(), day);

  function renderSpending() {
    const [start, end] = range();
    const [prevStart] = range(-1);
    const all = cleanEntries(expenses);
    const spending = all.filter((e) => !isIncome(e.category));
    const income = all.filter((e) => isIncome(e.category));
    const here = all.filter((e) => within(e.spent_at, start, end));
    if (!all.length) {
      body.innerHTML = `<div class="sum-empty">${esc(t('summary.harcama_bos'))} <a href="#/expenses">${esc(t('summary.harcamalara_git'))}</a></div>`;
      return;
    }
    currency = mainCurrency(here.length ? here : all);
    const out = totalIn(spending, start, end, currency);
    const prevOut = totalIn(spending, prevStart, start, currency);
    const inTotal = totalIn(income, start, end, currency);
    const others = [...new Set(here.map((e) => e.currency))].filter((c) => c !== currency)
      .map((c) => money(totalIn(spending, start, end, c), c)).join(' · ');
    const hasIncome = income.some((e) => e.currency === currency);
    const net = inTotal - out;
    const tiles = [
      stat(t('expenses.harcanan'), esc(money(out, currency)),
        changeText(percentChange(out, prevOut), t('summary.onceki', { p0: money(prevOut, currency) })) + (others ? `<div class="sub">+ ${esc(others)}</div>` : '')),
      hasIncome ? stat(t('expenses.gelir_2'), esc(money(inTotal, currency))) : '',
      hasIncome ? stat(t('expenses.net'), `<span class="${net < 0 ? 'sum-neg' : 'sum-pos'}">${esc(money(net, currency))}</span>`) : '',
    ].join('');

    const cats = [...byCategory(spending, start, end, currency).entries()].sort((a, b) => b[1] - a[1]);
    const catHtml = cats.length
      ? `<div class="list sum-card"><div class="list-title">${esc(t('expenses.kategoriler'))}</div><div class="sum-bars">${cats.map(([c, v]) => {
          const share = out > 0 ? v / out : 0;
          return `<div class="sum-bar-row" title="${esc(`${EXPENSE[c] ?? c}: ${money(v, currency)}`)}">
            <span class="sum-bar-name">${esc(EXPENSE[c] ?? c)}</span>
            <span class="bar"><span style="width:${Math.max(2, share * 100).toFixed(1)}%"></span></span>
            <span class="sum-bar-val">${esc(money(v, currency))} <span class="muted">${esc(t('budgets.yuzde', { p0: Math.round(share * 100) }))}</span></span></div>`;
        }).join('')}</div></div>`
      : `<div class="sum-empty small">${esc(t('summary.bu_ay_harcama_yok'))}</div>`;

    const trend: Column[] = [];
    for (let i = 5; i >= 0; i--) {
      const m = new Date(month.getFullYear(), month.getMonth() - i, 1);
      const value = totalIn(spending, periodBoundary(m, day), periodBoundary(m, day, 1), currency);
      trend.push({ label: monthName(m), value, text: money(value, currency), active: i === 0, key: `${m.getFullYear()}-${m.getMonth()}` });
    }
    const trendHtml = `<div class="list sum-card"><div class="list-title">${esc(t('summary.alti_aylik_egilim'))}</div>
      ${columnChart(trend, t('summary.alti_aylik_egilim'), true)}</div>`;

    const top = largest(spending.filter((e) => e.currency === currency), start, end, 5);
    const topHtml = top.length
      ? `<div class="list sum-card"><div class="list-title">${esc(t('summary.en_buyuk_harcamalar'))}</div>${top.map((e: Entry) =>
          `<div class="item" data-expense="${esc(e.id)}" tabindex="0" role="button"><div class="grow"><div class="name">${esc(e.note || EXPENSE[e.category] || e.category)}</div>
            <div class="sub">${esc(EXPENSE[e.category] ?? e.category)} · ${esc(fmtDate(e.spent_at, false))}</div></div><b>${esc(money(e.amount, e.currency))}</b></div>`).join('')}</div>`
      : '';

    const flow = hasIncome
      ? `<div class="list sum-card"><div class="list-title">${esc(t('summary.gelir_gider'))}</div><div class="sum-bars">${[
          [t('expenses.gelir_2'), inTotal, 'is-in'], [t('summary.gider'), out, 'is-out'],
        ].map(([label, value, cls]) => `<div class="sum-bar-row ${cls}">
            <span class="sum-bar-name">${esc(label)}</span>
            <span class="bar"><span style="width:${Math.max(Number(value) > 0 ? 2 : 0, (Number(value) / Math.max(inTotal, out, 1)) * 100).toFixed(1)}%"></span></span>
            <span class="sum-bar-val">${esc(money(Number(value), currency))}</span></div>`).join('')}</div></div>`
      : '';

    body.innerHTML = `<div class="stats sum-stats">${tiles}</div>
      <div class="sum-grid">${catHtml}${trendHtml}${topHtml}${flow}</div>`;
  }

  function renderWeek() {
    const now = new Date();
    const thisWeek = weekStart(now);
    const lastWeek = weekStart(now, -1);
    const nextWeek = weekStart(now, 1);
    const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    const doneTasks = notes.filter((n) => isTask(n) && n.is_done);
    const doneCards = plans.filter((p) => p.type === 'card' && p.done);
    const tasksNow = countBetween(doneTasks, 'updated_at', thisWeek, nextWeek);
    const tasksBefore = countBetween(doneTasks, 'updated_at', lastWeek, thisWeek);
    const cardsNow = countBetween(doneCards, 'done_at', thisWeek, nextWeek);
    const cardsBefore = countBetween(doneCards, 'done_at', lastWeek, thisWeek);
    const liveHabits = habits.filter((h) => !h.archived && h.done && typeof h.done === 'object');
    const rate = liveHabits.length ? habitRate(liveHabits, thisWeek, today) : null;
    const sessions = focus.filter((f) => typeof f.started_at === 'string');
    const anything = doneTasks.length || doneCards.length || liveHabits.length || sessions.length;
    if (!anything) {
      body.innerHTML = `<div class="sum-empty">${esc(t('summary.hafta_bos'))}</div>`;
      return;
    }
    const versus = (n: number) => `<div class="sub">${esc(t('summary.gecen_hafta', { p0: n }))}</div>`;
    const tiles = [
      stat(t('summary.tamamlanan_gorev'), String(tasksNow), versus(tasksBefore)),
      stat(t('summary.biten_kart'), String(cardsNow), versus(cardsBefore)),
      rate !== null ? stat(t('summary.aliskanlik'), esc(t('budgets.yuzde', { p0: rate })), `<div class="bar sum-habit" role="progressbar" aria-label="${esc(t('summary.aliskanlik'))}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${rate}"><span style="width:${rate}%"></span></div>`) : '',
    ].join('');
    let focusHtml = '';
    if (sessions.length) {
      const minutes = minutesPerDay(sessions, thisWeek);
      const weekday = new Intl.DateTimeFormat(locale(), { weekday: 'short' });
      const total = minutes.reduce((a, b) => a + b, 0);
      const points = minutes.map((m, i) => {
        const date = new Date(thisWeek.getFullYear(), thisWeek.getMonth(), thisWeek.getDate() + i);
        return { label: weekday.format(date), value: m, text: t('summary.dakika', { p0: m }), active: date.getTime() === today.getTime() };
      });
      focusHtml = `<div class="list sum-card"><div class="list-title"><span class="grow">${esc(t('summary.odak_suresi'))}</span><span>${esc(t('summary.dakika', { p0: total }))}</span></div>
        ${columnChart(points, t('summary.odak_suresi'))}</div>`;
    }
    body.innerHTML = `<div class="stats sum-stats">${tiles}</div>${focusHtml ? `<div class="sum-grid">${focusHtml}</div>` : ''}`;
  }

  function renderBudget() {
    const [start, end] = range();
    const rows = progressFor(budgets, expenses, start, end);
    body.innerHTML = rows.length
      ? `<div class="budget-panel"><div class="budget-list">${progressHtml(rows)}</div></div>
        <button type="button" class="btn small" data-budgets>${esc(t('budgets.duzenle'))}</button>`
      : `<div class="sum-empty">${esc(t('summary.butce_bos'))} <button class="btn" data-budgets>${esc(t('budgets.butce_belirle'))}</button></div>`;
  }

  const render = () => {
    if (part === 'week') return renderWeek();
    const [start, end] = range();
    const last = new Date(end.getFullYear(), end.getMonth(), end.getDate() - 1);
    $('[data-month]').textContent = day === 1
      ? monthName(month, 'long')
      : new Intl.DateTimeFormat(locale(), { day: 'numeric', month: 'short', year: 'numeric' }).formatRange(start, last);
    ($('[data-next]') as HTMLButtonElement).disabled = isCurrent();
    if (part === 'spend') renderSpending();
    else renderBudget();
  };
  const schedule = once(render);

  const showReadout = (col: Element | null, reset = false) => {
    const figure = col?.closest('figure');
    const out = figure?.querySelector<HTMLElement>('.sum-readout');
    if (out) out.textContent = reset ? out.dataset.default ?? '' : (col as HTMLElement).dataset.text ?? '';
  };
  const pickMonth = (col: HTMLElement | null) => {
    const [y, m] = (col?.dataset.key ?? '').split('-').map(Number);
    if (!col?.classList.contains('is-pick') || !Number.isFinite(y)) return;
    month = new Date(y, m, 1);
    render();
  };
  const listeners = new AbortController();
  const { signal } = listeners;
  host.addEventListener('pointerover', (e) => showReadout((e.target as Element).closest('.sum-col')), { signal });
  host.addEventListener('pointerout', (e) => {
    const col = (e.target as Element).closest('.sum-col');
    if (col && !col.contains(e.relatedTarget as Node)) showReadout(col, true);
  }, { signal });
  host.addEventListener('focusin', (e) => showReadout((e.target as Element).closest('.sum-col')), { signal });
  host.addEventListener('click', (e) => {
    const target = e.target as HTMLElement;
    if (target.closest('[data-prev], [data-next]')) {
      const step = target.closest('[data-prev]') ? -1 : 1;
      if (step > 0 && isCurrent()) return;
      month = new Date(month.getFullYear(), month.getMonth() + step, 1);
      return render();
    }
    if (target.closest('[data-budgets]')) return ctx.alone ? ctx.go('#/expenses') : editBudgets(budgets, currency);
    const row = target.closest<HTMLElement>('[data-expense]');
    if (row) {
      if (ctx.alone) return ctx.go('#/expenses');
      const found = expenses.find((x) => x.id === row.dataset.expense);
      const [clean] = found ? cleanEntries([found]) : [];
      if (found && clean) editExpense({ ...found, ...clean } as Expense);
      return;
    }
    pickMonth(target.closest<HTMLElement>('.sum-col'));
  }, { signal });
  host.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    const target = e.target as HTMLElement;
    if (!target.matches('.sum-col.is-pick, [data-expense]')) return;
    e.preventDefault();
    target.dispatchEvent(new MouseEvent('click', { bubbles: true }));
  }, { signal });

  const take: Partial<Record<Collection, (d: Doc[]) => void>> = {
    expenses: (d) => { expenses = d; }, budgets: (d) => { budgets = d as Budget[]; }, notes: (d) => { notes = d; },
    plans: (d) => { plans = d; }, habits: (d) => { habits = d; }, focus: (d) => { focus = d; },
  };
  const stops = FEEDS[part].map((name) => watch(name, (d) => { take[name]!(d); schedule(); }));
  render();
  return () => {
    stops.forEach((s) => s());
    listeners.abort();
  };
}

const widget = (part: Part, rest: Pick<Widget, 'icon' | 'label' | 'size' | 'window'>): Widget =>
  ({ id: part, start: true, ...(part === 'week' ? {} : { href: '#/expenses' }), mount: (host, ctx) => mountPart(host, part, ctx), ...rest });

export const spend = widget('spend', { icon: icons.wallet, label: () => t('summary.harcamalar'), size: 3, window: [420, 520] });
export const week = widget('week', { icon: icons.chart, label: () => t('widgets.haftam'), size: 2, window: [420, 380] });
export const budget = widget('budget', { icon: icons.coins, label: () => t('summary.butce_durumu'), size: 1, window: [320, 300] });
