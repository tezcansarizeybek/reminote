// Recurring payments: rent, bills, subscriptions, salary. A rule sits among the expenses it makes (so it is
// shared with them), under names an expense does not use: `price` and `next`, no `amount` or `spent_at`.
import './recurring.css';
import { checkBudgetAfterSave } from './budgets';
import { EXPENSE, guessExpenseCategory, INCOME, isIncome, options } from './food';
import { t } from './i18n';
import { icons } from './icons';
import { parseMoney } from './money';
import { asEvery, due, EVERY, following, paymentId, perMonth, remindTime, type Every } from './recurring-dates';
import { readSpaceField, spaceBadge, spaceField } from './sharing';
import { caughtUp, draft, remove, save, snapshot, spacesFor, trashId, watch, type Doc } from './sync';
import { remindLabel, repeatLabel } from './tasks';
import { background, dialog, esc, fmtDay, formDialog, money, toast, toLocalInput, val } from './ui';

export type Recurring = Doc & {
  type: 'recurring'; price: number; currency: string; category: string; note: string;
  every: Every; next: string; day: number; remind: number | null; paused: boolean;
};

export const isRecurring = (d: Doc): d is Recurring =>
  d.type === 'recurring' && Number.isFinite(Number(d.price)) && typeof d.next === 'string' && Number.isFinite(Date.parse(d.next));
export const recurringIn = (docs: Doc[]) =>
  docs.filter(isRecurring).sort((a, b) => Number(!!a.paused) - Number(!!b.paused) || Date.parse(a.next) - Date.parse(b.next));

export const recurringName = (r: Recurring) => r.note || EXPENSE[r.category] || t('expenses.harcama');
const signed = (r: Recurring) => `${isIncome(r.category) ? '+' : '−'}${money(Number(r.price), r.currency)}`;

/** Noon, so that the day stays the same in the time zones around. */
const noon = (day: string) => {
  const [y, m, d] = day.split('-').map(Number);
  return new Date(y, m - 1, d, 12);
};

/** Turns a new expense into a rule whose first payment is the one just entered. */
export function repeatExpense(e: { amount: number; currency: string; category: string; note: string; spent_at: string; _space?: unknown }, every: Every) {
  const first = noon(toLocalInput(e.spent_at, true));
  return save('expenses', {
    ...rule(), price: e.amount, currency: e.currency, category: e.category, note: e.note, every,
    day: first.getDate(), next: following(first.toISOString(), every, first.getDate()), _space: e._space,
  });
}
const rule = () => {
  const { id, created_at, updated_at, _space } = draft('expenses');
  return { id, created_at, updated_at, _space, type: 'recurring', remind: 1, paused: false } as unknown as Recurring;
};

const REMIND_DAYS = [null, 0, 1, 3, 7];

