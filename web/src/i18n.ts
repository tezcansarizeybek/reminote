import tr from './locales/tr.json';

export const languages = [
  'tr', 'en', 'zh-CN', 'hi', 'es', 'ar', 'fr', 'bn', 'pt', 'ru', 'id', 'ur', 'de', 'ja', 'mr',
] as const;
type Language = typeof languages[number];
type Message = keyof typeof tr;
type Catalog = Record<Message, string>;
const loaders = import.meta.glob<Catalog>('./locales/*.json', { import: 'default' });
const storageKey = 'reminote.locale';
const rtl = new Set<Language>(['ar', 'ur']);
let language: Language = 'tr';
let catalog: Catalog = tr;

export const locale = () => language;
export function t(key: Message, values: Record<string, unknown> = {}): string {
  return (catalog[key] ?? tr[key]).replace(/\{\{(p\d+)\}\}/g, (_match, name: string) => {
    const value = values[name];
    return typeof value === 'number' ? new Intl.NumberFormat(language, { useGrouping: false }).format(value) : String(value ?? '');
  });
}

/** `wanted` takes the place of what this browser remembers. */
export async function initializeLocale(wanted?: string) {
  let saved: string | null = wanted ?? null;
  if (!saved) try { saved = localStorage.getItem(storageKey); } catch { /* Browser storage is optional. */ }
  const selected = languages.find((item) => item === saved) ?? 'tr';
  if (selected !== 'tr') {
    try {
      catalog = await loaders[`./locales/${selected}.json`]();
      language = selected;
    } catch {
      catalog = tr;
      language = 'tr';
    }
  }
  document.documentElement.lang = language;
  document.documentElement.dir = rtl.has(language) ? 'rtl' : 'ltr';
}

export function selectLanguage(value: string) {
  if (!languages.some((item) => item === value) || value === language) return;
  try {
    localStorage.setItem(storageKey, value);
  } catch {
    return;
  }
  window.location.reload();
}

export const speechLocale = () => ({
  tr: 'tr-TR', en: 'en-US', 'zh-CN': 'zh-CN', hi: 'hi-IN', es: 'es-ES',
  ar: 'ar-SA', fr: 'fr-FR', bn: 'bn-BD', pt: 'pt-BR', ru: 'ru-RU',
  id: 'id-ID', ur: 'ur-PK', de: 'de-DE', ja: 'ja-JP', mr: 'mr-IN',
})[language];

export const ocrLocale = () => ({
  tr: 'tur', en: 'eng', 'zh-CN': 'chi_sim', hi: 'hin', es: 'spa',
  ar: 'ara', fr: 'fra', bn: 'ben', pt: 'por', ru: 'rus',
  id: 'ind', ur: 'urd', de: 'deu', ja: 'jpn', mr: 'mar',
})[language];
