// Questions about products, money and habits with the web client's answers, for src/house:
//   node --experimental-strip-types rust/app/tests/house.mts
import { createRequire } from 'node:module';
import { readFileSync, writeFileSync } from 'node:fs';
import { loadCore } from '../../../web/src/core.ts';
import { parts, typedMention } from '../../../web/src/comment-text.ts';
import { ingredientName } from '../../../web/src/ingredient-name.ts';
import { missingIngredients, neededIngredients, sameProduct } from '../../../web/src/meal-plan.ts';
import { spreadTimes } from '../../../web/src/daily-times.ts';
import { counterAlerts, nextMilestone, parseMoment, span } from '../../../web/src/elapsed.ts';
import { parseMoney } from '../../../web/src/money.ts';
import { completion, dayKey, isDueOn, level, streaks } from '../../../web/src/streaks.ts';

// food.ts and period.ts are written for a bundler, and their labels for a page.
const { buildSync } = createRequire(new URL('../../../web/package.json', import.meta.url))('esbuild');
const web = (file: string) => new URL(`../../../web/src/${file}`, import.meta.url).pathname;
const load = async (file: string) => {
  const { outputFiles } = buildSync({ entryPoints: [web(file)], bundle: true, write: false, format: 'esm', platform: 'node', external: ['./i18n', './ui'] });
  const text = outputFiles[0].text.replace(/import \{[^}]*\} from "\.\/(i18n|ui)";/g, (_: string, m: string) => (m === 'i18n' ? 'const t = (k) => k;' : 'const esc = (s) => s;'));
  return import(`data:text/javascript;base64,${Buffer.from(text).toString('base64')}`);
};
const { parseFood, guessFoodCategory, foodKey, combineAmounts, guessExpenseCategory } = await load('food.ts');
const { periodBoundary, currentPeriod } = await load('period.ts');

await loadCore(readFileSync(web('core.wasm')));

