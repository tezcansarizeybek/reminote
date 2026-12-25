import { foodKey } from './food-key';
import { t } from './i18n';
import { esc } from './ui';

export { foodKey };

// Names match the phone (`FoodCategory`, `ExpenseCategory`, `RecipeCategory`), labels its Turkish texts.

export const FOOD: Record<string, string> = {
  get produce() { return t("food.meyve_ve_sebze"); },
  get fruits() { return t("food.meyve"); },
  get bakery() { return t("food.firin"); },
  get dairy() { return t("food.sut_urunleri"); },
  get eggs() { return t("food.yumurta"); },
  get deli() { return t("food.sarkuteri_ve_kahvaltilik"); },
  get meat() { return t("food.et"); },
  get seafood() { return t("food.deniz_urunleri"); },
  get grains() { return t("food.bakliyat_ve_tahil"); },
  get pantry() { return t("food.kiler"); },
  get spices() { return t("food.baharat"); },
  get sauces() { return t("food.sos_ve_salca"); },
  get snacks() { return t("food.atistirmalik_ve_kuruyemis"); },
  get sweets() { return t("food.tatli_ve_sekerleme"); },
  get frozen() { return t("food.dondurulmus"); },
  get beverages() { return t("food.icecekler"); },
  get household() { return t("food.temizlik_ve_ev"); },
  get personalCare() { return t("food.kisisel_bakim"); },
  get baby() { return t("food.bebek"); },
  get pet() { return t("food.evcil_hayvan"); },
  get other() { return t("food.diger"); },
};
/** A built-in category's label, or the user's own category name. */
export const foodLabel = (c: unknown) => FOOD[String(c ?? 'other')] ?? String(c);

export const EXPENSE: Record<string, string> = {
  get groceries() { return t("food.market"); },
  get dining() { return t("food.yeme_icme"); },
  get transport() { return t("food.ulasim"); },
  get housing() { return t("food.konut"); },
  get utilities() { return t("food.faturalar"); },
  get health() { return t("food.saglik"); },
  get entertainment() { return t("food.eglence"); },
  get shopping() { return t("food.alisveris"); },
  get clothing() { return t("food.giyim"); },
  get education() { return t("food.egitim"); },
  get subscriptions() { return t("food.abonelikler"); },
  get travel() { return t("food.seyahat"); },
  get other() { return t("food.diger"); },
  get salary() { return t("food.maas"); },
  get freelance() { return t("food.serbest_is"); },
  get investment() { return t("food.yatirim"); },
  get rental() { return t("food.kira_geliri"); },
  get gift() { return t("food.hediye"); },
  get refund() { return t("food.iade"); },
  get otherIncome() { return t("food.diger_gelir"); },
};
export const INCOME = new Set(['salary', 'freelance', 'investment', 'rental', 'gift', 'refund', 'otherIncome']);
export const isIncome = (category: unknown) => INCOME.has(String(category));

export const RECIPE: Record<string, string> = {
  get breakfast() { return t("food.kahvalti"); },
  get soup() { return t("food.corbalar"); },
  get main() { return t("food.ana_yemekler"); },
  get meat() { return t("food.et_yemekleri"); },
  get chicken() { return t("food.tavuk"); },
  get seafood() { return t("food.balik_ve_deniz_urunleri"); },
  get vegetable() { return t("food.sebze_ve_zeytinyagli"); },
  get pastaRice() { return t("food.makarna_ve_pilav"); },
  get salad() { return t("food.salatalar"); },
  get appetizer() { return t("food.meze_ve_aperatif"); },
  get pastry() { return t("food.hamur_isi"); },
  get dessert() { return t("food.tatlilar"); },
  get drinks() { return t("food.icecekler"); },
  get other() { return t("food.diger"); },
};

