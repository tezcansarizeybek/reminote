import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clock, grounded, highlights, parts, Pieces, RATE, tasksIn } from './meeting-text.ts';

const tone = (seconds: number) => Float32Array.from({ length: seconds * RATE }, (_, i) => 0.2 * Math.sin(i / 8));
const silence = (seconds: number) => new Float32Array(seconds * RATE);

test('sound is cut at pauses and long speech at the limit', () => {
  const p = new Pieces();
  assert.equal(p.push(tone(5)).length, 0);
  assert.equal(p.push(silence(1)).length, 0);
  assert.equal(p.push(tone(8)).length, 0);
  const [first] = p.push(silence(1));
  assert.equal(first.at, 0);
  assert.ok(first.samples.length > 14 * RATE && first.samples.length < 15 * RATE);
  const [second] = p.push(tone(40));
  assert.ok(second.samples.length <= 29 * RATE);
  const [rest] = p.flush();
  const total = first.samples.length + second.samples.length + rest.samples.length;
  assert.equal(total, 55 * RATE, 'nothing is lost');
  assert.ok(Math.abs(rest.at - (first.samples.length + second.samples.length) / RATE) < 0.001);
});
test('silence gives no pieces', () => {
  const p = new Pieces();
  assert.deepEqual(p.push(silence(60)), []);
  assert.deepEqual(p.flush(), []);
});
test('times and text parts', () => {
  assert.equal(clock(65.4), '01:05');
  assert.equal(clock(3725), '1:02:05');
  const text = 'Bir cümle. İkinci cümle!\nYeni satır\n' + 'x'.repeat(50);
  const list = parts(text, 25);
  assert.ok(list.every((s) => s.length <= 25));
  assert.equal(list.join('').replace(/\s/g, ''), text.replace(/\s/g, ''));
});
test('tasks come from checklists and from the tasks heading', () => {
  assert.deepEqual(tasksIn('## Özet\n- Konuşuldu\n## Kararlar\n1. Cuma yayın\n## Görevler\n- **Ayşe**: Notları hazırlar\n- [ ] Mehmet: yedek\n- [x] Bitti\n- Yok'), ['Ayşe: Notları hazırlar', 'Mehmet: yedek']);
  assert.deepEqual(tasksIn('- [ ] Tek görev\n- Not'), ['Tek görev']);
});
test('decisions and tasks are picked word for word', () => {
  assert.deepEqual(highlights('[00:00] Bugün yeni sürümün yayın tarihini konuşacağız.\n[00:14] Bence cuma günü çıkalım, çünkü testler perşembe bitiyor. Ayşe, sen sürüm notlarını perşembe akşamına kadar hazırlar mısın?\n[00:31] Mehmet de sunucu yedeğini alsın. Bütçe konusunu gelecek haftaya bırakıyoruz. Karar verildi, sürüm cuma saat onda yayınlanacak.'), {
    decisions: ['Bütçe konusunu gelecek haftaya bırakıyoruz.', 'Karar verildi, sürüm cuma saat onda yayınlanacak.'],
    tasks: ['Ayşe, sen sürüm notlarını perşembe akşamına kadar hazırlar mısın?', 'Mehmet de sunucu yedeğini alsın.'],
  });
  assert.deepEqual(highlights('Geçen ay kırk iki şikayet geldi. Zeynep teklifleri karşılaştırıp bana salı günü göndersin. Ben de iade formunu sadeleştireceğim. Ali raporu hazırlayacak. Hayırlı olsun. Nasılsın? Mağaza açılışını marta erteledik.'), {
    decisions: ['Mağaza açılışını marta erteledik.'],
    tasks: ['Zeynep teklifleri karşılaştırıp bana salı günü göndersin.', 'Ben de iade formunu sadeleştireceğim.', 'Ali raporu hazırlayacak.'],
  });
  assert.deepEqual(highlights('We will talk about the release. We agreed to ship on Friday. Anna will write the notes. It rained.'), {
    decisions: ['We agreed to ship on Friday.'], tasks: ['Anna will write the notes.'],
  });
});
test('repeated lines and unknown numbers are left out of an answer', () => {
  assert.equal(grounded('- Son gün 31 Aralık\n- Fiyat %20 artar\n- Son gün 31 Aralık\n2. Selin arayacak', 'Son gün 31 Aralık. Selin arayacak.'), '- Son gün 31 Aralık\n2. Selin arayacak');
});
