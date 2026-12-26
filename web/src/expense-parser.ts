const datePattern = String.raw`(?:(\d{4})[-./](\d{1,2})[-./](\d{1,2})|(\d{1,2})[-./](\d{1,2})[-./](\d{4}|\d{2}))(?!\d)`;
const rowDate = new RegExp(String.raw`^\s*"?` + datePattern);
const moneyPattern = /(?<![\d.,])([−-]?\s*(?:\d{1,3}(?:[. \u00a0\u202f]\d{3})+,\d{2}|\d{1,3}(?:,\d{3})+\.\d{2}|\d+[.,]\d{2}))(?![\d.,])/g;
// Without plain spaces between thousands: "MIGROS 101 129,90" is shop 101 and 129,90.
const unspacedPattern = new RegExp(moneyPattern.source.replace('[. ', '[.'), 'g');
const currencies: Record<string, string> = { TL: 'TRY', '₺': 'TRY', '$': 'USD', '€': 'EUR', '£': 'GBP' };
const accountNumber = /\bTR(?:[\s-]*\d){24}\b|(?<!\d)\d(?:[\s-]*\d){11,}(?!\d)/gi;

const fold = (text: string) => text.toLocaleLowerCase('tr').replaceAll('ı', 'i').normalize('NFD').replace(/\p{M}/gu, '');
const linesOf = (text: string) => text.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
const amounts = (text: string, spaced = true) => [...text.matchAll(spaced ? moneyPattern : unspacedPattern)];
const parseAmount = (raw: string) => {
  const value = raw.replace(/\s/g, '').replace('−', '-');
  return Number(value.lastIndexOf(',') > value.lastIndexOf('.')
    ? value.replaceAll('.', '').replace(',', '.') : value.replaceAll(',', ''));
};

function parseDate(match: RegExpMatchArray): Date | null {
  let year = Number(match[1] ?? match[6]);
  const month = Number(match[2] ?? match[5]);
  const day = Number(match[3] ?? match[4]);
  if (year < 100) year += 2000;
  const date = new Date(year, month - 1, day, 12);
  return year >= 1900 && date.getFullYear() === year && date.getMonth() === month - 1 && date.getDate() === day ? date : null;
}

function currencyOf(text: string) {
  const token = text.toUpperCase().match(/\b(?:TRY|TL|USD|EUR|GBP|CHF|JPY|CAD|AUD)\b|[₺€$£]/)?.[0] ?? 'TRY';
  return currencies[token] ?? token;
}

export function readReceipt(text: string) {
  const lines = linesOf(text);
  const labels = [/genel toplam|grand total|odenecek|amount due|total due/, /toplam tutar|^toplam\b|^total\b/, /^tutar\b|^nakit\b|^kredi karti\b/];
  const ignored = /ara\s*toplam|subtotal|kdv|vergi|tax|indirim|discount|para ustu|change/;
  let amount: number | undefined;
  let currency = currencyOf(text);
  for (const label of labels) {
    for (const [i, line] of lines.entries()) {
      if (!label.test(fold(line)) || ignored.test(fold(line))) continue;
      const adjacent = lines[i + 1] && !ignored.test(fold(lines[i + 1])) ? lines[i + 1] : '';
      const candidate = amounts(line).at(-1) ?? amounts(adjacent).at(-1);
      const value = candidate ? parseAmount(candidate[1]) : NaN;
      if (value > 0 && value <= 10_000_000) {
        amount = value;
        currency = currencyOf(line + ' ' + adjacent + ' ' + text);
        break;
      }
    }
    if (amount !== undefined) break;
  }
  const dates = [...text.matchAll(new RegExp(String.raw`\b` + datePattern, 'g'))]
    .map(parseDate).filter((d): d is Date => d !== null && d.getTime() < Date.now() + 43_200_000);
  dates.sort((a, b) => a.getTime() - b.getTime());
  const note = lines.slice(0, 6).find((line) =>
    /\p{L}{3}/u.test(line) && !/fis|fatura|tarih|saat|receipt|invoice|hosgeldiniz/.test(fold(line)))?.slice(0, 120) ?? '';
  return { note, amount, currency, spent_at: dates[0]?.toISOString() };
}

export type Transaction = { date: Date; description: string; signedAmount: number; currency: string; transfer: boolean; incoming: boolean; source: string };

/** `spaced`: amounts are written with a space between thousands, as in French or Russian. */
export function readStatement(text: string, spaced = false): Transaction[] {
  const excluded = /\b(?:toplam|total|bakiye|balance)\b|ekstre odeme|kart odeme|borc odeme|onceki donem/;
  const transfer = /\b(?:virman|havale|eft|fast)\b/;
  const incoming = /\b(?:iade|refund|reversal|alacak|credit)\b|para yatirma|gelen (?:havale|eft|fast)/;
  const lines = linesOf(text);
  const results: Transaction[] = [];
  for (const [index, line] of lines.entries()) {
    const match = line.match(rowDate);
    if (!match) continue;
    const date = parseDate(match);
    if (!date) continue;
    let details = line.slice(match[0].length);
    let prices = amounts(details, spaced);
    const next = lines[index + 1];
    if (!prices.length && next && !rowDate.test(next)) {
      details += ' ' + next;
      prices = amounts(details, spaced);
    }
    const price = prices[0];
    if (!price || price.index == null) continue;
    const before = details.slice(0, price.index);
    let end = price.index + price[0].length;
    let description = before;
    // A name, also a short one like "A101" (but not the "T12:30" of a time).
    if (!/\p{L}{2}|(?!T\d\d:)\p{L}\d{2}/u.test(before)) {
      for (const other of prices.slice(1)) {
        if (other.index == null || details.slice(end, other.index).replace(/[",;\s]/g, '')) break;
        end = other.index + other[0].length;
      }
      description = details.slice(end);
      if (!/\p{L}{2}/u.test(description) && next && !rowDate.test(next) && !amounts(next, spaced).length) description += ' ' + next;
    }
    description = description.replace(accountNumber, '').replace(/^[",;\s]+|[",;\s]+$/g, '').replace(/\s{2,}/g, ' ');
    const name = fold(description);
    const signedAmount = parseAmount(price[1]);
    if (description.length < 2 || excluded.test(name) || !signedAmount || Math.abs(signedAmount) > 9_999_999_999.99) continue;
    results.push({
      date, description: description.slice(0, 120), signedAmount, currency: currencyOf(details),
      transfer: transfer.test(name), incoming: incoming.test(name),
      source: `${date.toLocaleDateString('sv-SE')}|${description}|${signedAmount}|${currencyOf(details)}`,
    });
  }
  return results;
}
