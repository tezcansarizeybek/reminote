// Subtitles, after Nashi's SubtitleCodec (MIT).
import { DocumentError, plain } from './island-doc-model.ts';

type Cue = { start: number; end: number; text: string; settings: string };
const timing = /^\s*((?:\d+:)?\d{1,2}:\d{2}(?:[.,]\d{1,3})?)\s*-->\s*((?:\d+:)?\d{1,2}:\d{2}(?:[.,]\d{1,3})?)(?:\s+(.*))?$/;
// Only these are tags; "5 < 6 and 7 > 3" is text.
const tag = String.raw`/?(?:(?:b|i|u|c|ruby|rt)(?:\.[^<>\s]*)?|(?:v|lang)(?:\.[^<>\s]*)?(?:[ \t][^<>\n]*)?|font(?:[ \t][^<>\n]*)?)>|\d{2,}:\d{2}(?::\d{2})?\.\d{3}>`;
const every = new RegExp(`<(?:${tag})`, 'gi'), stray = new RegExp(`<(?!${tag})`, 'gi');
const vttOnly = /<(?:\/?(?:(?:c|ruby|rt)(?:\.[^<>\s]*)?|(?:v|lang)(?:\.[^<>\s]*)?(?:[ \t][^<>\n]*)?)|\d{2,}:\d{2}(?::\d{2})?\.\d{3})>/gi;

function ms(s: string): number {
  const [time, part = ''] = s.replace(',', '.').split('.');
  return time.split(':').reduce((n, p) => n * 60 + Number(p), 0) * 1000 + Number(part.padEnd(3, '0'));
}
function stamp(n: number, dot: string): string {
  const two = (v: number) => String(Math.floor(v)).padStart(2, '0');
  return `${two(n / 3600000)}:${two((n / 60000) % 60)}:${two((n / 1000) % 60)}${dot}${String(n % 1000).padStart(3, '0')}`;
}
export function cues(source: string): Cue[] {
  const lines = source.replace(/^\ufeff/, '').replace(/\r\n?/g, '\n').split('\n'), vtt = /^WEBVTT(\s|$)/.test(lines[0]), out: Cue[] = [];
  const ends = (l: string) => (vtt ? !l : !l.trim());
  for (let i = 0; i < lines.length; i++) {
    if (vtt && /^(NOTE|STYLE|REGION)(\s|$)/.test(lines[i])) { while (i < lines.length && !ends(lines[i])) i++; continue; }
    const at = timing.exec(lines[i]);
    if (!at) continue;
    const text: string[] = [];
    while (++i < lines.length && !ends(lines[i])) {
      // Some files leave out the empty line before the next cue.
      if (timing.test(lines[i])) { if (!vtt && /^\s*\d+\s*$/.test(text.at(-1) ?? '')) text.pop(); i--; break; }
      text.push(lines[i]);
    }
    const start = ms(at[1]), end = ms(at[2]);
    out.push({ start, end: end > start ? end : start + 2000, text: text.join('\n').replace(/\{\\[^}]*\}/g, ''), settings: vtt ? (at[3] ?? '').trim() : '' });
  }
  if (!out.length) throw new DocumentError('Dosyada zamanlı altyazı yok.', 'The file has no timed subtitles.');
  return out.sort((a, b) => a.start - b.start);
}
export function convertSubtitle(source: string, to: string): string {
  const list = cues(source);
  if (to === 'vtt') return 'WEBVTT\n\n' + list.map((c, i) => `${i + 1}\n${stamp(c.start, '.')} --> ${stamp(c.end, '.')}${c.settings && ' ' + c.settings}\n${c.text.replace(/&(?!(?:[a-z][a-z\d]*|#\d+|#x[\da-f]+);)/gi, '&amp;').replace(stray, '&lt;').replace(/<\/?[BIU](?=[.>])/g, (s) => s.toLowerCase()).replace(/<\/?font\b[^>]*>/gi, '')}\n`).join('\n');
  if (to === 'txt') return list.map((c) => plain(c.text.replace(every, '')).trim()).filter(Boolean).join('\n') + '\n';
  // An empty line would end the cue.
  const text = (c: Cue) => plain(c.text.replace(vttOnly, '').replace(/<(\/?[biu])\.[^<>\s]*>/gi, '<$1>')).split('\n').filter((l) => l.trim()).join('\n');
  return list.map((c, i) => `${i + 1}\n${stamp(c.start, ',')} --> ${stamp(c.end, ',')}\n${text(c)}\n`).join('\n');
}
