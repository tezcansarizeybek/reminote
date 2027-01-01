// The models of rust/worker, off the page's own thread. Their files come from this site (web/models.sh) and stay in
// the browser's cache.
import start, { Listener, Reader, sound } from './reminote_worker.js';

const started = start();
const CACHE = 'reminote-models-1';
/** The files, telling how far all of them are. */
async function files(names) {
  const cache = await globalThis.caches?.open(CACHE).catch(() => null);
  const total = {}, done = {};
  return Promise.all(names.map(async (name) => {
    const url = '/models/' + name;
    const kept = await cache?.match(url);
    if (kept) return new Uint8Array(await kept.arrayBuffer());
    const res = await fetch(url);
    if (!res.ok) throw new Error(`${name}: ${res.status}`);
    total[name] = Number(res.headers.get('Content-Length')) || 1;
    const parts = [], reader = res.body.getReader();
    done[name] = 0;
    for (let part; !(part = await reader.read()).done;) {
      parts.push(part.value);
      done[name] += part.value.length;
      const sum = (o) => Object.values(o).reduce((a, b) => a + b, 0);
      postMessage({ progress: Math.min(0.99, sum(done) / sum(total)) });
    }
    const whole = new Blob(parts);
    // A full disk only means fetching it again next time.
    await cache?.put(url, new Response(whole)).catch(() => {});
    return new Uint8Array(await whole.arrayBuffer());
  }));
}
let reader, listener;
const text = new TextDecoder();
const work = {
  async read(file) {
    reader ??= new Reader(...await files(['pp-ocrv5_mobile_det.onnx', 'latin_pp-ocrv5_mobile_rec.onnx']));
    return text.decode(file.slice(0, 4)) === '%PDF' ? reader.read_pages(file) : reader.read(file);
  },
  sound: (file, ending) => sound(file, ending),
  async write(heard, language) {
    if (!listener) {
      const [encoder, decoder, words] = await files(['base-encoder.int8.onnx', 'base-decoder.int8.onnx', 'base-tokens.txt']);
      listener = new Listener(encoder, decoder, text.decode(words));
    }
    return listener.write(heard, language);
  },
};
let last = Promise.resolve();
onmessage = ({ data: { id, what, data, more } }) => {
  last = last.then(async () => {
    try {
      await started;
      postMessage({ id, answer: await work[what](data, more) });
    } catch (e) {
      postMessage({ id, error: String(e) });
    }
  });
};
