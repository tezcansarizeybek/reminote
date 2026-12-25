import assert from 'node:assert/strict';
import test from 'node:test';
import { isCard, isIban, isTckn, privateAreas, privateWords, type Word } from './island-private.ts';

const line = (s: string): Word[] => { let x = 0; return s.split(' ').map((text) => { const w = { text, x, y: 0.5, width: text.length / 200, height: 0.02 }; x += (text.length + 1) / 200; return w; }); };
const hidden = (s: string) => privateWords(line(s)).map((w) => w.text).join(' ');

test('numbers with a check digit', () => {
  assert.ok(isCard('4242 4242 4242 4242') && !isCard('4242 4242 4242 4241') && !isCard('0000 0000 0000 0000'));
  assert.ok(isIban('TR33 0006 1005 1978 6457 8413 26') && isIban('DE89370400440532013000') && !isIban('TR33 0006 1005 1978 6457 8413 27'));
  assert.ok(isTckn('10000000146') && !isTckn('10000000147') && !isTckn('12345678901'));
});
test('finds what is private in a line, and only that', () => {
  assert.equal(hidden('Mail: ayse.yilmaz@example.com adresine yazın'), 'ayse.yilmaz@example.com');
  assert.equal(hidden('IBAN TR33 0006 1005 1978 6457 8413 26 Ayşe'), 'TR33 0006 1005 1978 6457 8413 26');
  assert.equal(hidden('Kart 4242 4242 4242 4242 son 12/28'), '4242 4242 4242 4242');
  assert.equal(hidden('Tel: 0532 123 45 67 dahili'), '0532 123 45 67');
  assert.equal(hidden('Ara +90 (532) 123 45 67 hemen'), '+90 (532) 123 45 67');
  assert.equal(hidden('TC 10000000146 no'), '10000000146');
  for (const s of ['Toplam 12.500,00 TL', '25.12.2026 saat 14:30', 'Sipariş 123456', 'Sürüm 2.6.1 yayında', '1 2 3 4 5 6 7 8 9 10 11'])
    assert.equal(hidden(s), '', s);
});
test('neighbouring words get one box', () => {
  const [a, ...rest] = privateAreas([line('Tel: 0532 123 45 67 dahili'), line('boş')]);
  assert.equal(rest.length, 0);
  assert.ok(a.x < 5 / 200 && a.x + a.width > 19 / 200 && a.height > 0.02);
});
