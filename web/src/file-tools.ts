import './file-tools.css';
import { desktop } from './desktop';
import {
  angle,
  hit,
  isImage,
  isPdf,
  isText,
  modes,
  petal,
  point,
  shortcut,
  suggestions,
  type Mode,
} from './file-wheel';
import { locale, t } from './i18n';
import { icons } from './icons';
import { NOTE_CHANNEL } from './island-note';
import { openNoteEditor } from './notes';
import { dialog, esc, toast } from './ui';

const mac = desktop?.platform === 'darwin';
const command = mac ? '⌘' : 'Ctrl';
const keys = ['Shift', 'Alt', command, 'Shift + Alt', 'Shift + ' + command, command + ' + Alt'];
const L = (tr: string, en: string) => (locale() === 'tr' ? tr : en);
const labels = () => ({
  convert: L('Dönüştür', 'Convert'),
  resize: L('Boyutlandır', 'Resize'),
  pdf: 'PDF',
  compress: L('Sıkıştır', 'Compress'),
  ocr: L('Metni oku', 'Read text'),
  note: L('Nota aktar', 'New note'),
});
const symbols = [icons.refresh, icons.select, icons.fileText, icons.download, icons.document, icons.note];

function wheel(available: readonly Mode[], selected: Mode, interactive: boolean) {
  const names = labels();
  return `<svg class="file-wheel" viewBox="0 0 320 320" aria-label="${esc(t('files.convert'))}">
    <circle cx="160" cy="160" r="149" class="wheel-base"/>
    ${modes
      .map((mode, i) => {
        const { x, y } = point(100, angle(6, i));
        const enabled = available.includes(mode);
        const button =
          interactive && enabled ? `tabindex="0" role="button" aria-pressed="${mode === selected}"` : '';
        return `<g data-mode="${mode}" class="${!enabled ? 'unavailable' : selected === mode ? 'selected' : ''}" ${button} aria-label="${names[mode]} · ${keys[i]}">
        <path d="${petal(6, i)}"/>
        <g transform="translate(${x - 10},${y - 21})">${symbols[i].replace('<svg ', '<svg width="20" height="20" ')}</g>
        <text x="${x}" y="${y + 15}">${names[mode]}</text></g>`;
      })
      .join('')}
    <text x="160" y="156" class="wheel-name">Reminote</text>
    <text x="160" y="175">${keys[modes.indexOf(selected)]}</text>
  </svg>`;
}

/** How the File Island works; it runs outside this window. */
const island = () => `<h2>${L('Dosya Adası', 'File Island')}</h2>
  <p>${L('Reminote çalışırken herhangi bir yerden dosya sürükle ve bir tuşu basılı tut. Çark imlecin üstünde açılır, başka bir tuşa basınca onun çarkına geçer. Dosyayı bir dilime bırakman yeter. Sonuç dosyanın yanına kaydedilir, aslı değişmez.', 'While Reminote runs, drag files from anywhere and hold a key. The wheel opens over the pointer, and pressing another key switches to its wheel. Drop the files on a slice. The result is saved next to the file, the original stays as it is.')}</p>
  <div class="wheel-help">
    <div>${icons.refresh}${L('Dönüştür: görsel, ses, video, PDF, belge, tablo', 'Convert: pictures, sound, video, PDF, documents, tables')}<kbd>Shift</kbd></div>
    <div>${icons.settings}${L('Araçlar: kırp, sıkıştır, sansürle, böl, metni oku', 'Tools: crop, compress, redact, split, read text')}<kbd>${command}</kbd></div>
    <div>${icons.note}${L('Eylemler: not, görev, kopyala, ZIP, yol', 'Actions: note, task, copy, ZIP, path')}<kbd>Alt</kbd></div>
  </div>`;

