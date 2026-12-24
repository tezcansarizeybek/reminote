import wasmUrl from '../node_modules/@huggingface/transformers/dist/ort-wasm-simd-threaded.jsep.wasm?url';
import { env, pipeline } from '@huggingface/transformers';
import { minimumScore, products, type Detection, type ScanEvent } from './fridge-detection';

env.allowLocalModels = false;
if (env.backends.onnx.wasm) {
  env.backends.onnx.wasm.numThreads = 1;
  env.backends.onnx.wasm.proxy = false;
  // Use the WASM runtime bundled with the app.
  env.backends.onnx.wasm.wasmPaths = { wasm: new URL(wasmUrl, self.location.href).href };
}

const send = (event: ScanEvent) => self.postMessage(event);
self.onmessage = async ({ data }: MessageEvent<Blob>) => {
  try {
    const detector = await pipeline('zero-shot-object-detection', 'Xenova/owlvit-base-patch32', {
      revision: 'b75f4e52949639c3bb0b96546ea4149482f6e7ef',
      device: 'wasm', dtype: 'q4',
      progress_callback: (event) => {
        if (event.status === 'progress' && event.file.endsWith('.onnx') && Number.isFinite(event.progress)) {
          send({ type: 'loading', percent: Math.floor(event.progress) });
        }
      },
    });
    send({ type: 'running' });
    const detections = await detector(data, products.map(([prompt]) => prompt), {
      threshold: minimumScore, percentage: true, top_k: 100,
    });
    send({ type: 'results', detections: detections as Detection[] });
  } catch (error) {
    console.warn('Fridge detection failed', error);
    send({ type: 'error' });
  }
};
