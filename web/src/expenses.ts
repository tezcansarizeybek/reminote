import { bindRecordMenu, recordMenuButton } from './record-menu';
import { locale, t } from './i18n';
import { icons } from './icons';
// Expenses: a month at a time, totals, spending by category, add and edit entries.

import { EXPENSE, guessExpenseCategory, INCOME, isIncome, options } from './food';
import { parseMoney } from './money';
import { currentPeriod, periodBoundary, periodDay, setPeriodDay } from './period';
import { routes } from './routes';
import { currentUid, draft, remove, save, watch, type Doc } from './sync';
import { readSpaceField, spaceBadge, spaceField } from './sharing';
import { asEvery, EVERY } from './recurring-dates';
import { editRecurring, openRecurring, recurringIn, repeatExpense, upcomingHtml } from './recurring';
import { repeatLabel } from './tasks';
import { checkBudgetAfterSave, editBudgets, progressFor, progressHtml, type Budget } from './budgets';
import { background, emptyState, esc, fmtDay, formDialog, money, toLocalInput, val } from './ui';

export type Expense = Doc & { amount: number; currency: string; category: string; note: string; spent_at: string };

const spendingKeys = Object.keys(EXPENSE).filter((k) => !INCOME.has(k));
const incomeKeys = [...INCOME];

export function editExpense(existing: Expense | null, income = false, preset: Partial<Expense> = {}) {
  const e = existing ?? draft<Expense>('expenses', { category: income ? 'salary' : 'other', spent_at: new Date().toISOString(), ...preset } as Partial<Expense>);
  const asIncome = existing ? isIncome(existing.category) : income;
  formDialog({
    title: existing ? t("expenses.kaydi_duzenle") : asIncome ? t("expenses.gelir_ekle") : t("create.harcama_ekle"),
    body: `<div class="form-grid">
      <label class="field">${t("expense-import.tutar")} <input name="amount" inputmode="decimal" required value="${e.amount == null ? '' : Math.round(e.amount * 100) / 100}" placeholder="0,00"></label>
      <label class="field">${t("expenses.para_birimi")} <input name="currency" maxlength="3" pattern="[A-Za-z]{3}" value="${esc(e.currency ?? 'TRY')}"></label>
      <label class="field full">${t("expense-import.aciklama")} <input name="note" value="${esc(e.note ?? '')}" placeholder="${esc(t("expenses.or_migros_kira"))}"></label>
      <label class="field">${t("expense-import.kategori")} <select name="category">${options(EXPENSE, e.category, asIncome ? incomeKeys : spendingKeys)}</select></label>
      <label class="field">${t("expenses.tarih")} <input type="datetime-local" name="spent_at" value="${toLocalInput(e.spent_at)}"></label>
      ${spaceField('expenses', e)}
      ${existing ? '' : `<label class="field">${t('tasks.tekrar')} <select name="every"><option value="">${t('tasks.tekrarlanmaz')}</option>${EVERY.map((v) => `<option value="${v}">${esc(repeatLabel(v))}</option>`).join('')}</select></label>`}
    </div>`,
    onDelete: existing ? () => background(remove('expenses', existing.id, existing), t("expenses.silinemedi")) : undefined,
    onSubmit: (f) => {
      const amount = parseMoney(val(f, 'amount'));
      if (amount == null || amount < 0.01) {
        const input = f.elements.namedItem('amount') as HTMLInputElement;
        input.setCustomValidity(t("expenses.0_01_veya_daha_buyuk_bir"));
        input.reportValidity();
        input.addEventListener('input', () => input.setCustomValidity(''), { once: true });
        return false;
      }
      const note = val(f, 'note');
      let category = val(f, 'category');
      if (!existing && category === 'other' && note) category = guessExpenseCategory(note);
      const when = val(f, 'spent_at');
      const record: Expense = {
        ...e,
        _space: readSpaceField(f, e),
        amount: Math.round(amount * 100) / 100,
        currency: (val(f, 'currency') || 'TRY').toUpperCase(),
        note,
        category,
        spent_at: when ? new Date(when).toISOString() : e.spent_at,
      };
      const every = val(f, 'every');
      background(save('expenses', record).then(() => {
        checkBudgetAfterSave(record);
        if (every) return repeatExpense(record, asEvery(every));
      }));
    },
  });
}