export function mountConverter(host: HTMLElement) {
  host.innerHTML = `${desktop && desktop.platform !== 'linux' ? island() : `<p>${L('Dosyayı Reminote penceresine sürüklerken bir kısayol basılı tut. Bırakınca işlemi gözden geçirip onaylayabilirsin.', 'Hold a shortcut while dragging files over Reminote. Review the action after dropping.')}</p>`}
    <label class="tool-drop">${icons.upload}${L('Dosya seç veya buraya bırak', 'Choose files or drop here')}
      <input type="file" multiple></label>
    <div class="wheel-help" ${desktop && desktop.platform !== 'linux' ? 'hidden' : ''}>${modes.map((m, i) => `<div>${symbols[i]}${labels()[m]}<kbd>${keys[i]}</kbd></div>`).join('')}</div>
    <small>${L('Dosyaların bu cihazda işlenir. Asılları korunur.', 'Files are processed locally. Originals are preserved.')} · <a href="/THIRD-PARTY-NOTICES.txt" download>${L('Lisanslar', 'Licenses')}</a></small>`;
  const input = host.querySelector('input')!;
  input.onchange = () => {
    openTools(Array.from(input.files ?? []));
    input.value = '';
  };
  const zone = host.querySelector<HTMLElement>('.tool-drop')!;
  zone.ondragover = (e) => {
    if (e.dataTransfer?.types.includes('Files')) {
      e.preventDefault();
      e.dataTransfer.dropEffect = 'copy';
    }
  };
  zone.ondrop = (e) => {
    e.preventDefault();
    openTools(Array.from(e.dataTransfer?.files ?? []));
  };
}

