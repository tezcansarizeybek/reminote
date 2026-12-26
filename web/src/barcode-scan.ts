// Adds products by barcode. A code says nothing about the product by itself: the name is asked the first
// time and remembered in the account, so nothing is looked up on the internet. The picture stays here.
import './barcode-scan.css';
import { productCode } from './barcode';
import { guessFoodCategory } from './food';
import { t } from './i18n';
import { icons } from './icons';
import { haptic } from './native';
import { draft, save, snapshot, type Doc } from './sync';
import { background, dialog, esc, field } from './ui';

export type Product = Doc & { name: string; category: string };
type Detector = { detect(source: ImageBitmapSource): Promise<{ rawValue: string }[]> };
const FORMATS = ['ean_13', 'ean_8', 'upc_a'];

/** The system's own reader where there is one, else ours. */
async function makeDetector(): Promise<Detector> {
  const own = (globalThis as { BarcodeDetector?: { new (o: { formats: string[] }): Detector; getSupportedFormats(): Promise<string[]> } }).BarcodeDetector;
  if (own) {
    const has = await own.getSupportedFormats().catch(() => [] as string[]);
    if (FORMATS.every((f) => has.includes(f))) return new own({ formats: FORMATS });
  }
  const [{ BarcodeDetector, prepareZXingModule }, wasm] = await Promise.all([
    import('barcode-detector/ponyfill'), import('zxing-wasm/reader/zxing_reader.wasm?url'),
  ]);
  prepareZXingModule({ overrides: { locateFile: (path: string, prefix: string) => (path.endsWith('.wasm') ? wasm.default : prefix + path) } });
  return new BarcodeDetector({ formats: ['ean_13', 'ean_8', 'upc_a'] });
}

export const rememberedProduct = (code: string) => snapshot<Product>('products').find((p) => p.id === code);
/** Keeps what a code stands for; a corrected name replaces the old one. */
export function rememberProduct(code: string, name: string, category?: string) {
  const known = rememberedProduct(code);
  const product = { name, category: category && category !== 'other' ? category : guessFoodCategory(name) };
  if (known?.name === product.name && known.category === product.category) return;
  background(save('products', { ...(known ?? draft<Product>('products', { id: code })), ...product }));
}

/**
 * Opens the reader. `found` gets each product; it returns the line to show and the reader stays open for the
 * next one, or nothing and it closes.
 */
