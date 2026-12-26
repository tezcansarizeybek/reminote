import assert from 'node:assert/strict';
import test from 'node:test';
import {
  activeBudgets, budgetLevel, budgetProgress, byCategory, cleanEntries, habitRate, largest,
  mainCurrency, minutesPerDay, newAlert, percentChange, TOTAL, weekStart,
} from './budget-math.ts';

const at = (y: number, m: number, d: number, h = 12) => new Date(y, m - 1, d, h).toISOString();
const entries = cleanEntries([
  { id: 'a', amount: 100, currency: 'try', category: 'groceries', spent_at: at(2026, 12, 3) },
  { id: 'b', amount: '50.5', currency: 'TRY', category: 'groceries', spent_at: at(2026, 12, 20) },
  { id: 'c', amount: 300, currency: 'TRY', category: 'housing', spent_at: at(2026, 12, 1, 0) },
  { id: 'd', amount: 20, currency: 'USD', category: 'groceries', spent_at: at(2026, 12, 5) },
  { id: 'e', amount: 70, currency: 'TRY', category: 'dining', spent_at: at(2026, 11, 30) },
  { id: 'f', amount: 'abc', currency: 'TRY', category: 'dining', spent_at: at(2026, 12, 5) },
  { id: 'g', amount: 10, currency: 'TRY', category: 'dining', spent_at: 'not a date' },
]);
const december = [new Date(2026, 11, 1), new Date(2027, 0, 1)] as const;

test('entries are cleaned and summed per category in one currency', () => {
  assert.deepEqual(entries.map((e) => e.id), ['a', 'b', 'c', 'd', 'e']);
  assert.equal(entries[0].currency, 'TRY');
  assert.equal(mainCurrency(entries), 'TRY');
  const sums = byCategory(entries, ...december, 'TRY');
  assert.equal(sums.get('groceries'), 150.5);
  assert.equal(sums.get('housing'), 300);
  assert.equal(sums.has('dining'), false);
  assert.deepEqual(largest(entries, ...december, 2).map((e) => e.id), ['c', 'a']);
});

test('percent change needs a previous amount', () => {
  assert.equal(percentChange(150, 100), 50);
  assert.equal(percentChange(50, 100), -50);
  assert.equal(percentChange(10, 0), null);
});

test('budget levels warn from 80% and turn over past 100%', () => {
  assert.equal(budgetLevel(79, 100), 'ok');
  assert.equal(budgetLevel(80, 100), 'warn');
  assert.equal(budgetLevel(100, 100), 'warn');
  assert.equal(budgetLevel(100.01, 100), 'over');
  assert.equal(budgetLevel(5, 0), 'ok');
});

test('progress counts the budget currency and puts the overall budget first', () => {
  const rows = budgetProgress([
    { id: '1', category: 'groceries', amount: 160, currency: 'TRY' },
    { id: '2', category: TOTAL, amount: 1000, currency: 'try' },
    { id: '3', category: 'housing', amount: 250, currency: 'TRY' },
    { id: '4', category: 'groceries', amount: 10, currency: 'USD' },
  ], entries, ...december);
  assert.deepEqual(rows.map((r) => [r.category, r.currency, r.spent, r.level]), [
    [TOTAL, 'TRY', 450.5, 'ok'],
    ['groceries', 'USD', 20, 'over'],
    ['housing', 'TRY', 300, 'over'],
    ['groceries', 'TRY', 150.5, 'warn'],
  ]);
});

test('one budget per category: the viewed space wins, then the latest edit', () => {
  const picked = activeBudgets([
    { id: 'old', category: 'dining', amount: 100, currency: 'TRY', updated_at: '2026-01-01', _space: null },
    { id: 'new', category: 'dining', amount: 200, currency: 'TRY', updated_at: '2026-02-01', _space: null },
    { id: 'home', category: 'transport', amount: 50, currency: 'TRY', updated_at: '2026-01-01', _space: 's1' },
    { id: 'mine', category: 'transport', amount: 60, currency: 'TRY', updated_at: '2026-03-01', _space: null },
    { id: 'zero', category: 'travel', amount: 0, currency: 'TRY' },
  ], 's1');
  assert.equal(picked.get('dining')?.id, 'new');
  assert.equal(picked.get('transport')?.id, 'home');
  assert.equal(picked.has('travel'), false);
});

test('alerts fire once per level and only upwards', () => {
  assert.equal(newAlert(undefined, 'warn'), 'warn');
  assert.equal(newAlert('warn', 'warn'), null);
  assert.equal(newAlert('warn', 'over'), 'over');
  assert.equal(newAlert('over', 'warn'), null);
  assert.equal(newAlert(undefined, 'ok'), null);
});

test('weeks start on Monday', () => {
  assert.deepEqual(weekStart(new Date(2026, 11, 22, 15)), new Date(2026, 11, 21));
  assert.deepEqual(weekStart(new Date(2026, 11, 27)), new Date(2026, 11, 21));
  assert.deepEqual(weekStart(new Date(2026, 11, 21), -1), new Date(2026, 11, 14));
});

test('habit rate counts days since each habit began', () => {
  const start = new Date(2026, 11, 21);
  const today = new Date(2026, 11, 23);
  const rate = habitRate([
    { name: 'Su', created_at: at(2026, 11, 1), done: { '2026-12-21': 1, '2026-12-22': 2 } },
    { name: 'Yürüyüş', created_at: at(2026, 12, 23, 8), done: { '2026-12-23': 1 } },
  ], start, today);
  assert.equal(rate, 75);
  assert.equal(habitRate([], start, today), null);
});

test('focus minutes land on their local day', () => {
  const start = new Date(2026, 11, 21);
  const days = minutesPerDay([
    { started_at: at(2026, 12, 21, 9), minutes: 25 },
    { started_at: at(2026, 12, 21, 23), minutes: 25 },
    { started_at: at(2026, 12, 27, 10), minutes: 50 },
    { started_at: at(2026, 12, 28, 10), minutes: 50 },
    { started_at: at(2026, 12, 22, 10), minutes: 'x' },
  ], start);
  assert.deepEqual(days, [50, 0, 0, 0, 0, 0, 50]);
});

test('habit rate follows the schedule and the daily target', () => {
  const start = new Date(2026, 11, 21), today = new Date(2026, 11, 27);
  const created_at = at(2026, 11, 1);
  assert.equal(habitRate([{ created_at, schedule: 'weekdays', days: [1], done: { '2026-12-21': 1 } }], start, today), 100);
  assert.equal(habitRate([{ created_at, schedule: 'weekly', times: 3, done: { '2026-12-21': 1, '2026-12-22': 1, '2026-12-23': 1 } }], start, today), 100);
  assert.equal(habitRate([{ created_at, target: 8, done: { '2026-12-21': 1 } }], start, today), 0);
});
