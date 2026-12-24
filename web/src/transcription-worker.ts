import { env, pipeline, type AutomaticSpeechRecognitionPipeline } from '@huggingface/transformers';

env.allowLocalModels = false;
if (env.backends.onnx.wasm) {
  env.backends.onnx.wasm.numThreads = 1;
  env.backends.onnx.wasm.proxy = false;
}

const createRecognizer = pipeline as unknown as (
  task: 'automatic-speech-recognition',
  model: string,
  options: { device: 'wasm'; dtype: 'q8' },
) => Promise<AutomaticSpeechRecognitionPipeline>;

self.onmessage = async (event: MessageEvent<{ samples: Float32Array; language: string }>) => {
  let recognizer: AutomaticSpeechRecognitionPipeline | undefined;
  try {
    recognizer = await createRecognizer('automatic-speech-recognition', 'Xenova/whisper-tiny', {
      device: 'wasm', dtype: 'q8',
    });
    self.postMessage({ type: 'transcribing' });
    const result = await recognizer(event.data.samples, {
      language: event.data.language,
      task: 'transcribe',
      chunk_length_s: 20,
      stride_length_s: 4,
      max_new_tokens: 160,
    });
    self.postMessage({ type: 'result', text: (Array.isArray(result) ? result.map((item) => item.text).join(' ') : result.text).trim() });
  } catch {
    self.postMessage({ type: 'error' });
  } finally {
    await recognizer?.dispose();
  }
};