export function editRecurring(existing: Recurring | null) {
  const r: Recurring = existing ?? { ...rule(), currency: 'TRY', category: 'utilities', note: '', every: 'monthly', next: new Date().toISOString() } as Recurring;
  const oldest = new Date();
  oldest.setFullYear(oldest.getFullYear() - 1);
  const keys = Object.keys(EXPENSE);
  const spending = keys.filter((k) => !INCOME.has(k));
  formDialog({
    title: existing ? t('recurring.duzenle') : t('recurring.ekle'),
    body: `<div class="form-grid">
      <label class="field">${t('expense-import.tutar')} <input name="price" inputmode="decimal" required value="${existing ? Math.round(Number(r.price) * 100) / 100 : ''}" placeholder="0,00"></label>
      <label class="field">${t('expenses.para_birimi')} <input name="currency" maxlength="3" pattern="[A-Za-z]{3}" value="${esc(r.currency ?? 'TRY')}"></label>
      <label class="field full">${t('expense-import.aciklama')} <input name="note" maxlength="200" value="${esc(r.note ?? '')}" placeholder="${esc(t('expenses.or_migros_kira'))}"></label>
      <label class="field">${t('expense-import.kategori')} <select name="category">
        <optgroup label="${esc(t('summary.gider'))}">${options(EXPENSE, r.category, spending)}</optgroup>
        <optgroup label="${esc(t('expenses.gelir_2'))}">${options(EXPENSE, r.category, [...INCOME])}</optgroup></select></label>
      <label class="field">${t('tasks.tekrar')} <select name="every">${EVERY.map((e) => `<option value="${e}" ${e === asEvery(r.every) ? 'selected' : ''}>${esc(repeatLabel(e))}</option>`).join('')}</select></label>
      <label class="field">${t('recurring.siradaki_tarih')} <input type="date" name="next" required min="${toLocalInput(oldest.toISOString(), true)}" value="${toLocalInput(r.next, true)}"></label>
      <label class="field">${t('tasks.hatirlatici')} <select name="remind">${REMIND_DAYS.map((d) => `<option value="${d ?? ''}" ${d === (r.remind ?? null) ? 'selected' : ''}>${esc(d === 0 ? t('occasions.o_gun') : remindLabel(d === null ? null : d * 1440))}</option>`).join('')}</select></label>
      ${spaceField('expenses', r)}
      ${existing ? `<label class="check-row field full"><input type="checkbox" name="paused" ${r.paused ? 'checked' : ''}> ${t('recurring.duraklat')}</label>` : ''}
      <p class="hint full">${t('recurring.aciklama')}</p>
    </div>`,
    onDelete: existing ? () => background(remove('expenses', existing.id, existing), t('expenses.silinemedi')) : undefined,
    onSubmit: (f) => {
      const price = parseMoney(val(f, 'price'));
      if (price == null || price < 0.01) {
        const input = f.elements.namedItem('price') as HTMLInputElement;
        input.setCustomValidity(t('expenses.0_01_veya_daha_buyuk_bir'));
        input.reportValidity();
        input.addEventListener('input', () => input.setCustomValidity(''), { once: true });
        return false;
      }
      const day = val(f, 'next');
      const same = !!existing && day === toLocalInput(r.next, true);
      const next = same ? r.next : noon(day).toISOString();
      const remind = val(f, 'remind');
      const note = val(f, 'note');
      const record: Recurring = {
        ...r, price: Math.round(price * 100) / 100, currency: (val(f, 'currency') || 'TRY').toUpperCase(), note,
        category: !existing && val(f, 'category') === 'other' && note ? guessExpenseCategory(note) : val(f, 'category'),
        every: asEvery(val(f, 'every')), next, day: same && r.day ? r.day : new Date(next).getDate(),
        remind: remind === '' ? null : Number(remind), paused: !!(f.elements.namedItem('paused') as HTMLInputElement | null)?.checked,
        _space: readSpaceField(f, r),
      };
      background(save('expenses', record));
    },
  });
}

/** Everything that repeats, and what it comes to in a month. */
export function openRecurring() {
  const dlg = dialog(`<div class="dlg-body"><h2>${t('recurring.tekrarlayanlar')}</h2><div data-list></div></div>
    <div class="dlg-foot"><button type="button" class="btn" data-close>${t('create.kapat')}</button><span class="spacer"></span>
      <button type="button" class="btn primary" data-new>${icons.plus} ${t('recurring.ekle')}</button></div>`);
  const list = dlg.querySelector<HTMLElement>('[data-list]')!;
  let rules: Recurring[] = [];
  const stop = watch('expenses', (docs) => {
    rules = recurringIn(docs);
    const monthly = new Map<string, number>();
    for (const r of rules) if (!r.paused && !isIncome(r.category)) monthly.set(r.currency, (monthly.get(r.currency) ?? 0) + perMonth(Number(r.price), asEvery(r.every)));
    list.innerHTML = rules.length
      ? `${monthly.size ? `<p class="hint">${esc(t('recurring.aylik_ortalama', { p0: [...monthly].map(([c, v]) => money(v, c)).join(' + ') }))}</p>` : ''}
        <div class="recurring-list">${rules.map((r) => `<button type="button" class="recurring-row ${r.paused ? 'paused' : ''}" data-id="${esc(r.id)}">
          <span class="grow"><b>${esc(recurringName(r))}</b><small>${esc(repeatLabel(asEvery(r.every)))} · ${r.paused ? esc(t('recurring.duraklatildi')) : esc(fmtDay(r.next))}${spaceBadge(r)}</small></span>
          <b>${esc(signed(r))}</b></button>`).join('')}</div>`
      : `<p class="hint">${t('recurring.bos')}</p>`;
  });
  dlg.addEventListener('close', stop);
  dlg.addEventListener('click', (e) => {
    const target = e.target as Element;
    if (target.closest('[data-close]')) return dlg.close();
    if (target.closest('[data-new]')) return editRecurring(null);
    const found = rules.find((r) => r.id === target.closest<HTMLElement>('[data-id]')?.dataset.id);
    if (found) editRecurring(found);
  });
}

