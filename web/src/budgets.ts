// Monthly spending limits per expense category, plus an optional overall limit.
import './budgets.css';
import { t } from './i18n';
import { activeBudgets, budgetProgress, cleanEntries, dayKey, newAlert, TOTAL, within, type Level, type Progress } from './budget-math';
import { EXPENSE, INCOME, isIncome } from './food';
import { currentPeriod, periodBoundary, periodDay } from './period';
import { currentUid, defaultSpace, draft, remove, save, snapshot, spacesFor, type Doc } from './sync';
import { background, esc, formDialog, money, toast, val } from './ui';

export type Budget = Doc & { category: string; amount: number; currency: string };

export const budgetCategories = () => [TOTAL, ...Object.keys(EXPENSE).filter((k) => !INCOME.has(k))];
export const budgetLabel = (category: string) => (category === TOTAL ? t('budgets.toplam') : EXPENSE[category] ?? category);

/**
 * New budgets follow the expenses: they go where new expenses go, when that space also
 * shares budgets; otherwise wherever budgets go by default.
 */
export function budgetSpace(): string | null {
  const space = defaultSpace('expenses');
  if (space === null || spacesFor('budgets').some((s) => s.id === space)) return space;
  return defaultSpace('budgets');
}

/** The spending period that holds `date`, by the user's period start day. */
export function periodOf(date = new Date()) {
  const day = periodDay(currentUid());
  const month = currentPeriod(date, day);
  return { start: periodBoundary(month, day), end: periodBoundary(month, day, 1) };
}

export const spendingOf = (docs: Doc[]) => cleanEntries(docs).filter((e) => !isIncome(e.category));

/** Progress of the budgets in force for [start, end). */
export function progressFor(budgets: Budget[], expenses: Doc[], start: Date, end: Date): Progress[] {
  return budgetProgress(activeBudgets(budgets, budgetSpace()).values(), spendingOf(expenses), start, end);
}

const levelText: Record<Level, () => string> = {
  ok: () => t('budgets.yolunda'),
  warn: () => t('budgets.sinira_yakin'),
  over: () => t('budgets.asildi'),
};

/** Rows of bars, spent against limit; colour and words both carry the level. */
export function progressHtml(rows: Progress[]) {
  return rows.map((r) => {
    const percent = Math.round(r.ratio * 100);
    const rest = r.limit - r.spent;
    const detail = rest >= 0 ? t('budgets.kaldi', { p0: money(rest, r.currency) }) : t('budgets.fazla', { p0: money(-rest, r.currency) });
    const label = budgetLabel(r.category);
    return `<div class="budget-row is-${r.level}${r.category === TOTAL ? ' is-total' : ''}">
      <div class="budget-top"><span class="budget-name">${esc(label)}</span>
        <span class="budget-amount"><b>${esc(money(r.spent, r.currency))}</b> / ${esc(money(r.limit, r.currency))}</span></div>
      <div class="bar budget-bar" role="progressbar" aria-label="${esc(label)}" aria-valuemin="0" aria-valuemax="100"
        aria-valuenow="${Math.min(percent, 100)}" aria-valuetext="${esc(`${t('budgets.yuzde', { p0: percent })} · ${levelText[r.level]()}`)}"><span style="width:${Math.min(100, Math.max(r.spent > 0 ? 2 : 0, percent))}%"></span></div>
      <div class="budget-note"><span class="budget-level">${esc(t('budgets.yuzde', { p0: percent }))} · ${esc(levelText[r.level]())}</span><span>${esc(detail)}</span></div>
    </div>`;
  }).join('');
}