function openTools(files: File[], preferred?: Mode) {
  if (!files.length) return;
  if (files.length > 30 || files.reduce((total, f) => total + f.size, 0) > 100_000_000) {
    toast(L('En fazla 30 dosya ve toplam 100 MB seçebilirsin.', 'Select up to 30 files totaling 100 MB.'));
    return;
  }
  const available = suggestions(files);
  const pdf = files.some(isPdf);
  let mode = preferred && available.includes(preferred) ? preferred : available[0];
  const baseName = files.length > 1 ? 'Reminote' : files[0].name.replace(/\.[^.]+$/, '') || 'Reminote';
  const dlg = dialog(
    `<div class="wheel-inner">
    <header><div><h2>${esc(t('files.convert'))}</h2><small>${files.length > 1 ? files.length + ' ' + L('dosya', 'files') : esc(files[0].name)}</small></div>
      <button type="button" class="icon-btn" aria-label="${esc(t('create.kapat'))}" data-close>${icons.close}</button></header>
    ${files.length > 1 ? `<details class="wheel-order"><summary>${L('Dosya sırası', 'File order')}</summary><ol></ol></details>` : ''}
    <div class="wheel-layout"><div class="wheel-holder"></div><form class="tool-body"></form></div>
    <p role="status"></p></div>`,
    'wheel-dialog',
  );
  const form = dlg.querySelector('form')!;
  const holder = dlg.querySelector<HTMLElement>('.wheel-holder')!;
  const status = dlg.querySelector<HTMLElement>('[role=status]')!;
  const abort = new AbortController();
  dlg.addEventListener('close', () => abort.abort(), { once: true });
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  let busy = false;
  const list = dlg.querySelector('ol');
  function order() {
    if (!list) return;
    list.innerHTML = files
      .map(
        (f, i) => `<li><span>${i + 1}. ${esc(f.name)}</span>
      <button class="btn small" data-pos="${i}" data-dir="-1" aria-label="${esc(t('calendar.onceki'))}" ${i === 0 ? 'disabled' : ''}>↑</button>
      <button class="btn small" data-pos="${i}" data-dir="1" aria-label="${esc(t('calendar.sonraki'))}" ${i === files.length - 1 ? 'disabled' : ''}>↓</button></li>`,
      )
      .join('');
  }
  order();
  if (list)
    list.onclick = (e) => {
      const item = (e.target as Element).closest<HTMLButtonElement>('button[data-pos]');
      if (!item || busy) return;
      const i = Number(item.dataset.pos),
        j = i + Number(item.dataset.dir);
      [files[i], files[j]] = [files[j], files[i]];
      order();
      status.textContent = '';
    };
  function draw() {
    holder.innerHTML = wheel(available, mode, true);
    const text = mode === 'ocr' || mode === 'note';
    const format =
      mode === 'pdf'
        ? 'pdf'
        : mode === 'compress'
          ? 'webp'
          : mode === 'resize' && files[0].type === 'image/png'
            ? 'png'
            : 'jpeg';
    form.innerHTML =
      `<strong>${labels()[mode]}</strong>` +
      (text
        ? `<p>${
            mode === 'ocr'
              ? L(
                  'Görseller ve belgeler cihazında okunur. Metni not olarak açmadan önce düzenleyebilirsin.',
                  'Read files locally and review extracted text before creating a note.',
                )
              : L(
                  'Metin dosyalarının içeriği ve diğer dosyaların adları yeni bir taslağa eklenir.',
                  'Create a draft with text file contents and other file names.',
                )
          }</p>`
        : `${mode !== 'pdf' ? `<label>${L('Çıktı', 'Output')}<select name="format">${['jpeg', 'png', 'webp'].map((f) => `<option value="${f}" ${f === format ? 'selected' : ''}>${f.toUpperCase()}</option>`).join('')}</select></label>` : ''}
       ${pdf ? `<label>${L('PDF sayfaları · boşsa tümü', 'PDF pages · empty for all')}<input name="pages" placeholder="1, 3-5, 8-6"></label>` : ''}
       ${files.some(isImage) ? `<label>${L('Azami genişlik (px)', 'Max width (px)')}<input type="number" name="width" min="1" max="16000" value="${mode === 'resize' ? 1280 : ''}" placeholder="${L('Orijinal', 'Original')}"></label>` : ''}
       <label>${L('Döndür', 'Rotate')}<select name="rotation">${[0, 90, 180, 270].map((n) => `<option value="${n}">${n}°</option>`).join('')}</select></label>
       ${mode !== 'pdf' ? `<label data-quality>${L('Kalite', 'Quality')} <output></output><input name="quality" type="range" min="10" max="100" value="${mode === 'compress' ? 65 : 90}"></label>` : ''}
       ${files.length > 1 ? `<small>${mode === 'pdf' ? L('Tek PDF oluşturulur.', 'One combined PDF.') : L('Sonuçlar ZIP olarak indirilir.', 'Results download as a ZIP.')}</small>` : ''}`) +
      `<button class="btn primary" type="submit">${text ? labels()[mode] : L('Uygula ve indir', 'Apply and download')}</button>`;
    const quality = form.querySelector<HTMLElement>('[data-quality]');
    if (quality) {
      const sync = () => {
        quality.hidden = form.querySelector('select')!.value === 'png';
        quality.querySelector('output')!.value = quality.querySelector('input')!.value + '%';
      };
      form.oninput = sync;
      sync();
    } else form.oninput = null;
  }
  function select(m: Mode, focus = false) {
    if (busy || !available.includes(m)) return;
    mode = m;
    status.textContent = '';
    draw();
    if (focus) holder.querySelector<SVGGElement>('.selected')?.focus();
  }
  holder.onclick = (e) => {
    const action = (e.target as Element).closest('[data-mode]')?.getAttribute('data-mode');
    if (action && action !== mode) select(action as Mode);
  };
  holder.onkeydown = (e) => {
    const index = available.indexOf(mode);
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      select((e.target as Element).getAttribute('data-mode') as Mode, true);
    } else if (['ArrowLeft', 'ArrowRight'].includes(e.key)) {
      e.preventDefault();
      select(available[(index + (e.key === 'ArrowLeft' ? -1 : 1) + available.length) % available.length], true);
    }
  };
  draw();
  if (preferred && preferred !== mode)
    status.textContent = L(
      'Bu dosya türü için uygun bir işlem seçildi.',
      'Selected a compatible action for this file type.',
    );
  form.onsubmit = async (e) => {
    e.preventDefault();
    if (busy) return;
    busy = true;
    const data = new FormData(form);
    const submit = form.querySelector('button')!;
    submit.disabled = true;
    status.textContent = L('İşleniyor…', 'Processing…');
    try {
      if (mode === 'note' || mode === 'ocr') {
        const blocks: string[] = [];
        for (const file of files) {
          abort.signal.throwIfAborted();
          if (isText(file) && file.size > 1_000_000)
            throw Error(L('Metin dosyası en fazla 1 MB olabilir.', 'Text file limit is 1 MB.'));
          const text = isText(file)
            ? await file.text()
            : mode === 'note'
              ? ''
              : await (
                  await import('./document-text')
                ).documentText(file, (message) => (status.textContent = message), abort.signal);
          if (mode === 'ocr' && !text.trim())
            throw Error(file.name + ' · ' + L('Metin bulunamadı.', 'No text found.'));
          blocks.push([files.length > 1 || !text ? file.name : '', text].filter(Boolean).join('\n'));
        }
        if (!dlg.open) return;
        const content = blocks.join('\n\n');
        if (mode === 'ocr') {
          const area = document.createElement('textarea');
          area.rows = 8;
          area.value = content;
          area.setAttribute('aria-label', labels().ocr);
          form.replaceChildren(area);
          const save = document.createElement('button');
          save.className = 'btn primary';
          save.type = 'button';
          save.textContent = t('shortcuts.yeni_not');
          save.onclick = () => {
            dlg.close();
            void openNoteEditor(null, 'note', { title: baseName, content: area.value });
          };
          form.append(save);
          status.textContent = '';
        } else {
          dlg.close();
          void openNoteEditor(null, 'note', { title: baseName, content });
        }
        return;
      }
      const { convert } = await import('./file-convert');
      const format = String(data.get('format') || 'pdf');
      const blob = await convert(
        files,
        format,
        String(data.get('pages') || ''),
        Number(data.get('width')),
        Number(data.get('quality')) / 100,
        Number(data.get('rotation')),
      );
      if (!dlg.open) return;
      const link = document.createElement('a');
      link.href = URL.createObjectURL(blob);
      link.download = baseName + '-reminote.' + (blob.type === 'application/zip' ? 'zip' : format);
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 30000);
      status.textContent = '✓ ' + link.download + ' · ' + Math.ceil(blob.size / 1024) + ' KB';
    } catch (error) {
      if (dlg.open) status.textContent = (error as Error).message;
    } finally {
      busy = false;
      submit.disabled = false;
    }
  };
}