export const UNITS = ['pcs', 'g', 'kg', 'ml', 'l', 'paket', 'kutu', 'şişe', 'demet', 'dilim', 'su bardağı', 'yemek kaşığı', 'çay kaşığı', 'tutam'];
const UNIT_ALIASES: Record<string, string> = {
  adet: 'pcs', tane: 'pcs', pc: 'pcs', pcs: 'pcs', piece: 'pcs', pieces: 'pcs',
  g: 'g', gr: 'g', gram: 'g', kg: 'kg', kilo: 'kg', kilogram: 'kg',
  ml: 'ml', l: 'l', lt: 'l', litre: 'l', liter: 'l',
  paket: 'paket', kutu: 'kutu', şişe: 'şişe', demet: 'demet', dilim: 'dilim', tutam: 'tutam',
  'su bardağı': 'su bardağı', 'su bardak': 'su bardağı', bardak: 'su bardağı', 'çay bardağı': 'çay bardağı',
  'yemek kaşığı': 'yemek kaşığı', 'tatlı kaşığı': 'tatlı kaşığı', 'çay kaşığı': 'çay kaşığı',
  tbsp: 'yemek kaşığı', tblsp: 'yemek kaşığı', tablespoon: 'yemek kaşığı', tsp: 'çay kaşığı', teaspoon: 'çay kaşığı', cup: 'su bardağı', cups: 'su bardağı', clove: 'diş', diş: 'diş',
};
const units = {
  pcs: "units.pcs", paket: "units.pack", kutu: "units.box", şişe: "units.bottle", demet: "units.bunch",
  dilim: "units.slice", "su bardağı": "units.cup", "çay bardağı": "units.teaGlass",
  "yemek kaşığı": "units.tablespoon", "tatlı kaşığı": "units.dessertSpoon", "çay kaşığı": "units.teaspoon",
  tutam: "units.pinch", diş: "units.clove",
} as const;

export const unitLabel = (u: unknown) => {
  const key = String(u ?? '');
  return Object.hasOwn(units, key) ? t(units[key as keyof typeof units]) : key;
};

const fractions: Record<string, number> = { '½': 0.5, '¼': 0.25, '¾': 0.75, '⅓': 1 / 3, '⅔': 2 / 3, yarım: 0.5, çeyrek: 0.25 };

/** "2-3 " at the start of a line. */
export const RANGE = /^(\d+(?:[.,]\d+)?)\s*[-–]\s*(\d+(?:[.,]\d+)?)(?![\d/])\s*/;

/** "2 kg domates", "1,5 l süt", "yarım demet maydanoz" → name, quantity, unit. */
export function parseFood(text: string): { name: string; quantity: number | null; unit: string | null } {
  let rest = text.trim();
  let quantity: number | null = null;
  // "1 1/2" and "1½" are one amount; of a range ("2-3") the larger one is kept.
  const mixed = rest.match(/^(\d+)(?:\s+(\d+)\s*\/\s*(\d+)|\s*([½¼¾⅓⅔]))\s*/);
  const range = rest.match(RANGE);
  const num = mixed || range ? null : rest.match(/^(\d+(?:[.,]\d+)?(?:\s*\/\s*\d+)?|[½¼¾⅓⅔]|yarım|çeyrek)\s*/i);
  if (num) {
    const raw = num[1].toLowerCase();
    if (raw in fractions) quantity = fractions[raw];
    else if (raw.includes('/')) {
      const [a, b] = raw.split('/').map((x) => Number(x.trim()));
      quantity = b ? a / b : null;
    } else quantity = Number(raw.replace(',', '.'));
    rest = rest.slice(num[0].length);
  } else if (mixed && (mixed[4] || Number(mixed[3]))) {
    quantity = Number(mixed[1]) + (mixed[4] ? fractions[mixed[4]] : Number(mixed[2]) / Number(mixed[3]));
    rest = rest.slice(mixed[0].length);
  } else if (range) {
    quantity = Number(range[2].replace(',', '.'));
    rest = rest.slice(range[0].length);
  }
  let unit: string | null = null;
  const aliases = Object.keys(UNIT_ALIASES).sort((a, b) => b.length - a.length);
  for (const a of aliases) {
    const m = rest.match(new RegExp(`^${a.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?:dan|den|tan|ten)?\\s+`, 'i'));
    if (m && quantity != null) {
      unit = UNIT_ALIASES[a];
      rest = rest.slice(m[0].length);
      break;
    }
  }
  return { name: rest.trim() || text.trim(), quantity, unit };
}

