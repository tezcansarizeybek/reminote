// Titles with days and times in them and what the web client reads there, for src/plan/when.rs:
//   node --experimental-strip-types rust/app/tests/when.mts
import { writeFileSync } from 'node:fs';
import { parseWhen } from '../../../web/src/when.ts';

const days = ['', 'bugün', 'Yarın', 'yarına', 'öbür gün', 'cuma', 'Salı günü', 'pazartesiye', 'bu cumartesi', 'haftaya', 'haftaya cuma', 'gelecek hafta pazar', 'önümüzdeki perşembe', '3 gün sonra', '2 hafta sonra', '1 ay sonra', '20 dakika sonra', '5 saat sonra', '15 Ocak', "31 Aralık'ta", '29 şubat', '30 şubat 2027', '03.02.2027', '31/12/2027',
  'today', 'Tomorrow', 'next Monday', 'on friday', 'In 3 days', 'in 2 months', 'January 15', 'Dec 1st, 2027', '4th July', 'next week', 'sunday'];
const times = ['', "9'da", "3'te", '15:30', '03:00', 'saat 16', 'saat 7.45', 'akşam', "akşam 8'de", 'sabah 6:30', 'öğleden sonra', 'gece', 'at 5', '5pm', '12 am', '13 pm', 'saat 25', 'at 5:30 pm', 'öğlen'];
const words = ["Ayşe'yi ara", 'DİŞÇİ, IŞIL ile', 'toplantı – rapor', ''];
const titles = ['Süt al', '2 kg elma', 'Marta mektup', 'Cumali ile konuş', 'Oda 12', 'Sürüm 2.6', 'Yarınki işler', 'maybe later', 'İki gün sonra 🎉 yarın', 'x'];
days.forEach((d, i) => times.forEach((t, j) => { const w = words[(i + j) % words.length]; titles.push([d, t, w].filter(Boolean).join(' '), [w, t, d].filter(Boolean).join(' ')); }));
const pad = (n: number) => String(n).padStart(2, '0');
const at = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
const nows = [new Date(2026, 11, 25, 14, 0), new Date(2027, 0, 31, 23, 59), new Date(2028, 1, 29, 5, 10)];
writeFileSync(new URL('./when.json', import.meta.url), JSON.stringify([...new Set(titles)].flatMap((text, i) => {
  const now = nows[i % nows.length], got = parseWhen(text, now);
  return [{ text, now: at(now), due: got && at(got.due), rest: got?.rest ?? null }];
})));