let installed = false;
export function installFileWheel(ready: () => boolean) {
  if (installed || desktop?.kind !== 'main') return;
  installed = true;
  const channel = new BroadcastChannel(NOTE_CHANNEL);
  channel.onmessage = ({ data }) => {
    if (!data?.id || !ready() || !document.getElementById('view')) return;
    channel.postMessage({ taken: data.id });
    void desktop!.show();
    void openNoteEditor(null, data.kind === 'todo' ? 'todo' : 'note', { title: String(data.title), content: String(data.content) });
  };
  // Elsewhere the island opens over this window too.
  if (desktop.platform !== 'linux') return;
  let overlay: HTMLElement | undefined;
  let active: Mode | undefined;
  let timeout: number | undefined;
  let previousKey: Mode | undefined;
  let anchor = { x: 0, y: 0 };
  function hover(e: DragEvent, mode: Mode) {
    if (!overlay || mode !== previousKey || Math.hypot(e.clientX - anchor.x, e.clientY - anchor.y) < 12)
      return mode;
    const box = overlay.getBoundingClientRect();
    return hit(((e.clientX - box.left) * 320) / box.width, ((e.clientY - box.top) * 320) / box.width, mode);
  }
  function hide() {
    clearTimeout(timeout);
    overlay?.remove();
    overlay = undefined;
    active = undefined;
    previousKey = undefined;
  }
  function intercept(e: DragEvent) {
    if (!ready() || document.querySelector('dialog[open]') || !e.dataTransfer?.types.includes('Files')) return;
    const mode = shortcut(e, mac);
    if (!mode) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    e.dataTransfer.dropEffect = 'copy';
    return mode;
  }
  window.addEventListener(
    'dragover',
    (e) => {
      const mode = intercept(e);
      if (!mode) {
        hide();
        return;
      }
      if (!overlay) {
        overlay = document.createElement('div');
        overlay.className = 'wheel-overlay';
        overlay.setAttribute('aria-hidden', 'true');
        document.body.append(overlay);
      }
      if (mode !== previousKey) {
        previousKey = mode;
        anchor = { x: e.clientX, y: e.clientY };
        const size = overlay.offsetWidth;
        overlay.style.left = Math.max(0, Math.min(innerWidth - size, e.clientX - size / 2)) + 'px';
        overlay.style.top = Math.max(0, Math.min(innerHeight - size, e.clientY - size / 2)) + 'px';
      }
      const choice = hover(e, mode);
      if (active !== choice) {
        active = choice;
        overlay.innerHTML = wheel(modes, choice, false);
      }
      clearTimeout(timeout);
      timeout = window.setTimeout(hide, 1200);
    },
    true,
  );
  window.addEventListener(
    'drop',
    (e) => {
      const key = intercept(e);
      const mode = key && hover(e, key);
      hide();
      if (mode) {
        document.querySelectorAll('.files.drop').forEach((el) => el.classList.remove('drop'));
        openTools(Array.from(e.dataTransfer!.files), mode);
      }
    },
    true,
  );
  window.addEventListener(
    'dragleave',
    (e) => {
      if (!e.relatedTarget) hide();
    },
    true,
  );
  window.addEventListener('dragend', hide, true);
  window.addEventListener('blur', hide);
  window.addEventListener(
    'keydown',
    (e) => {
      if (e.key === 'Escape') hide();
    },
    true,
  );
}