routes.expenses = (host, ctx) => {
  let rows: Expense[] = [];
  let budgets: Budget[] = [];
  let all: Doc[] = [];
  let mainCurrency = 'TRY';
  let day = periodDay(currentUid());
  let month = currentPeriod(new Date(), day);
  host.innerHTML = `
    <div class="page-head expense-head"><h2 class="module-heading">${t("expenses.harcamalar", { p0: (icons.wallet) })}</h2>
      <button class="btn" id="budgetsBtn">${icons.chart}${t('budgets.butceler')}</button><button class="btn" id="recurringBtn">${icons.repeat}${t('recurring.tekrarlayanlar')}</button><button class="btn" id="income">${icons.coins}${t("expenses.gelir")}</button><button class="btn" id="importDoc">${t("expenses.belge_aktar", { p1: (icons.document) })}</button></div>
    <div class="period-panel">
      <div class="period-nav" aria-label="${esc(t("expenses.harcama_donemi"))}">
        <button class="icon-btn" id="prev" aria-label="${esc(t("expenses.onceki_donem"))}">‹</button>
        <b id="month" aria-live="polite"></b>
        <button class="icon-btn" id="next" aria-label="${esc(t("expenses.sonraki_donem"))}">›</button>
      </div>
      <button class="btn" id="periodSettings">${t("expenses.donem_gunu")}</button>
    </div>
    <div class="stats money-stats" id="stats"></div>
    <section class="budget-panel" id="budgets" aria-label="${esc(t('budgets.butceler'))}"></section>
    <div id="upcoming"></div>
    <div class="list" id="cats"></div>
    <div id="days" style="margin-top:14px"></div>`;
  const $ = (s: string) => host.querySelector<HTMLElement>(s)!;

  const render = () => {
    const start = periodBoundary(month, day);
    const end = periodBoundary(month, day, 1);
    const last = new Date(end.getFullYear(), end.getMonth(), end.getDate() - 1);
    const label = new Intl.DateTimeFormat(locale(), { day: 'numeric', month: 'short', year: 'numeric' });
    $('#month').textContent = label.formatRange(start, last);
    ($('#next') as HTMLButtonElement).disabled = month >= currentPeriod(new Date(), day);
    const q = ctx.query().toLocaleLowerCase(locale());
    const inMonth = rows
      .filter((r) => {
        const d = new Date(r.spent_at);
        return d >= start && d < end;
      })
      .filter((r) => !q || `${r.note} ${EXPENSE[r.category] ?? ''}`.toLocaleLowerCase(locale()).includes(q))
      .sort((a, b) => Date.parse(b.spent_at) - Date.parse(a.spent_at));
    // Totals per currency; the main one (most entries) leads.
    const totals = new Map<string, { out: number; in: number; count: number }>();
    for (const r of inMonth) {
      const running = totals.get(r.currency) ?? { out: 0, in: 0, count: 0 };
      if (isIncome(r.category)) running.in += r.amount;
      else running.out += r.amount;
      running.count++;
      totals.set(r.currency, running);
    }
    const main = [...totals.keys()].sort((a, b) => totals.get(b)!.count - totals.get(a)!.count)[0] ?? 'TRY';
    mainCurrency = main;
    const progress = progressFor(budgets, rows, start, end);
    $('#budgets').innerHTML = progress.length
      ? `<div class="list-title"><span>${t('budgets.butce_durumu')}</span><button class="btn" data-budgets>${t('budgets.duzenle')}</button></div>
        <div class="budget-list">${progressHtml(progress)}</div>`
      : `<div class="budget-empty"><span>${t('budgets.henuz_butce_yok')}</span><button class="btn" data-budgets>${t('budgets.butce_belirle')}</button></div>`;
    const total = totals.get(main) ?? { out: 0, in: 0, count: 0 };
    const others = [...totals.entries()].filter(([c]) => c !== main).map(([c, v]) => money(v.out, c)).join(' · ');
    $('#stats').innerHTML = `
      <div class="stat lead"><div class="k">${t("expenses.harcanan")}</div><div class="v">${money(total.out, main)}</div>${others ? `<div class="sub">+ ${esc(others)}</div>` : ''}</div>
      <div class="stat"><div class="k">${t("expenses.gelir_2")}</div><div class="v">${money(total.in, main)}</div></div>
      <div class="stat"><div class="k">${t("expenses.net")}</div><div class="v" style="color:${total.in - total.out < 0 ? 'var(--danger)' : 'var(--brand)'}">${money(total.in - total.out, main)}</div></div>`;
    const byCat = new Map<string, number>();
    for (const r of inMonth) if (!isIncome(r.category) && r.currency === main) byCat.set(r.category, (byCat.get(r.category) ?? 0) + r.amount);
    const cats = [...byCat.entries()].sort((a, b) => b[1] - a[1]);
    $('#cats').innerHTML = cats.length
      ? `<div class="list-title">${t("expenses.kategoriler")}</div>${cats
          .map(
            ([c, v]) => `<div class="item" style="cursor:default"><div class="grow"><div class="name">${esc(EXPENSE[c] ?? c)}</div>
              <div class="bar"><span style="width:${Math.max(2, (v / total.out) * 100).toFixed(1)}%"></span></div></div>
              <b>${money(v, main)}</b><span class="pill">%${Math.round((v / total.out) * 100)}</span></div>`,
          )
          .join('')}`
      : '';
    $('#cats').classList.toggle('hidden', !cats.length);
    const days = new Map<string, Expense[]>();
    for (const r of inMonth) {
      const k = toLocalInput(r.spent_at, true);
      const list = days.get(k) ?? [];
      list.push(r);
      days.set(k, list);
    }
    $('#days').innerHTML = inMonth.length
      ? [...days.values()]
          .map(
            (list) => `<div class="list"><div class="list-title">${fmtDay(list[0].spent_at)}</div>${list
              .map(
                (r) => `<div class="item" data-id="${r.id}" tabindex="0"><div class="grow"><div class="name">${esc(r.note || EXPENSE[r.category] || t("expenses.harcama"))}</div>
                  <div class="sub">${esc(EXPENSE[r.category] ?? r.category)}${spaceBadge(r)}</div></div>
                  <b style="color:${isIncome(r.category) ? 'var(--brand)' : 'inherit'}">${isIncome(r.category) ? '+' : '−'}${money(r.amount, r.currency)}</b>${recordMenuButton()}</div>`,
              )
              .join('')}</div>`,
          )
          .join('')
      : emptyState(icons.wallet, t("expenses.bu_donemde_kayit_yok"));
  };

  bindRecordMenu<Expense>($('#days'), 'expenses', (id) => rows.find((row) => row.id === id), editExpense);
  $('#days').addEventListener('click', (e) => {
    const id = (e.target as HTMLElement).closest<HTMLElement>('.item')?.dataset.id;
    const r = rows.find((x) => x.id === id);
    if (r) editExpense(r);
  });
  $('#prev').addEventListener('click', () => {
    month.setMonth(month.getMonth() - 1);
    render();
  });
  $('#next').addEventListener('click', () => {
    if (month >= currentPeriod(new Date(), day)) return;
    month.setMonth(month.getMonth() + 1);
    render();
  });
  $('#importDoc').addEventListener('click', () => { void import('./expense-import').then((module) => module.openExpenseImport()); });
  $('#periodSettings').addEventListener('click', () => formDialog({
    title: t("expenses.harcama_donemi"),
    body: `<label class="field">${t("expenses.her_ayin_baslangic_gunu")} <input type="number" name="day" min="1" max="31" step="1" value="${day}" required></label>
      <p class="hint">${t("expenses.secilen_gun_yeni_doneme_sayilir_daha")}</p>`,
    onSubmit: (form) => {
      day = Number(val(form, 'day'));
      setPeriodDay(currentUid(), day);
      month = currentPeriod(new Date(), day);
      render();
    },
  }));
  $('#recurringBtn').addEventListener('click', openRecurring);
  const openRule = (e: Event) => {
    const target = e.target as HTMLElement;
    if (target.closest('[data-recurring]')) return openRecurring();
    const found = recurringIn(all).find((r) => r.id === target.closest<HTMLElement>('[data-rule]')?.dataset.rule);
    if (found) editRecurring(found);
  };
  $('#upcoming').addEventListener('click', openRule);
  $('#upcoming').addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.target as HTMLElement).dataset.rule) openRule(e); });
  $('#income').addEventListener('click', () => editExpense(null, true));
  $('#budgetsBtn').addEventListener('click', () => editBudgets(budgets, mainCurrency));
  $('#budgets').addEventListener('click', (e) => {
    if ((e.target as HTMLElement).closest('[data-budgets]')) editBudgets(budgets, mainCurrency);
  });
  const stopBudgets = watch<Budget>('budgets', (docs) => {
    budgets = docs;
    render();
  });
  const stop = watch<Expense>('expenses', (docs) => {
    all = docs;
    $('#upcoming').innerHTML = upcomingHtml(docs);
    rows = docs
      .filter((d) => Number.isFinite(Number(d.amount)) && typeof d.spent_at === 'string' && Number.isFinite(Date.parse(d.spent_at)))
      .map((d) => ({ ...d, amount: Number(d.amount), currency: /^[A-Za-z]{3}$/.test(d.currency) ? d.currency.toUpperCase() : 'TRY' }));
    render();
  });
  return { stop: () => { stop(); stopBudgets(); }, refresh: render, searchPlaceholder: t("expenses.harcamalarda_ara") };
};
