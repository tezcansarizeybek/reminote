import { env, InterruptableStoppingCriteria, pipeline, TextStreamer } from '@huggingface/transformers';

env.allowLocalModels = false;
if (env.backends.onnx.wasm) {
  env.backends.onnx.wasm.numThreads = 1;
  env.backends.onnx.wasm.proxy = false;
}
type Generate = ((prompt: string, options: object) => Promise<{ generated_text: string }[]>) & { tokenizer: ConstructorParameters<typeof TextStreamer>[0] };
let generator: Generate | undefined;
const stopping = new InterruptableStoppingCriteria();
self.onmessage = async ({ data }: MessageEvent<{ prompt: string; input: string } | { stop: true }>) => {
  if ('stop' in data) return void stopping.interrupt();
  try {
    const load = pipeline as unknown as (task: string, model: string, options: object) => Promise<Generate>;
    generator ??= await load('text-generation', 'onnx-community/Qwen3-0.6B-ONNX', {
      device: 'webgpu',
      dtype: 'q4f16',
      revision: '79346d370dfae34801d26993fda9ae2372900fd0',
      progress_callback: (p: { file: string; progress?: number }) => {
        if (p.file?.endsWith('.onnx') && p.progress != null) self.postMessage({ percent: Math.floor(p.progress) });
      },
    });
    self.postMessage({ ready: true });
    const clean = (s: string) => s.replaceAll('<|', '< |');
    const chat =
      '<|im_start|>system\n' +
      clean(data.prompt) +
      '<|im_end|>\n<|im_start|>user\n' +
      clean(data.input) +
      '<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n';
    stopping.reset();
    const streamer = new TextStreamer(generator.tokenizer, { skip_prompt: true, skip_special_tokens: true, callback_function: (part: string) => self.postMessage({ part }) });
    const [result] = await generator(chat, { do_sample: false, max_new_tokens: 500, repetition_penalty: 1.1, return_full_text: false, streamer, stopping_criteria: stopping });
    const text = result.generated_text.trim();
    if (!text) throw Error('empty');
    self.postMessage({ text });
  } catch (error) {
    self.postMessage({ error: String(error) });
  }
};
