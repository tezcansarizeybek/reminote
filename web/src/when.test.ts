import assert from 'node:assert/strict';
import test from 'node:test';
import { parseWhen } from './when.ts';

// A Friday.
const now = new Date(2026, 11, 25, 14, 0);
const is = (text: string, due: [number, number, number, number, number] | null, rest?: string) => {
  const got = parseWhen(text, now);
  if (!due) return assert.equal(got, null, text);
  const [y, m, d, h, min] = due;
  assert.equal(got?.due.toString(), new Date(y, m - 1, d, h, min).toString(), text);
  if (rest !== undefined) assert.equal(got!.rest, rest, text);
};

test('Turkish', () => {
  is("Yarın 9'da dişçi", [2026, 12, 26, 9, 0], 'dişçi');
  is('Dişçi yarın 15:30', [2026, 12, 26, 15, 30], 'Dişçi');
  is("akşam 8'de Ayşe'yi ara", [2026, 12, 25, 20, 0], "Ayşe'yi ara");
  is('yarın sabah koşu', [2026, 12, 26, 9, 0], 'koşu');
  is('Salı günü toplantı', [2026, 12, 29, 9, 0], 'toplantı');
  is('haftaya cuma sunum', [2027, 1, 1, 9, 0], 'sunum');
  is('cumartesi piknik', [2026, 12, 26, 9, 0], 'piknik');
  is('cuma saat 16 rapor', [2026, 12, 25, 16, 0], 'rapor');
  is('cuma rapor', [2027, 1, 1, 9, 0], 'rapor');
  is('3 gün sonra fatura', [2026, 12, 28, 9, 0], 'fatura');
  is('20 dakika sonra ocağı kapat', [2026, 12, 25, 14, 20], 'ocağı kapat');
  is("15 Ocak'ta vize randevusu 14:30", [2027, 1, 15, 14, 30], 'vize randevusu');
  is('1 ay sonra diş kontrolü', [2027, 1, 25, 9, 0], 'diş kontrolü');
  is('03.02.2027 sınav', [2027, 2, 3, 9, 0], 'sınav');
  is('saat 10 ilaç', [2026, 12, 26, 10, 0], 'ilaç');
  is("3'te kargo", [2026, 12, 25, 15, 0], 'kargo');
  is('Yarına ekmek', [2026, 12, 26, 9, 0], 'ekmek');
  is('öbür gün yıkama', [2026, 12, 27, 9, 0], 'yıkama');
});
test('English', () => {
  is('Dentist tomorrow at 9', [2026, 12, 26, 9, 0], 'Dentist');
  is('call mom next Monday 5pm', [2026, 12, 28, 17, 0], 'call mom');
  is('In 2 weeks renew passport', [2027, 1, 8, 9, 0], 'renew passport');
  is('Friday 5:30 pm drinks', [2026, 12, 25, 17, 30], 'drinks');
  is('Report January 15', [2027, 1, 15, 9, 0], 'Report');
});
test('ordinary titles stay alone', () => {
  for (const s of ['Süt al', '2 kg elma', 'Sunumu bitir', 'Marta mektup', 'Cumali ile konuş', '3 adet pil', 'Oda 12', 'Sürüm 2.6', 'Yarınki işler', '31 şubat', 'saat 25', 'Buy a table', 'maybe later', ''])
    is(s, null);
});
