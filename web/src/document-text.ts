import { ocrLocale, t } from './i18n';
import type { Worker } from 'tesseract.js';

const MAX_FILE_BYTES = 20 * 1024 * 1024;

async function textReader(progress: (status: string) => void): Promise<Worker> {
  progress(t("document-text.metin_tanima_hazirlaniyor"));
  const [{ createWorker }, { default: workerPath }, { default: corePath }] = await Promise.all([
    import('tesseract.js'),
    import('tesseract.js/dist/worker.min.js?url'),
    import('tesseract.js-core/tesseract-core-lstm.wasm.js?url'),
  ]);
  return createWorker([...new Set([ocrLocale(), 'eng'])], 1, {
    workerPath, corePath, workerBlobURL: false,
    logger: ({ status, progress: ratio }) => {
      if (status === 'recognizing text') progress(t("document-text.metin_okunuyor", { p0: (Math.round(ratio * 100)) }));
    },
  });
}

/** The words in a picture, line by line, with their places in parts of it. */
export async function wordsIn(image: HTMLCanvasElement, progress: (status: string) => void, signal: AbortSignal) {
  const worker = await textReader(progress), stop = () => void worker.terminate();
  signal.addEventListener('abort', stop, { once: true });
  try {
    signal.throwIfAborted();
    const { data } = await worker.recognize(image, {}, { blocks: true });
    return (data.blocks ?? []).flatMap((b) => b.paragraphs.flatMap((p) => p.lines.map((l) => l.words.map(({ text, bbox: { x0, y0, x1, y1 } }) => (
      { text, x: x0 / image.width, y: y0 / image.height, width: (x1 - x0) / image.width, height: (y1 - y0) / image.height })))));
  } finally {
    signal.removeEventListener('abort', stop);
    await worker.terminate();
  }
}

export async function documentText(file: File, progress: (status: string) => void, signal: AbortSignal) {
  if (file.size > MAX_FILE_BYTES) throw new Error(t("document-text.belge_en_fazla_20_mb_olabilir"));
  const extension = file.name.split('.').at(-1)?.toLowerCase();
  if (extension === 'txt' || extension === 'csv') {
    const data = await file.arrayBuffer();
    const utf8 = new TextDecoder().decode(data);
    return utf8.includes('\ufffd') ? new TextDecoder('windows-1254').decode(data) : utf8;
  }

  let worker: Worker | undefined;
  const terminate = () => { if (worker) void worker.terminate(); };
  const recognize = async (image: File | HTMLCanvasElement) => {
    signal.throwIfAborted();
    if (!worker) {
      worker = await textReader(progress);
    }
    signal.throwIfAborted();
    return (await worker.recognize(image)).data.text;
  };

  try {
    signal.addEventListener('abort', terminate, { once: true });
    if (extension !== 'pdf') {
      if (!file.type.startsWith('image/') && !/^(jpe?g|png|webp|bmp|tiff?)$/.test(extension ?? '')) {
        throw new Error(t("document-text.pdf_gorsel_txt_veya_csv_secin"));
      }
      return await recognize(file);
    }

    const [pdf, { default: workerUrl }] = await Promise.all([
      import('pdfjs-dist/legacy/build/pdf.mjs'),
      import('pdfjs-dist/legacy/build/pdf.worker.min.mjs?url'),
    ]);
    pdf.GlobalWorkerOptions.workerSrc = workerUrl;
    const task = pdf.getDocument({ data: await file.arrayBuffer() });
    const cancel = () => { void task.destroy(); };
    signal.addEventListener('abort', cancel, { once: true });
    try {
      const document = await task.promise;
      if (document.numPages > 50) throw new Error(t("document-text.bir_seferde_en_fazla_50_pdf"));
      const pages: string[] = [];
      for (let index = 1; index <= document.numPages; index++) {
        signal.throwIfAborted();
        progress(t("document-text.sayfa_okunuyor", { p0: (index), p1: (document.numPages) }));
        const page = await document.getPage(index);
        const { items } = await page.getTextContent();
        const rows: { y: number; x: number; text: string }[] = [];
        for (const item of items) {
          if ('str' in item && item.str.trim()) rows.push({ y: item.transform[5], x: item.transform[4], text: item.str.trim() });
        }
        if (rows.length) {
          rows.sort((a, b) => b.y - a.y);
          const groups: (typeof rows)[] = [];
          for (const row of rows) {
            const group = groups.at(-1);
            if (group && Math.abs(group[0].y - row.y) <= 2) group.push(row);
            else groups.push([row]);
          }
          pages.push(groups.map((group) => group.sort((a, b) => a.x - b.x).map((item) => item.text).join(' ')).join('\n'));
        } else {
          const size = page.getViewport({ scale: 1 });
          const viewport = page.getViewport({ scale: Math.min(2.5, 2200 / Math.max(size.width, size.height)) });
          const canvas = window.document.createElement('canvas');
          canvas.width = Math.ceil(viewport.width);
          canvas.height = Math.ceil(viewport.height);
          await page.render({ viewport, canvas }).promise;
          pages.push(await recognize(canvas));
          canvas.width = canvas.height = 0;
        }
        page.cleanup();
      }
      return pages.join('\n');
    } finally {
      signal.removeEventListener('abort', cancel);
      await task.destroy();
    }
  } finally {
    signal.removeEventListener('abort', terminate);
    if (worker) await worker.terminate();
  }
}
