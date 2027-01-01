// What the web client reads from receipts and statements, for src/house/statement.rs to agree with:
//   TZ=Europe/Istanbul node --experimental-strip-types rust/app/tests/statements.mts
import { createHash } from 'node:crypto';
import { writeFileSync } from 'node:fs';
import { readReceipt, readStatement } from '../../../web/src/expense-parser.ts';

let seed = 7;
const random = (n: number) => (seed = (seed * 1103515245 + 12345) % 2147483648) % n;
const pick = <T>(list: readonly T[]) => list[random(list.length)];
const many = <T>(n: number, make: () => T) => Array.from({ length: n }, make);
const two = (n: number) => String(n).padStart(2, '0');
const date = () => { const d = two(1 + random(28)), m = two(1 + random(12)); return pick([`${d}.${m}.2026`, `2026-${m}-${d}`, `${d}/${m}/26`, `${d}.${m}.2026 14:35`, `"${d}.${m}.2026"`, '31.02.2026', `2026-${m}-${d}T12:30`]); };
const sum = () => pick(['129,90', '-1.250,50', '1,250.50', '1 250,50', '−45,00', '0,00', '12.5', '12.345.678,90', '99.99', '+7,25', '101 129,90']);
const name = () => pick(['MIGROS', 'A101', 'MIGROS 101', 'Starbucks İstanbul', 'TR12 0006 1005 1978 6457 8413 26 KİRA', 'GELEN HAVALE AYŞE', 'FAST Ahmet Ünlü', 'TOPLAM', 'İADE TRENDYOL', 'Önceki dönem bakiyesi', 'ŞOK', 'x', 'EFT ışık elektrik', 'Kart ödeme', '4543 1234 5678 9012 NETFLIX.COM']);
const row = () => pick([() => `${date()} ${name()} ${sum()} ${pick(['TL', '', '₺', 'USD', '€', sum()])}`, () => `${date()};${name()};${sum()};${sum()}`, () => `${date()} ${sum()} ${sum()} ${name()}`, () => `${date()} ${sum()}`, () => name(), () => `${date()} ${name()}`, () => sum(), () => ''])();
const line = () => pick(['MİGROS TİCARET A.Ş.', 'FİŞ NO: 0042', 'TARİH: 03.11.2026 SAAT: 18:05', 'Ara Toplam 110,00', 'KDV 10,00', 'GENEL TOPLAM', 'GENEL TOPLAM 1.120,50 TL', 'TOPLAM *129,90', 'Toplam tutar: 45,00', 'NAKİT 200,00', 'PARA ÜSTÜ 70,10', '129,90', 'Ekmek 12,50', 'Total 12.99 USD', 'Amount due', '€ 45,10', 'Hoşgeldiniz', 'KREDİ KARTI 88,80', '12/10/26', 'T', '']);
const day = (d: Date) => d.toLocaleDateString('sv-SE');
const ids = (rows: { source: string }[]) => { const seen = new Map<string, number>(); return rows.map(({ source }) => { const n = (seen.get(source) ?? 0) + 1; seen.set(source, n); return createHash('sha256').update(`statement:${source}:${n}`).digest('hex').slice(0, 24); }); };
writeFileSync(new URL('./statements.json', import.meta.url), JSON.stringify({
  statements: many(300, () => {
    const text = many(1 + random(8), row).join(pick(['\n', '\r\n'])), rows = readStatement(text), all = ids(rows);
    return { text, rows: rows.map((r, i) => [all[i], day(r.date), r.description, r.signedAmount, r.currency, r.transfer, r.incoming]) };
  }),
  receipts: many(200, () => { const text = many(2 + random(8), line).join('\n'), r = readReceipt(text); return { text, note: r.note, amount: r.amount ?? null, currency: r.currency, day: r.spent_at ? day(new Date(r.spent_at)) : null }; }),
}));
