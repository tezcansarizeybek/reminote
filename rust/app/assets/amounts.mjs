// How each language writes numbers, money, lengths of time and "3 days ago", taken from the browser's own rules:
//   node rust/app/assets/amounts.mjs
// Writes assets/amounts.json, and tests/amounts.json with examples to check against.
import { writeFileSync } from 'node:fs';

const languages = ['tr', 'en', 'zh-CN', 'hi', 'es', 'ar', 'fr', 'bn', 'pt', 'ru', 'id', 'ur', 'de', 'ja', 'mr'];
const currencies = ['TRY', 'USD', 'EUR', 'GBP', 'JPY', 'INR', 'RUB', 'BRL', 'CNY', 'CHF', 'IDR', 'PKR', 'BDT', 'EGP', 'SAR', 'AED', 'UAH', 'AZN'];
const units = [['year', 'long'], ['month', 'long'], ['week', 'long'], ['day', 'long'], ['day', 'short'], ['week', 'short'], ['hour', 'short'], ['minute', 'short'], ['second', 'short']];
const counts = [0, 1, 2, 3, 4, 5, 11, 12, 21, 22, 25, 100, 101, 1000, 12345];
const where = (text, number) => text.replace(number, '#');
const rules = {}, examples = {};
for (const code of languages) {
  const as = (options) => new Intl.NumberFormat(`${code}-u-nu-latn`, options);
  const parts = as({}).formatToParts(1234567.5), plural = new Intl.PluralRules(code);
  // The unit's words for each kind of number; the first number of a kind stands for all of them.
  const kinds = (write) => Object.fromEntries(counts.toReversed().map((n) => [plural.select(n), where(write(n), as({}).format(n))]));
  const day = new Intl.RelativeTimeFormat(`${code}-u-nu-latn`, { numeric: 'auto' }), far = new Intl.RelativeTimeFormat(`${code}-u-nu-latn`);
  rules[code] = {
    group: parts.find((p) => p.type === 'group').value,
    point: parts.find((p) => p.type === 'decimal').value,
    sizes: parts.filter((p) => p.type === 'integer').map((p) => p.value.length).toReversed().slice(0, 2),
    least: as({}).format(1234).length > 4 ? 4 : 5,
    percent: where(as({ style: 'percent' }).format(0.5), '50'),
    money: Object.fromEntries([...currencies, 'XXZ'].map((currency) => [currency, where(as({ style: 'currency', currency, minimumFractionDigits: 2 }).format(5), as({ minimumFractionDigits: 2 }).format(5))])),
    units: Object.fromEntries(units.map(([unit, unitDisplay]) => [`${unit} ${unitDisplay}`, kinds((n) => as({ style: 'unit', unit, unitDisplay }).format(n))])),
    near: [-2, -1, 0, 1, 2].map((n) => day.format(n, 'day')).map((text) => (/2/.test(text) ? null : text)),
    past: kinds((n) => far.format(-n, 'day')),
    ahead: kinds((n) => far.format(n, 'day')),
  };
  examples[code] = {
    numbers: [0, 5, 1.5, 999, 1234, 1234.56, 12345, 1234567.25, 0.005].map((n) => [n, as({ maximumFractionDigits: 2 }).format(n)]),
    money: currencies.flatMap((currency) => [0.5, 1234.5, 98765.43].map((n) => [n, currency, as({ style: 'currency', currency, minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(n)])),
    units: units.flatMap(([unit, unitDisplay]) => counts.map((n) => [n, `${unit} ${unitDisplay}`, as({ style: 'unit', unit, unitDisplay }).format(n)])),
    days: [-400, -22, -5, -2, -1, 0, 1, 2, 3, 11, 21, 1500].map((n) => [n, day.format(n, 'day')]),
    percent: [0, 7, 100].map((n) => [n, as({ style: 'percent' }).format(n / 100)]),
  };
}
writeFileSync(new URL('./amounts.json', import.meta.url), JSON.stringify(rules, null, 1));
writeFileSync(new URL('../tests/amounts.json', import.meta.url), JSON.stringify(examples));
