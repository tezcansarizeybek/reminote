import { guessFoodCategory, options, UNITS, unitLabel } from './food';
import type { FridgeItem } from './fridge';
import { reviewMatches, suggestions, type ScanEvent } from './fridge-detection';
import { locale, t } from './i18n';
import { icons } from './icons';
import { readSpaceField, spaceField } from './sharing';
import { currentUid, draft, save, snapshot, watch } from './sync';
import { dialog, esc, field, qty } from './ui';

// Rasterize locally. Only the downscaled pixels go to the worker, without EXIF or a file name.
async function prepare(file: File) {
  const image = await createImageBitmap(file);
  const canvas = document.createElement('canvas');
  try {
    const scale = Math.min(1, 1280 / Math.max(image.width, image.height));
    canvas.width = Math.max(1, Math.round(image.width * scale));
    canvas.height = Math.max(1, Math.round(image.height * scale));
    canvas.getContext('2d')!.drawImage(image, 0, 0, canvas.width, canvas.height);
  } finally {
    image.close();
  }
  return canvas;
}

export function openScanner() {
  const uid = currentUid();
  const base = draft<FridgeItem>('fridge');
  const dlg = dialog(`<form class="scan-form">
    <div class="dlg-body">
      <h2>${esc(t('scan.title'))}</h2>
      <div class="scan-source">
        <p class="hint">${esc(t('scan.privacy'))}</p>
        <div class="scan-pick">
          <input type="file" accept="image/*" capture="environment" hidden data-camera>
          <input type="file" accept="image/*" hidden data-photo>
          <button class="btn" type="button" data-take>${icons.camera}${esc(t('scan.take'))}</button>
          <button class="btn" type="button" data-pick>${icons.image}${esc(t('scan.choose'))}</button>
        </div>
        <div class="scan-preview"></div>
      </div>
      <div class="scan-status" role="status"></div>
      <fieldset class="scan-review" hidden disabled>
        ${spaceField('fridge', base)}
        <div class="scan-actions">
          <button type="button" class="btn small" data-more>${icons.camera}${esc(t('scan.more'))}</button>
          <button type="button" class="btn small" data-extra>${icons.plus}${esc(t('fridge.urun'))}</button>
        </div>
        <div class="scan-items"></div>
      </fieldset>
    </div>
    <div class="dlg-foot"><span class="spacer"></span>
      <button type="button" class="btn" data-close>${esc(t('ai.vazgec'))}</button>
      <button class="btn primary" type="submit" disabled>${esc(t('scan.start'))}</button>
    </div>
  </form>`, 'scan-dialog');
  const form = field<HTMLFormElement>(dlg, 'form');
  const status = field<HTMLElement>(form, '.scan-status');
  const source = field<HTMLElement>(form, '.scan-source');
  const review = field<HTMLFieldSetElement>(form, '.scan-review');
  const list = field<HTMLElement>(form, '.scan-items');
  const submit = field<HTMLButtonElement>(form, '[type=submit]');
  const preview = field<HTMLElement>(form, '.scan-preview');
  const close = field<HTMLButtonElement>(form, '[data-close]');
  const pickers = [...form.querySelectorAll<HTMLButtonElement>('.scan-pick button')];
  let worker: Worker | null = null;
  let timer: number | undefined;
  let photo: HTMLCanvasElement | null = null;
  let saving = false;
  let hasReview = false;
  let attempt = 0;

  function stop() {
    attempt++;
    clearTimeout(timer);
    worker?.terminate();
    worker = null;
  }
  function showReview(message: string) {
    stop();
    hasReview = true;
    source.hidden = true;
    photo = null;
    preview.replaceChildren();
    review.disabled = review.hidden = false;
    close.textContent = t('ai.vazgec');
    status.textContent = message;
    refresh();
    field(form, '.dlg-body').scrollTop = 0;
  }
  function back() {
    showReview(list.childElementCount ? t('scan.review') : t('scan.empty'));
  }
  field<HTMLButtonElement>(form, '[data-more]').onclick = () => {
    review.disabled = review.hidden = true;
    source.hidden = false;
    close.textContent = t('scan.back');
    status.textContent = '';
    submit.disabled = true;
    submit.textContent = t('scan.start');
    pickers.forEach((b) => { b.disabled = false; });
    field(form, '.dlg-body').scrollTop = 0;
  };
  const addingShelf = () => hasReview && review.hidden;
  close.onclick = () => addingShelf() ? back() : dlg.close();
  dlg.addEventListener('cancel', (event) => {
    if (saving || addingShelf()) event.preventDefault();
    if (addingShelf()) back();
  });
  dlg.addEventListener('click', (event) => {
    if (event.target !== dlg || (!saving && !addingShelf())) return;
    event.stopImmediatePropagation();
    if (!saving) back();
  }, true);

  async function select(file?: File) {
    if (!file || saving || worker || !review.hidden) return;
    const id = ++attempt;
    pickers.forEach((b) => { b.disabled = true; });
    submit.disabled = true;
    submit.textContent = t('scan.start');
    photo = null;
    preview.replaceChildren();
    status.textContent = t('admin.yukleniyor');
    try {
      if (file.size > 30 * 1024 * 1024) {
        status.textContent = t('media.imageLimit');
        return;
      }
      const canvas = await prepare(file);
      if (id !== attempt || !dlg.open) return;
      photo = canvas;
      preview.append(canvas);
      status.textContent = '';
      submit.disabled = false;
    } catch {
      if (id === attempt) status.textContent = t('attachments.gorsel_acilamadi_jpeg_png_veya_webp');
    } finally {
      if (id === attempt) pickers.forEach((b) => { b.disabled = false; });
    }
  }
  for (const [button, input] of [['[data-take]', '[data-camera]'], ['[data-pick]', '[data-photo]']]) {
    const file = field<HTMLInputElement>(form, input);
    field<HTMLButtonElement>(form, button).onclick = () => file.click();
    file.onchange = () => { void select(file.files?.[0]); file.value = ''; };
  }

  const rows = () => [...list.querySelectorAll<HTMLElement>('.scan-row')];
  const selected = () => rows().filter((row) => field(row, '[data-include]').checked);
  function refresh() {
    if (review.hidden || saving) return;
    const space = readSpaceField(form, base);
    const all = rows();
    const inputs = all.map((row) => ({
      name: field(row, '[data-name]').value, checked: field(row, '[data-include]').checked,
    }));
    const results = reviewMatches(inputs, snapshot<FridgeItem>('fridge'), space);
    let count = 0;
    let blocked = false;
    all.forEach((row, i) => {
      const { key, duplicate, matches } = results[i];
      const { name, checked } = inputs[i];
      field(row, '[data-include]').setAttribute('aria-label', t('bulk.sec') + ' ' + name);
      const details = field<HTMLFieldSetElement>(row, '.scan-details');
      details.disabled = details.hidden = !checked;
      const pieces = field(row, '[data-unit]').value === 'pcs';
      const amount = field(row, '[data-qty]');
      amount.min = pieces ? '1' : '0.001';
      amount.step = pieces ? '1' : 'any';
      const warning = field<HTMLElement>(row, 'small');
      warning.hidden = !duplicate && !matches.length;
      warning.textContent = duplicate ? t('scan.duplicate') : matches.length
        ? t('scan.exists') + ' · ' + matches.map((m) => qty(m.quantity, unitLabel(m.unit))).join(', ') : '';
      const consent = field(row, '[data-separate]');
      // A previous confirmation must not carry over to a different product or inventory.
      const signature = matches.length ? JSON.stringify([space, key, matches.map((m) => [m.id, m.quantity, m.unit])]) : '';
      if (!checked || signature !== consent.dataset.for) consent.checked = false;
      consent.dataset.for = signature;
      consent.parentElement!.hidden = !matches.length || duplicate;
      if (!checked) return;
      count++;
      if (!key || duplicate || (matches.length && !consent.checked)) blocked = true;
    });
    submit.disabled = !count || blocked;
    submit.textContent = `${t('ai.kaydet')} (${count})`;
  }
  form.addEventListener('input', refresh);
  const unwatch = watch('fridge', refresh);
  dlg.addEventListener('close', () => {
    unwatch();
    stop();
    photo = null;
  });

  const units = options(Object.fromEntries(UNITS.map((u) => [u, unitLabel(u)])), 'pcs');
  function addRow(item?: ReturnType<typeof suggestions>[number]) {
    const row = document.createElement('div');
    row.className = 'scan-row';
    row.innerHTML = `<input type="checkbox" data-include ${item ? '' : 'checked'}>
      ${item ? '<canvas width="96" height="96"></canvas>' : ''}
      <div class="scan-name"><input data-name aria-label="${esc(t('fridge.urun'))}" placeholder="${esc(t('fridge.urun'))}" maxlength="100" value="${esc(item?.name ?? '')}">
        <small hidden></small></div>
      <fieldset class="scan-details" disabled hidden>
        <label class="scan-consent" hidden><input type="checkbox" data-separate>${esc(t('scan.separate'))}</label>
        <label>${esc(t('fridge.miktar'))}<input data-qty type="number" inputmode="decimal" max="9999" value="1" required></label>
        <label>${esc(t('fridge.birim'))}<select data-unit>${units}</select></label>
        <label>${esc(t('fridge.son_kullanma'))}<input type="date" data-expiry></label>
      </fieldset>`;
    const check = field(row, '[data-include]');
    const name = field(row, '[data-name]');
    name.oninput = () => { check.checked = true; };
    if (item && photo) {
      row.dataset.category = item.category;
      const { xmin, ymin, xmax, ymax } = item.box;
      const w = photo.width, h = photo.height;
      const width = (xmax - xmin) * w, height = (ymax - ymin) * h;
      const scale = 96 / Math.max(width, height);
      field<HTMLCanvasElement>(row, 'canvas').getContext('2d')!.drawImage(photo, xmin * w, ymin * h, width, height,
        (96 - width * scale) / 2, (96 - height * scale) / 2, width * scale, height * scale);
    }
    list.append(row);
    if (!item) { name.focus(); refresh(); }
  }
  field<HTMLButtonElement>(form, '[data-extra]').onclick = () => addRow();

  function fail() {
    stop();
    status.textContent = t('scan.failed');
    pickers.forEach((b) => { b.disabled = false; });
    submit.disabled = false;
  }
  function scan() {
    if (!photo || worker || submit.disabled) return;
    submit.disabled = true;
    pickers.forEach((b) => { b.disabled = true; });
    status.textContent = t('scan.loading');
    const id = ++attempt;
    photo.toBlob((blob) => {
      if (id !== attempt || !dlg.open) return;
      if (!blob) return fail();
      try {
        const active = new Worker(new URL('./fridge-worker.ts', import.meta.url), { type: 'module' });
        worker = active;
        timer = window.setTimeout(fail, 300000);
        active.onerror = () => { if (worker === active) fail(); };
        active.onmessage = ({ data }: MessageEvent<ScanEvent>) => {
          if (worker !== active || !dlg.open) return;
          if (data.type === 'error') return fail();
          if (data.type === 'loading') status.textContent = `${t('scan.loading')} %${data.percent}`;
          if (data.type === 'running') status.textContent = t('scan.running');
          if (data.type !== 'results') return;
          const previous = rows().map((row) => field(row, '[data-name]').value);
          const found = suggestions(data.detections, locale() === 'tr', previous);
          const firstNew = list.childElementCount;
          found.forEach(addRow);
          showReview(found.length ? t('scan.review') : previous.length ? t('scan.noNew') : t('scan.empty'));
          if (firstNew && found.length) list.children[firstNew].scrollIntoView({ block: 'start' });
        };
        active.postMessage(blob);
      } catch { fail(); }
    }, 'image/jpeg', 0.94);
  }

  async function commit() {
    refresh();
    if (!uid || saving || submit.disabled) return;
    const space = readSpaceField(form, base);
    const picks = selected();
    saving = true;
    const controls = [...form.querySelectorAll<HTMLInputElement | HTMLSelectElement | HTMLButtonElement>('button:enabled, input:enabled, select:enabled')];
    controls.forEach((el) => el.disabled = true);
    status.textContent = t('ai.kaydediliyor');
    try {
      for (const row of picks) {
        if (!dlg.open || uid !== currentUid()) return;
        const name = field(row, '[data-name]');
        const category = name.value === name.defaultValue && row.dataset.category ? row.dataset.category : guessFoodCategory(name.value);
        const date = field(row, '[data-expiry]').value;
        const record = draft<FridgeItem>('fridge', { name: name.value.trim(), quantity: field(row, '[data-qty]').valueAsNumber,
          unit: field(row, '[data-unit]').value, category, expires_at: date ? new Date(`${date}T23:59:00`).toISOString() : null });
        await save('fridge', { ...record, _space: space });
        row.remove();
      }
      dlg.close();
    } catch {
      status.textContent = t('shopping.urunler_kaydedilemedi_kalanlari_tekrar_deneyebilirsi');
    } finally {
      saving = false;
      controls.forEach((el) => el.disabled = false);
      refresh();
    }
  }
  form.onsubmit = (e) => {
    e.preventDefault();
    if (review.hidden) scan();
    else void commit();
  };
  return dlg;
}