const FOOD_WORDS: [string, string[]][] = [
  ['dairy', ['süt', 'yoğurt', 'peynir', 'kaşar', 'tereyağ', 'krema', 'ayran', 'kefir', 'labne', 'lor']],
  ['eggs', ['yumurta']],
  ['meat', ['kıyma', 'et', 'tavuk', 'but', 'göğüs', 'pirzola', 'kuşbaşı', 'hindi', 'köfte']],
  ['deli', ['sucuk', 'salam', 'sosis', 'pastırma', 'zeytin', 'jambon', 'reçel', 'bal']],
  ['seafood', ['balık', 'somon', 'levrek', 'çupra', 'hamsi', 'karides', 'ton']],
  ['bakery', ['ekmek', 'simit', 'poğaça', 'lavaş', 'yufka', 'pide', 'bazlama']],
  ['fruits', ['elma', 'armut', 'muz', 'portakal', 'mandalina', 'çilek', 'üzüm', 'karpuz', 'kavun', 'kiraz', 'şeftali', 'limon', 'nar', 'kivi', 'ayva']],
  ['produce', ['domates', 'salatalık', 'biber', 'patlıcan', 'kabak', 'soğan', 'sarımsak', 'patates', 'havuç', 'marul', 'maydanoz', 'dereotu', 'roka', 'ıspanak', 'brokoli', 'karnabahar', 'fasulye', 'pırasa', 'lahana', 'mantar', 'nane']],
  ['grains', ['pirinç', 'bulgur', 'mercimek', 'nohut', 'makarna', 'erişte', 'un', 'yulaf', 'kuru fasulye', 'irmik']],
  ['spices', ['tuz', 'karabiber', 'pul biber', 'kimyon', 'kekik', 'tarçın', 'baharat', 'sumak']],
  ['sauces', ['salça', 'ketçap', 'mayonez', 'hardal', 'sos', 'sirke']],
  ['pantry', ['yağ', 'zeytinyağı', 'şeker', 'konserve', 'maya', 'kabartma', 'nişasta', 'kakao']],
  ['snacks', ['cips', 'kuruyemiş', 'fındık', 'fıstık', 'ceviz', 'badem', 'kraker', 'bisküvi']],
  ['sweets', ['çikolata', 'şekerleme', 'lokum', 'gofret', 'dondurma', 'tatlı']],
  ['frozen', ['dondurulmuş', 'donuk']],
  ['beverages', ['su', 'maden suyu', 'soda', 'kola', 'meyve suyu', 'çay', 'kahve', 'gazoz']],
  ['household', ['deterjan', 'çamaşır', 'bulaşık', 'peçete', 'kağıt havlu', 'tuvalet kağıdı', 'çöp poşeti', 'sünger', 'yumuşatıcı', 'çamaşır suyu']],
  ['personalCare', ['şampuan', 'sabun', 'diş macunu', 'diş fırçası', 'deodorant', 'krem', 'tıraş']],
  ['baby', ['bebek', 'mama', 'bez']],
  ['pet', ['kedi', 'köpek', 'kum']],
];

export function guessFoodCategory(name: string): string {
  const words = ` ${foodKey(name)} `;
  // The most specific word decides ("zeytinyağı" over "zeytin"), a whole word before the start of one.
  let best = 'other', most = 0;
  for (const [cat, list] of FOOD_WORDS) {
    for (const w of list) {
      const fit = words.includes(` ${w} `) ? w.length + 0.5 : words.includes(` ${w}`) ? w.length : 0;
      if (fit > most) [best, most] = [cat, fit];
    }
  }
  return best;
}

