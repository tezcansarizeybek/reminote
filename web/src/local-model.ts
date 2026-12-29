// The small language model that runs on this device. It stays loaded between questions.
import { locale } from './i18n';

const L = (tr: string, en: string) => (locale() === 'tr' ? tr : en);
let worker: Worker | undefined, busy = false;

export async function askLocal(prompt: string, input: string, signal: AbortSignal, onText: (text: string) => void, onStatus: (status: string) => void): Promise<string> {
  signal.throwIfAborted();
  if (busy) throw Error(L('Önceki yanıt hâlâ yazılıyor.', 'The previous answer is still being written.'));
  if (!('gpu' in navigator)) throw Error(L('Bu bilgisayarda yerel model çalışmıyor: WebGPU yok.', 'The local model needs WebGPU, which is missing here.'));
  busy = true;
  const own = worker ??= new Worker(new URL('./local-worker.ts', import.meta.url), { type: 'module' });
  let sofar = '', ready = false;
  const interrupt = () => {
    // A model still loading cannot listen; one that writes stops at the next word and stays loaded.
    if (ready) own.postMessage({ stop: true });
    else fail?.(signal.reason);
  };
  let fail: ((e: unknown) => void) | undefined;
  try {
    return await new Promise<string>((resolve, reject) => {
      fail = (e) => { own.terminate(); worker = undefined; reject(e); };
      const broken = () => fail!(Error(L('Yerel model çalışmadı. Bağlantını ve boş belleği kontrol et.', 'The local model did not start. Check the connection and free memory.')));
      own.onerror = broken;
      own.onmessage = ({ data }) => {
        if (data.error) broken();
        else if (data.part) onText(sofar += data.part);
        else if (data.text) resolve(data.text);
        else if (data.ready) { ready = true; onStatus(''); }
        else onStatus(L(`Model indiriliyor · %${data.percent}`, `Downloading the model · ${data.percent}%`));
      };
      signal.addEventListener('abort', interrupt, { once: true });
      onStatus(L('Model hazırlanıyor…', 'Preparing the model…'));
      own.postMessage({ prompt, input });
    });
  } finally {
    busy = false;
    signal.removeEventListener('abort', interrupt);
  }
}
export function closeLocal() {
  worker?.terminate();
  worker = undefined;
  busy = false;
}
