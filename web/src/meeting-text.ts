// The parts of the meeting assistant that need neither a microphone nor a page.
export const RATE = 16000;
const FRAME = RATE / 50;
/** At least this much, cut at the next pause, and never more than the model takes at once. */
const LEAST = 12 * RATE, MOST = 28 * RATE, PAUSE = 20;

const loud = (s: Float32Array, at: number) => {
  let sum = 0;
  for (let i = at; i < at + FRAME; i++) sum += s[i] * s[i];
  return Math.sqrt(sum / FRAME) > 0.006;
};

/** Cuts a stream of sound into pieces at pauses. Pieces without speech are left out: the model would make words up. */
export class Pieces {
  private data = new Float32Array(MOST + RATE);
  private length = 0;
  private checked = 0;
  private quiet = 0;
  private speech = 0;
  private start = 0;
  push(more: Float32Array): { samples: Float32Array; at: number }[] {
    const out = [];
    for (let from = 0; from < more.length;) {
      const part = more.subarray(from, from + Math.min(more.length - from, FRAME));
      this.data.set(part, this.length);
      this.length += part.length;
      from += part.length;
      while (this.checked + FRAME <= this.length) {
        if (loud(this.data, this.checked)) { this.quiet = 0; this.speech++; } else this.quiet++;
        this.checked += FRAME;
      }
      if (this.length >= MOST || (this.length >= LEAST && this.quiet >= PAUSE)) out.push(...this.flush());
    }
    return out;
  }
  flush(): { samples: Float32Array; at: number }[] {
    const piece = { samples: this.data.slice(0, this.length), at: this.start / RATE };
    const spoken = this.speech >= 15;
    this.start += this.length;
    this.length = this.checked = this.quiet = this.speech = 0;
    return spoken ? [piece] : [];
  }
}

export const clock = (seconds: number) => {
  const s = Math.floor(seconds), two = (n: number) => String(n).padStart(2, '0');
  return `${s >= 3600 ? Math.floor(s / 3600) + ':' : ''}${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
};

/** Whole lines, or sentences of very long ones, in parts of at most `most` characters. */
export function parts(text: string, most: number): string[] {
  const out: string[] = [];
  let part = '';
  for (const piece of text.split(/(?<=\n)|(?<=[.!?] )/)) {
    for (let from = 0; from < piece.length; from += most) {
      const bit = piece.slice(from, from + most);
      if (part && part.length + bit.length > most) { out.push(part.trim()); part = ''; }
      part += bit;
    }
  }
  if (part.trim()) out.push(part.trim());
  return out;
}

/** The tasks of a summary: checklist lines, and plain list lines under the heading for tasks. */
export function tasksIn(summary: string): string[] {
  let under = false;
  const out: string[] = [];
  for (const line of summary.split('\n')) {
    const heading = /^\s*(?:#+\s*|\*\*)(.+)/.exec(line);
    if (heading && !/^\s*[-*]\s/.test(line)) { under = /görev|task|action|yapılacak/i.test(heading[1]); continue; }
    const box = /^\s*[-*]\s*\[ ?\]\s*(.+)/.exec(line), item = under ? /^\s*(?:[-*•]|\d+[.)])\s+(?!\[[xX]\])(.+)/.exec(line) : null;
    const text = (box ?? item)?.[1].replace(/\*\*/g, '').trim();
    if (text && !/^(yok|none|belirtilmedi|-)\.?$/i.test(text)) out.push(text.slice(0, 200));
  }
  return [...new Set(out)];
}

const DECIDED = /(?<!\p{L})(karar (ver|al)|kararlaştır|kararımız|anlaştık|mutabık|onayla(dık|ndı)|ertele(dik|ndi|iyoruz)|erteliyoruz|bırak(ıyoruz|tık)|vazgeçtik|iptal (ettik|edildi|ediyoruz)|decided|agreed|approved|postponed|cancell?ed|(we'll|we will|let's) go with)/iu;
const ASKED = /(\p{L}{2,}[ae]c[ae](ğım|ğim|ğız|ğiz)|\p{L}+[ıiuüae]r m[ıiuü]s[ıiuü]n([ıiuü]z)?|(?!olsun)\p{L}{2,}(?<!m[ıiuü])s[ıiuü]n(lar|ler)?|\p{L}{2,}(?<![nl]y?)[ae]c[ae]k(lar|ler)?|gerekiyor|lazım)\s*[.!?…]*$/iu;
const ASKED_EN = /\b(action item|please|(can|could|would) you|(I|we|he|she|they|you|[A-Z]\p{L}+)('ll| will)|(I|we|you|they) (need|have) to|(he|she|[A-Z]\p{L}+) (needs|has) to)\b/u;
const TALK = /(konuş|görüş|bakaca|değineceğ)\p{L}*\s*[.!?…]*$|\bwill (talk|discuss|look at)\b/iu;

/** Sentences that sound like decisions and tasks, word for word: nothing is made up, some may be missed. */
export function highlights(transcript: string): { decisions: string[]; tasks: string[] } {
  const decisions = new Set<string>(), tasks = new Set<string>();
  for (const line of transcript.split('\n')) {
    for (const part of line.replace(/^\s*\[[\d:]+\]\s*/, '').split(/(?<=[.!?…])\s+/)) {
      const s = part.trim().slice(0, 300);
      if (!s.includes(' ')) continue;
      if (DECIDED.test(s)) decisions.add(s);
      else if (!TALK.test(s) && (ASKED.test(s) || ASKED_EN.test(s))) tasks.add(s);
    }
  }
  return { decisions: [...decisions], tasks: [...tasks] };
}

/** Lines of an answer without repeats and without numbers the text does not have: small models make those up. */
export function grounded(answer: string, source: string): string {
  const known = new Set(source.match(/\d+/g)), seen = new Set<string>();
  return answer.split('\n').filter((line) => {
    const key = line.replace(/^\s*(?:[-*•]|\d+[.)])\s*/, '').trim();
    if (!key) return true;
    if (seen.has(key) || key.match(/\d+/g)?.some((n) => !known.has(n))) return false;
    return !!seen.add(key);
  }).join('\n').trim();
}
