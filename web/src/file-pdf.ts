import EmbedPDF, { DocumentManagerPlugin, ExportPlugin, HistoryPlugin } from '@embedpdf/snippet';
import wasmUrl from '@embedpdf/pdfium/pdfium.wasm?url';
import { locale, t } from './i18n';
import { ask, dialog, esc } from './ui';

/** One document per dialog. Only the original document can be saved to this record. */
export async function editPdf(name: string, blob: Blob, save?: (pdf: Blob) => Promise<void>): Promise<HTMLDialogElement> {
  const dlg = dialog(`<div class="pdf-shell">
    <div class="pdf-tools"><h2>${esc(name)}</h2><span role="status"></span>
      <button class="btn primary" data-save disabled>${esc(t('ai.kaydet'))}</button>
      <button class="btn" data-close>${esc(t('create.kapat'))}</button>
    </div><div class="pdf-view"></div></div>`, 'file-pdf');
  const status = dlg.querySelector<HTMLElement>('[role=status]')!;
  const button = dlg.querySelector<HTMLButtonElement>('[data-save]')!;
  const close = dlg.querySelector<HTMLButtonElement>('[data-close]')!;
  if (!save) button.remove();
  // Unsaved-mark check, wired once: Escape must be prevented synchronously, then the in-app ask runs.
  let canLeave = () => true;
  let closing = false;
  const tryClose = async () => {
    if (closing || close.disabled) return;
    if (!canLeave() && !(await ask(t('files.kaydedilmemis_degisiklikler_kaybolsun_mu', { p0: name }), { danger: true }))) return;
    closing = true;
    dlg.close();
  };
  close.onclick = () => void tryClose();
  dlg.oncancel = (event) => {
    if (closing) return;
    event.preventDefault();
    void tryClose();
  };
  try {
    const viewer = EmbedPDF.init({
      type: 'container', target: dlg.querySelector('.pdf-view')!, tabBar: 'never',
      wasmUrl: new URL(wasmUrl, location.href).href, i18n: { defaultLocale: locale() },
      // Keep the viewer local, including fonts and stamp libraries.
      fonts: { ui: null, signature: null }, fontFallback: null, stamp: { manifests: [] },
      permissions: save ? undefined : { overrides: {
        modifyContents: false, modifyAnnotations: false, fillForms: false, assembleDocument: false,
      } },
      disabledCategories: ['document-open', 'document-close'],
    })!;
    const registry = await viewer.registry;
    if (!dlg.open) return dlg;
    const manager = registry.getPlugin<DocumentManagerPlugin>('document-manager')!.provides();
    const exporter = registry.getPlugin<ExportPlugin>('export')!.provides();
    const documentId = crypto.randomUUID();
    const ready = new Promise<void>((resolve) => {
      manager.onDocumentOpened(({ id }) => { if (id === documentId) resolve(); });
      dlg.addEventListener('close', () => resolve(), { once: true });
    });
    await manager.openDocumentBuffer({ documentId, name, buffer: await blob.arrayBuffer() }).toPromise();
    await ready;
    if (!dlg.open || !save) return dlg;
    const history = registry.getPlugin<HistoryPlugin>('history')!.provides().forDocument(documentId);
    canLeave = () => !history.canUndo();
    button.disabled = false;
    button.onclick = async () => {
      button.disabled = close.disabled = true;
      status.textContent = t('files.kaydediliyor');
      try {
        const buffer = await exporter.forDocument(documentId).saveAsCopy().toPromise();
        await save(new Blob([buffer], { type: 'application/pdf' }));
        dlg.close();
      } catch (e) {
        status.textContent = e instanceof Error ? e.message : t('files.kaydedilemedi');
        button.disabled = close.disabled = false;
      }
    };
  } catch (e) {
    console.error(e);
    status.textContent = t('attachments.ek_acilamadi_henuz_telefondan_yuklenmemis_olabilir');
  }
  return dlg;
}