/** Same unit, or g↔kg and ml↔l: the sum in the first unit; otherwise null. */
export function combineAmounts(q1: unknown, u1: unknown, q2: unknown, u2: unknown): { quantity: number | null; unit: string | null } | null {
  const a = q1 == null ? null : Number(q1), b = q2 == null ? null : Number(q2);
  const unitA = (u1 as string | null) ?? null, unitB = (u2 as string | null) ?? null;
  if (a == null && b == null && unitA === unitB) return { quantity: null, unit: unitA };
  if (a == null || b == null) return null;
  if (unitA === unitB) return { quantity: a + b, unit: unitA };
  const scale: Record<string, [string, number]> = { kg: ['g', 1000], g: ['g', 1], l: ['ml', 1000], ml: ['ml', 1] };
  const sa = unitA ? scale[unitA] : undefined, sb = unitB ? scale[unitB] : undefined;
  if (!sa || !sb || sa[0] !== sb[0]) return null;
  return { quantity: Math.round(((a * sa[1] + b * sb[1]) / sa[1]) * 1000) / 1000, unit: unitA };
}

const EXPENSE_WORDS: [string, string[]][] = [
  ['groceries', ['migros', 'bim', 'a101', 'şok', 'carrefour', 'market', 'manav', 'kasap', 'fırın']],
  ['dining', ['restoran', 'kafe', 'cafe', 'kahve', 'starbucks', 'yemeksepeti', 'getir yemek', 'lokanta', 'döner', 'pizza', 'burger']],
  ['transport', ['shell', 'opet', 'petrol', 'akaryakıt', 'benzin', 'motorin', 'otopark', 'taksi', 'uber', 'otobüs', 'metro', 'istanbulkart']],
  ['utilities', ['elektrik', 'doğalgaz', 'su faturası', 'internet', 'turkcell', 'vodafone', 'türk telekom', 'fatura']],
  ['housing', ['kira', 'aidat']],
  ['health', ['eczane', 'hastane', 'doktor', 'ilaç', 'diş']],
  ['entertainment', ['sinema', 'konser', 'tiyatro', 'oyun']],
  ['subscriptions', ['netflix', 'spotify', 'youtube', 'abonelik', 'disney', 'icloud']],
  ['clothing', ['zara', 'lcw', 'koton', 'defacto', 'giyim', 'ayakkabı']],
  ['education', ['kurs', 'kitap', 'okul', 'eğitim']],
  ['travel', ['otel', 'uçak', 'thy', 'pegasus', 'tatil']],
  ['salary', ['maaş']],
];
export function guessExpenseCategory(text: string): string {
  const words = foodKey(text);
  for (const [cat, list] of EXPENSE_WORDS) if (list.some((w) => words.includes(w))) return cat;
  return 'other';
}

// Fridge dates refer to local calendar days, even when saved at 23:59.
const dayNumber = (date: Date) => Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86400000;
export function daysLeft(iso: unknown) {
  if (typeof iso !== 'string' || !iso) return Infinity;
  const expires = new Date(/^\d{4}-\d{2}-\d{2}$/.test(iso) ? iso + 'T12:00:00' : iso);
  return Number.isFinite(expires.getTime()) ? dayNumber(expires) - dayNumber(new Date()) : Infinity;
}

/** <option>s of a label map, the given value selected (an unknown value is kept as its own option). */
export function options(map: Record<string, string>, selected: unknown, keys = Object.keys(map)) {
  const value = String(selected ?? '');
  const extra = value && !(value in map) ? `<option value="${esc(value)}" selected>${esc(value)}</option>` : '';
  return extra + keys.map((k) => `<option value="${k}"${k === value ? ' selected' : ''}>${map[k]}</option>`).join('');
}
