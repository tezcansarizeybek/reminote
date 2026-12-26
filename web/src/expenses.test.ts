import assert from 'node:assert/strict';
import test from 'node:test';
import { readReceipt, readStatement } from './expense-parser.ts';
import { currentPeriod, periodBoundary } from './period.ts';

test('short months clamp the boundary without changing the selected day', () => {
  const day = 31;
  const before = currentPeriod(new Date(2026, 1, 27, 23, 59), day);
  const after = currentPeriod(new Date(2026, 1, 28), day);
  assert.deepEqual(periodBoundary(before, day), new Date(2026, 0, 31));
  assert.deepEqual(periodBoundary(before, day, 1), new Date(2026, 1, 28));
  assert.deepEqual(periodBoundary(after, day, 1), new Date(2026, 2, 31));
  assert.deepEqual(currentPeriod(new Date(2026, 0, 14), 15), new Date(2025, 11, 1));
});

test('receipt total prefers amount due over subtotal and taxes', () => {
  const receipt = readReceipt('MIGROS MARKET\n2025-03-18\nARA TOPLAM 1.250,00 TL\nKDV 50,00 TL\nÖDENECEK TUTAR\n1.300,00 TL');
  assert.equal(receipt.amount, 1300);
  assert.equal(receipt.currency, 'TRY');
  assert.equal(new Date(receipt.spent_at!).getDate(), 18);
  assert.equal(readReceipt('ÜRÜN 50,00 TL').amount, undefined);
});

test('statement preserves signed amounts and flags incoming transfers', () => {
  const rows = readStatement('18.12.2026;Market testi;75,50 TL\n18.12.2026;-50,00 1.250,00 TEMASSIZ ÖDEME\n18.12.2026;Gelen EFT;500,00 TL\n30.02.2026;Geçersiz;50,00 TL');
  assert.deepEqual(rows.map((row) => row.signedAmount), [75.5, -50, 500]);
  assert.equal(rows[1].description, 'TEMASSIZ ÖDEME');
  assert.ok(rows[2].incoming && rows[2].transfer);
});

test('a shop number is not taken for thousands', () => {
  const [a, b] = readStatement('15.12.2026 MIGROS 101 129,90 TL\n15.12.2026 A101 129,90 TL');
  assert.deepEqual([a.signedAmount, a.description], [129.9, 'MIGROS 101']);
  assert.deepEqual([b.signedAmount, b.description], [129.9, 'A101']);
  assert.equal(readStatement('15.12.2026 CARREFOUR 1 250,00 EUR', true)[0].signedAmount, 1250);
});