export function openBarcode(found: (product: { code: string; name: string; category: string }) => string | void) {
  // On a phone the number's field would bring the keyboard up over the camera.
  const touch = matchMedia('(pointer: coarse)').matches;
  const dlg = dialog(`<form><div class="dlg-body"><h2 ${touch ? 'tabindex="-1" autofocus' : ''}>${esc(t('barcode.baslik'))}</h2>
      <div class="barcode-view" hidden><video muted playsinline></video></div>
      <div class="barcode-tools">
        <label class="field">${esc(t('barcode.numara'))} <input name="code" inputmode="numeric" autocomplete="off" maxlength="17" placeholder="869…"></label>
        <button type="button" class="btn" data-photo>${icons.image}${esc(t('barcode.fotograftan'))}</button>
        <input type="file" accept="image/*" hidden>
      </div>
      <div class="barcode-new" hidden><p>${esc(t('barcode.yeni_urun'))}</p>
        <label class="field">${esc(t('fridge.urun'))} <input name="name" maxlength="120" autocomplete="off"></label></div>
      <p class="hint barcode-status" role="status"></p></div>
    <div class="dlg-foot"><span class="spacer"></span><button type="button" class="btn" data-close>${esc(t('create.kapat'))}</button>
      <button type="submit" class="btn primary">${esc(t('admin.ekle'))}</button></div></form>`);
  const form = field<HTMLFormElement>(dlg, 'form'), view = field<HTMLElement>(dlg, '.barcode-view'), video = field<HTMLVideoElement>(dlg, 'video');
  const code = field(dlg, '[name=code]'), name = field(dlg, '[name=name]'), fresh = field<HTMLElement>(dlg, '.barcode-new');
  const status = field<HTMLElement>(dlg, '.barcode-status'), file = field(dlg, '[type=file]');
  let detector: Promise<Detector> | null = null;
  let stream: MediaStream | null = null;
  let timer = 0;
  /** The code whose name is being asked. */
  let asking = '';
  let last = { code: '', at: 0 };
  const reader = () => (detector ??= makeDetector().catch((e) => { detector = null; throw e; }));

  function take(value: string) {
    last = { code: value, at: Date.now() };
    haptic();
    const known = rememberedProduct(value);
    if (known) return give(value, known.name, known.category);
    asking = value;
    code.value = value;
    fresh.hidden = false;
    status.textContent = '';
    name.focus();
  }
  function give(value: string, label: string, category: string) {
    // It is still in front of the camera, however long typing the name took.
    last = { code: value, at: Date.now() };
    asking = '';
    fresh.hidden = true;
    code.value = name.value = '';
    const line = found({ code: value, name: label, category });
    if (line === undefined) return dlg.close();
    status.textContent = line;
    view.classList.add('hit');
    setTimeout(() => view.classList.remove('hit'), 700);
  }

  async function look() {
    if (!dlg.open || !stream) return;
    if (!asking && video.readyState >= 2) {
      try {
        const codes = await (await reader()).detect(video);
        const read = codes.map((c) => productCode(c.rawValue)).find(Boolean);
        // The same thing stays in front of the camera for a while.
        if (read && read === last.code && Date.now() - last.at < 3000) last.at = Date.now();
        else if (read && dlg.open && !asking) take(read);
      } catch (e) {
        console.warn('Barcode', e);
        status.textContent = t('barcode.okunamadi');
        return stop();
      }
    }
    timer = window.setTimeout(look, 180);
  }
  function stop() {
    clearTimeout(timer);
    stream?.getTracks().forEach((track) => track.stop());
    stream = null;
    view.hidden = true;
  }
  async function start() {
    try {
      const got = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment', width: { ideal: 1280 } } });
      if (!dlg.open) return got.getTracks().forEach((track) => track.stop());
      stream = got;
      video.srcObject = got;
      view.hidden = false;
      await video.play();
      void look();
    } catch {
      if (!dlg.open) return;
      status.textContent = t('barcode.kamera_yok');
      code.focus();
    }
  }

  form.addEventListener('submit', (e) => {
    e.preventDefault();
    if (asking) {
      const label = name.value.trim();
      if (!label) return name.focus();
      const value = asking;
      rememberProduct(value, label);
      return give(value, label, guessFoodCategory(label));
    }
    // Hand-held readers type the digits and press Enter.
    const typed = productCode(code.value);
    if (typed) take(typed);
    else {
      status.textContent = t('barcode.gecersiz');
      code.select();
    }
  });
  code.addEventListener('input', () => {
    if (asking && productCode(code.value) !== asking) {
      asking = '';
      fresh.hidden = true;
    }
  });
  field(dlg, '[data-photo]').addEventListener('click', () => file.click());
  file.addEventListener('change', async () => {
    const picture = file.files?.[0];
    file.value = '';
    if (!picture) return;
    status.textContent = t('admin.yukleniyor');
    try {
      const image = await createImageBitmap(picture);
      const codes = await (await reader()).detect(image).finally(() => image.close());
      const read = codes.map((c) => productCode(c.rawValue)).find(Boolean);
      if (!dlg.open) return;
      if (read) take(read);
      else status.textContent = t('barcode.bulunamadi');
    } catch (e) {
      console.warn('Barcode', e);
      status.textContent = t('barcode.okunamadi');
    }
  });
  field(dlg, '[data-close]').addEventListener('click', () => dlg.close());
  dlg.addEventListener('close', stop);
  void start();
  return dlg;
}
