// Turns the pieces of a meeting into text, one after another, with the model kept loaded.
import { env, pipeline, type AutomaticSpeechRecognitionPipeline } from '@huggingface/transformers';

env.allowLocalModels = false;
if (env.backends.onnx.wasm) {
  env.backends.onnx.wasm.numThreads = 1;
  env.backends.onnx.wasm.proxy = false;
}
const load = pipeline as unknown as (task: string, model: string, options: object) => Promise<AutomaticSpeechRecognitionPipeline>;
type Gpu = { requestAdapter(): Promise<{ features: Set<string> } | null> };
let recognizer: Promise<AutomaticSpeechRecognitionPipeline> | undefined;

async function open() {
  const progress_callback = (p: { file?: string; progress?: number }) => {
    if (p.file?.endsWith('.onnx') && p.progress != null) self.postMessage({ percent: Math.floor(p.progress) });
  };
  const adapter = await (navigator as { gpu?: Gpu }).gpu?.requestAdapter().catch(() => null);
  if (adapter?.features.has('shader-f16')) {
    try {
      return await load('automatic-speech-recognition', 'onnx-community/whisper-small', { device: 'webgpu', dtype: { encoder_model: 'fp16', decoder_model_merged: 'q4' }, progress_callback });
    } catch (e) { console.warn('The larger speech model did not start', e); }
  }
  return load('automatic-speech-recognition', 'onnx-community/whisper-base', { device: 'wasm', dtype: 'q8', progress_callback });
}
let last: Promise<unknown> = Promise.resolve();
self.onmessage = ({ data }: MessageEvent<{ id: number; samples?: Float32Array; language: string }>) => {
  last = last.then(async () => {
    try {
      const run = await (recognizer ??= open());
      self.postMessage({ ready: true });
      if (!data.samples) return;
      const result = await run(data.samples, { language: data.language, task: 'transcribe', no_repeat_ngram_size: 4, max_new_tokens: 220 });
      self.postMessage({ id: data.id, text: (Array.isArray(result) ? result.map((r) => r.text).join(' ') : result.text).trim() });
    } catch (e) {
      recognizer = undefined;
      self.postMessage({ id: data.id, error: String(e) });
    }
  });
};
