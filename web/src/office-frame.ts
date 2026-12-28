// The full Office editor (office/ in this repository), which runs in a frame of its own. The frame is sandboxed:
// it has no origin, so neither the editor nor a document in it can reach this page, its keys or its storage.
// The document goes in and comes back through one message port and never leaves the device.
import { t, locale } from './i18n';
import { isNative, SITE } from './native';
import { isTauri } from './tauri';

/** The same as office/VERSION. */
const VERSION = '9.3.2-1';
/** The pack is too big to ship inside the apps: they load it from the site. */
const BASE = `${isNative() || isTauri ? SITE : ''}/office/${VERSION}`;

type Message = { type: string; id?: number; message?: string; error?: string; bytes?: Uint8Array<ArrayBuffer>; extension?: string };
export type OfficeFrame = { exportBlob(): Promise<Blob> };

export async function mountOfficeFrame(host: HTMLElement, blob: Blob, opts: {
  name: string; format: string; readOnly: boolean; closed: AbortSignal;
  onChange(): void; onSave(): void; onFile(file: Blob, extension: string): void; onNotice(message: string): void;
}): Promise<OfficeFrame> {
  let bytes = new Uint8Array(await blob.arrayBuffer());
  if (opts.format === 'xlsx') {
    const { shareInlineStrings } = await import('./file-sheet-strings');
    bytes = shareInlineStrings(bytes) as Uint8Array<ArrayBuffer>;
  }
  opts.closed.throwIfAborted();
  const frame = document.createElement('iframe');
  frame.className = 'office-frame';
  frame.title = opts.name;
  frame.setAttribute('sandbox', 'allow-scripts allow-popups allow-popups-to-escape-sandbox allow-modals allow-forms');
  frame.allow = 'clipboard-read *; clipboard-write *; fullscreen *';
  frame.src = `${BASE}/host.html`;
  const { port1: port, port2 } = new MessageChannel();
  const exports = new Map<number, { resolve(b: Blob): void; reject(e: Error): void }>();
  let calls = 0;

  await new Promise<void>((resolve, reject) => {
    // The page answers at once when it is there; the editor itself is large and may take a while the first time.
    let timer = setTimeout(() => fail('timeout'), 20_000);
    const stop = () => { clearTimeout(timer); removeEventListener('message', ready); };
    const fail = (message: string) => { stop(); port.close(); frame.remove(); reject(new Error(message)); };
    opts.closed.addEventListener('abort', () => fail('closed'), { once: true });
    function ready(e: MessageEvent) {
      if (e.source !== frame.contentWindow || e.data !== 'reminote-office-ready') return;
      removeEventListener('message', ready);
      clearTimeout(timer);
      timer = setTimeout(() => fail('timeout'), 180_000);
      frame.contentWindow!.postMessage('reminote-office', '*', [port2]);
      port.postMessage({
        type: 'open', bytes, format: opts.format, name: opts.name, readOnly: opts.readOnly, lang: locale().slice(0, 2),
        dark: matchMedia('(prefers-color-scheme: dark)').matches, user: 'Reminote',
      }, [bytes.buffer]);
    }
    addEventListener('message', ready);
    let open = false;
    port.onmessage = ({ data }: MessageEvent<Message>) => {
      if (data.type === 'open') { open = true; stop(); resolve(); }
      else if (data.type === 'error' && !open) fail(data.message ?? 'error');
      else if (data.type === 'error' || data.type === 'notice') opts.onNotice(data.message ?? '');
      else if (data.type === 'changed' && open) opts.onChange();
      else if (data.type === 'save') opts.onSave();
      else if (data.type === 'file' && data.bytes) opts.onFile(new Blob([data.bytes], { type: 'application/pdf' }), 'pdf');
      else if (data.type === 'exported') {
        const call = exports.get(data.id!);
        exports.delete(data.id!);
        if (data.bytes?.length) call?.resolve(new Blob([data.bytes], { type: blob.type || 'application/octet-stream' }));
        else call?.reject(new Error(t('files.kaydedilemedi')));
      }
    };
    host.append(frame);
  });

  return {
    exportBlob: () => new Promise((resolve, reject) => {
      const id = ++calls;
      exports.set(id, { resolve, reject });
      port.postMessage({ type: 'export', id });
      setTimeout(() => { if (exports.delete(id)) reject(new Error(t('files.kaydedilemedi'))); }, 180_000);
    }),
  };
}