/** The next few payments, for the expenses screen; empty when nothing is close. */
export function upcomingHtml(docs: Doc[], now = Date.now()) {
  const soon = recurringIn(docs).filter((r) => !r.paused && Date.parse(r.next) < now + 31 * 86_400_000).slice(0, 4);
  if (!soon.length) return '';
  return `<div class="list upcoming"><div class="list-title"><span>${t('recurring.yaklasan')}</span><button class="btn small" data-recurring>${t('recurring.tumu')}</button></div>
    ${soon.map((r) => `<div class="item" data-rule="${esc(r.id)}" tabindex="0" role="button"><div class="grow"><div class="name">${esc(recurringName(r))}</div>
      <div class="sub">${esc(fmtDay(r.next))} · ${esc(repeatLabel(asEvery(r.every)))}${spaceBadge(r)}</div></div>
      <b style="color:${isIncome(r.category) ? 'var(--brand)' : 'inherit'}">${esc(signed(r))}</b></div>`).join('')}</div>`;
}

/** Reminders before payments, for reminders.ts. */
export function paymentReminders(docs: Doc[]) {
  return recurringIn(docs).filter((r) => !r.paused && typeof r.remind === 'number').map((r) => {
    const at = remindTime(r.next, r.remind!);
    return { key: `e:${r.id}@${at}`, at, title: recurringName(r), body: `${signed(r)} · ${fmtDay(r.next)}`, href: '#/expenses' };
  });
}

// Adding the payments that have come

let working = false;
/** Only with everything from the server here: another device may have added, changed or deleted a payment. */
async function addDue() {
  const waiting = () => recurringIn(snapshot('expenses')).filter((r) => !r.paused && Date.parse(r.next) <= Date.now());
  if (working || !waiting().length) return;
  working = true;
  try {
    if (!(await caughtUp())) return;
    const added: string[] = [];
    for (const r of waiting()) {
      const space = typeof r._space === 'string' ? r._space : null;
      if (space && !spacesFor('expenses').some((s) => s.id === space)) continue;
      const every = asEvery(r.every);
      const { dates, next } = due(r.next, every, Number(r.day) || undefined);
      const here = new Set(snapshot('expenses').map((d) => d.id)), binned = new Set(snapshot('trash').map((d) => d.id));
      for (const spent_at of dates) {
        const id = paymentId(r.id, spent_at);
        if (here.has(id) || binned.has(trashId('expenses', id))) continue;
        const record = draft('expenses', { id, amount: Number(r.price), currency: r.currency, category: r.category, note: r.note, spent_at, recurring: r.id, _space: space });
        await save('expenses', record);
        checkBudgetAfterSave(record);
        added.push(recurringName(r));
      }
      // Last, so that a rule cut short here goes on from the same payment.
      await save('expenses', { ...r, next });
    }
    if (added.length) toast(t('recurring.eklendi', { p0: [...new Set(added)].slice(0, 3).join(', ') + (new Set(added).size > 3 ? '…' : '') }));
  } catch (e) {
    console.warn('Recurring payments', e);
  } finally {
    working = false;
  }
}

let stops: (() => void)[] = [];
export function startRecurring() {
  stopRecurring();
  let timer = 0;
  const soon = () => {
    clearTimeout(timer);
    timer = window.setTimeout(() => void addDue(), 3000);
  };
  const hourly = window.setInterval(soon, 3600_000);
  window.addEventListener('online', soon);
  stops = [watch('expenses', soon), () => { clearTimeout(timer); clearInterval(hourly); window.removeEventListener('online', soon); }];
}
export function stopRecurring() {
  stops.forEach((s) => s());
  stops = [];
}