let seed = 11;
const random = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
const pick = <T>(list: T[]) => list[random(list.length)];
const many = <T>(n: number, make: () => T) => Array.from({ length: n }, make);
const amounts = ['', '2 ', '1,5 ', '0.75 ', '1/2 ', '1 1/2 ', '1½ ', '½ ', '2-3 ', '2 – 3,5 ', 'yarım ', 'Çeyrek ', '1/0 ', '3 1/0 ', '10', '2 - 3/4 '];
const units = ['', 'kg ', 'KG ', 'adet ', 'litreden ', 'su bardağı ', 'Yemek Kaşığı ', 'demet ', 'tane ', 'cups ', 'diş ', 'gr ', 'paketten ', 'l'];
const names = ['domates', 'Tam yağlı SÜT', 'zeytinyağı', 'yeşil zeytin', 'IŞIKLI kedi maması', 'İrmik', 'pul biber', 'kuru fasulye', 'bulaşık deterjanı', 'et', 'eti cin', 'su', 'Maden suyu (6’lı)', 'havuç,limon', 'xyz', 'tuvalet kağıdı', 'unlu mamul', 'ton balığı'];
const moment = () => { const d = `${1990 + random(45)}-${String(1 + random(12)).padStart(2, '0')}-${String(1 + random(31)).padStart(2, '0')}`, t = pick(['', 'T09:30', 'T23:59', 'T00:00']); return parseMoment(d + t) ? d + t : '2024-02-29' + t; };
const texts = [...new Set(many(700, () => pick(amounts) + pick(units) + pick(names)))].concat('', ' ', '5', '2 kg', 'yarım');
const people = [{ uid: 'a', email: 'ali@x.test' }, { uid: 'c', email: 'ali.can@x.test' }, { uid: 'b1', email: 'Bora@x.test' }, { uid: 'b2', email: 'bora@y.test' }, { uid: 's', email: 'şule+ev@x.test' }, { uid: 'n', email: '' }];
const bits = ['@ali', '@Ali.can', "@ali'ye", '@ali.', '@ali.x', 'x@ali', '.@ali', '@bora', '@bora@y.test', '@BORA@x.test,', '@şule+ev', '@alican', 'https://a.test/b).', 'http://', 'HTTPS://x.y?q=1&r="', '(@ali)', 'merhaba', '@', '@yok', '\n', '“@ali”', 'https://a.test/@ali'];
const q = [null, 1, 2.5, 500], u = [null, 'kg', 'g', 'l', 'ml', 'pcs', 'paket'];
const day = (d: Date) => dayKey(d);
const past = (n: number) => new Date(2027, 0, 20 - n);
const habit = () => {
  const target = pick([1, 1, 1, 3, 8]), done: Record<string, number> = {}, keep = random(10);
  for (let i = 0; i < 90; i++) if (random(10) < keep) done[day(past(i))] = pick([target, target, target, 1, target + 1]);
  return { schedule: pick(['daily', 'weekdays', 'weekly']), days: pick([[1, 2, 3, 4, 5], [0, 6], [3], []]), times: 1 + random(7), target, done, created_at: `${day(past(random(120)))}T12:00:00.000Z` };
};
writeFileSync(new URL('./house.json', import.meta.url), JSON.stringify({
  food: texts.map((text) => ({ text, read: parseFood(text), aisle: guessFoodCategory(text), key: foodKey(text) })),
  add: many(200, () => { const a = [pick(q), pick(u)], b = [pick(q), pick(u)]; return { a, b, sum: combineAmounts(a[0], a[1], b[0], b[1]) }; }),
  money: ['1.250', '1.250,50', '1,250.50', '1 250,5', '1234.5', '12', '0,5', '0.500', '1.2.3', '1.25', ',5', '-3', 'abc', '', '1.234.567', '1.234.567,8', '12,34,56', '1,23.4', '1.000.00', '12.', '1.250,', '999,999', '01.250', '5,000.1.2'].map((text) => ({ text, read: parseMoney(text) })),
  spent: ['Migros haftalık', 'KİRA ocak', 'Starbucks', 'diş hekimi', 'Su faturası', 'xyz', 'Netflix', 'Maaş', 'IŞIK elektrik', 'oyuncak'].map((text) => ({ text, category: guessExpenseCategory(text) })),
  periods: many(150, () => { const d = new Date(2026 + random(3), random(12), 1 + random(31)), n = 1 + random(31), m = currentPeriod(d, n); return { date: day(d), day: n, bounds: [day(periodBoundary(m, n)), day(periodBoundary(m, n, 1))] }; }),
  habits: many(200, () => {
    const h = habit() as any, today = day(past(random(20))), { current, best } = streaks(h, today) as any;
    const kept = completion(h, today, 30, day(new Date(h.created_at)));
    return { habit: h, today, answer: { current, best, due: isDueOn(h, today), level: level(h, today), kept: kept === null ? null : Math.round(kept * 10000) } };
  }),
  comments: many(400, () => { const text = many(1 + random(5), () => pick(bits)).join(pick([' ', ' ', ''])), typed = typedMention(text, text.length); return { text, people, parts: parts(text, people), typed: typed && [typed.from, typed.query] }; }),
  buy: [...texts.slice(0, 200), '1 dal maydanoz', '2 yemek kaşığı zeytinyağı', 'soğan, ince doğranmış', '1,5 su bardağı un (elenmiş)', 'ılık su', '3 large eggs', '2 cups of flour', 'tuz isteğe göre', 'incir', 'yarım demet dereotu', 'bir tutam tuz; biber', 'ışkın', ''].map((line) => ({ line, name: ingredientName(line) })),
  same: many(150, () => { const list = ['domates', 'Cherry domates', 'DOMATES', 'süt', 'sut', 'sütlaç', 'ıspanak', 'İspanak', 'zeytin', 'zeytinyağı', '', 'kâğıt', 'kağıt'], a = pick(list), b = pick(list); return { a, b, same: sameProduct(a, b) }; }),
  plan: many(80, () => {
    const some = () => ({ name: pick(['un', 'Süt', 'domates', 'Tuz', 'yumurta', 'cherry domates']), quantity: pick([null, 1, 250, 1.5]), unit: pick([null, 'g', 'kg', 'ml', 'l', 'pcs']) });
    const recipes = ['a', 'b', 'c'].map((id) => ({ id, title: id.toUpperCase(), servings: pick([null, '4 kişilik', '2-3', '6']), ingredients: many(1 + random(4), () => ({ raw: 'x', ...some() })) }));
    const meals = many(random(6), () => ({ date: '2027-01-01', slot: 'dinner', title: 'x', recipe_id: pick(['a', 'b', 'c', 'yok', null]), servings: pick([null, 2, 8]) })), fridge = many(random(4), some), list = many(random(3), some);
    const needed = neededIngredients(meals, recipes);
    return { recipes, meals, fridge, list, needed, missing: missingIngredients(needed, fridge, list) };
  }),
  spans: many(300, () => {
    const from = moment(), to = moment(), a = parseMoment(from)!, b = parseMoment(to)!, s = span(a, b), m = nextMilestone(a, b);
    return { from, to, span: [s.years, s.months, s.days, s.hours, s.minutes, s.totalDays], next: m && [m.kind, m.n, m.inDays] };
  }),
  alerts: many(120, () => {
    const now = pick(['2026-12-30T12:00', '2027-01-01T08:00']), date = pick([moment(), '2026-12-31', '2027-01-02', '2026-09-24', '2026-01-01']), remind = pick([null, 0, 1, 3, 7, 'daily'] as const);
    return { now, date, remind, at: counterAlerts(date, remind, '08:30', parseMoment(now)!).map((a) => `${day(a.at)} ${a.at.toTimeString().slice(0, 5)}`) };
  }),
  rings: many(60, () => { const t = () => `${String(random(24)).padStart(2, '0')}:${String(random(60)).padStart(2, '0')}`, c = { from: t(), until: pick([t(), t(), '', 'x']), count: random(30) }; return { ...c, times: spreadTimes(c.from, c.until, c.count) }; }),
}));