/** The editor: an amount per category, one currency for all. Empty removes a budget. */
export function editBudgets(budgets: Budget[], fallbackCurrency = 'TRY') {
  const space = budgetSpace();
  const active = activeBudgets(budgets, space);
  const currency = active.get(TOTAL)?.currency ?? [...active.values()][0]?.currency ?? fallbackCurrency;
  const keys = budgetCategories();
  formDialog({
    title: t('budgets.butceler'),
    body: `<p class="hint">${esc(t('budgets.aciklama'))}</p>
      <label class="field">${t('expenses.para_birimi')} <input name="currency" maxlength="3" pattern="[A-Za-z]{3}" required value="${esc(currency)}"></label>
      <div class="budget-editor">${keys.map((key) => {
        const value = active.get(key)?.amount;
        return `<label class="budget-input${key === TOTAL ? ' is-total' : ''}"><span>${esc(budgetLabel(key))}</span>
          <input name="b_${key}" inputmode="decimal" placeholder="—" value="${value ? esc(String(value)) : ''}" aria-label="${esc(budgetLabel(key))}"></label>`;
      }).join('')}</div>`,
    onSubmit: (form) => {
      const code = (val(form, 'currency') || 'TRY').toUpperCase();
      const amounts = new Map<string, number | null>();
      for (const key of keys) {
        const raw = val(form, `b_${key}`).replace(/\s/g, '').replace(',', '.');
        const amount = raw === '' ? null : Number(raw);
        if (amount !== null && !(Number.isFinite(amount) && amount >= 0)) {
          const input = form.elements.namedItem(`b_${key}`) as HTMLInputElement;
          input.setCustomValidity(t('budgets.gecerli_tutar'));
          input.reportValidity();
          input.addEventListener('input', () => input.setCustomValidity(''), { once: true });
          return false;
        }
        amounts.set(key, amount === null ? null : Math.round(amount * 100) / 100);
      }
      const work: Promise<unknown>[] = [];
      for (const [key, amount] of amounts) {
        const existing = active.get(key);
        if (amount && amount > 0) {
          if (!existing) work.push(save('budgets', draft<Budget>('budgets', { category: key, amount, currency: code, _space: space } as Partial<Budget>)));
          else if (existing.amount !== amount || existing.currency !== code) work.push(save('budgets', { ...existing, amount, currency: code }));
        } else if (existing) {
          work.push(remove('budgets', existing.id, existing));
        }
      }
      if (work.length) background(Promise.all(work));
    },
  });
}

// Alerts after saving an expense

const alertKey = () => `budgets.alerts:${currentUid() ?? ''}`;
function readAlerts(): Record<string, Level> {
  try { return JSON.parse(localStorage.getItem(alertKey()) ?? '{}') ?? {}; } catch { return {}; }
}
function writeAlerts(alerts: Record<string, Level>) {
  try { localStorage.setItem(alertKey(), JSON.stringify(alerts)); } catch { /* Alerts may repeat on this device then. */ }
}

/**
 * After an expense is saved: tells the user when its category (or the overall budget) has
 * crossed 80% or 100% for the first time in the current period.
 */
export function checkBudgetAfterSave(expense: Doc) {
  if (isIncome(expense.category)) return;
  const { start, end } = periodOf();
  const [saved] = cleanEntries([expense]);
  if (!saved || !within(saved.spent_at, start, end)) return;
  // The local store may not show the new record yet; put it in by hand.
  const expenses = [...snapshot('expenses').filter((d) => d.id !== expense.id), expense];
  const rows = progressFor(snapshot<Budget>('budgets'), expenses, start, end)
    .filter((r) => r.currency === saved.currency && (r.category === saved.category || r.category === TOTAL));
  const period = dayKey(start);
  const alerts = Object.fromEntries(Object.entries(readAlerts()).filter(([k]) => k.startsWith(period + '|')));
  let worst: { row: Progress; level: Level } | null = null;
  for (const row of rows) {
    const key = `${period}|${row.category}|${row.currency}`;
    const level = newAlert(alerts[key], row.level);
    if (row.level !== 'ok') alerts[key] = alerts[key] === 'over' ? 'over' : row.level;
    if (level && (!worst || (level === 'over' && worst.level === 'warn') || (level === worst.level && worst.row.category === TOTAL))) worst = { row, level };
  }
  writeAlerts(alerts);
  if (!worst) return;
  const { row, level } = worst;
  toast(level === 'over'
    ? t('budgets.asildi_uyari', { p0: budgetLabel(row.category), p1: money(row.spent - row.limit, row.currency) })
    : t('budgets.yaklasti_uyari', { p0: budgetLabel(row.category), p1: Math.round(row.ratio * 100) }));
}
