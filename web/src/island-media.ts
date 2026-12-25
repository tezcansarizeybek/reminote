// Sound and video of the File Island: decoded and encoded by the web view, nothing leaves the computer.
import {
  ALL_FORMATS, AdtsOutputFormat, AudioBufferSource, BlobSource, BufferTarget, CanvasSink, Conversion, FlacOutputFormat, Input, MkvOutputFormat, MovOutputFormat,
  Mp3OutputFormat, Mp4OutputFormat, OggOutputFormat, Output, Quality, WavOutputFormat, WebMOutputFormat,
  type AudioCodec, type ConversionAudioOptions, type ConversionVideoOptions, type OutputFormat,
} from 'mediabunny';
import { desktop } from './desktop';
import { extension } from './island-catalog';

const formats: Record<string, () => OutputFormat> = {
  mp4: () => new Mp4OutputFormat(), mov: () => new MovOutputFormat(), mkv: () => new MkvOutputFormat(), webm: () => new WebMOutputFormat(),
  mp3: () => new Mp3OutputFormat(), m4a: () => new Mp4OutputFormat(), aac: () => new AdtsOutputFormat(), wav: () => new WavOutputFormat(), flac: () => new FlacOutputFormat(), ogg: () => new OggOutputFormat(),
};
const codecs: Record<string, AudioCodec> = { mp3: 'mp3', m4a: 'aac', aac: 'aac', wav: 'pcm-s16', flac: 'flac', ogg: 'opus' };
export const isVideo = (e: string) => ['mp4', 'mov', 'mkv', 'webm', 'ts'].includes(e);
/** The format a changed copy is written in. */
export const mediaFormat = (name: string) => (formats[extension(name)] ? extension(name) : 'mp4');

let ready: Promise<void> | undefined;
/** MP3 and FLAC always come from our own encoders, which most web views lack. */
const encoders = () => {
  // WebKitGTK's encoders bring the page down (seen in 2.50 with MP3 and Opus). Without them such a format is refused.
  if (desktop?.platform === 'linux') for (const name of ['AudioEncoder', 'VideoEncoder']) Reflect.deleteProperty(globalThis, name);
  return ready ??= Promise.all([import('@mediabunny/mp3-encoder'), import('@mediabunny/flac-encoder')])
  .then(([mp3, flac]) => { mp3.registerMp3Encoder(); flac.registerFlacEncoder(); });
};
const open = (file: Blob) => new Input({ formats: ALL_FORMATS, source: new BlobSource(file) });
type Options = { video?: ConversionVideoOptions; audio?: ConversionAudioOptions; trim?: { start: number; end: number }; strip?: boolean; /** Never makes the picture larger. */ height?: number };

export async function media(file: File, to: string, options: Options, progress: (n: number) => void, signal: AbortSignal): Promise<Blob> {
  await encoders();
  const target = new BufferTarget(), video = isVideo(to), input = open(file);
  const tall = options.height ? await (await input.getPrimaryVideoTrack())?.getDisplayHeight() ?? 0 : 0;
  const job = await Conversion.init({
    input, output: new Output({ format: formats[to](), target }), tracks: 'primary', showWarnings: false,
    video: video ? { ...options.video, ...(options.height && tall > options.height ? { height: options.height } : {}) } : { discard: true },
    audio: { ...(video ? {} : { codec: codecs[to] }), ...options.audio },
    ...(options.trim ? { trim: options.trim } : {}),
    ...(options.strip ? { tags: {} } : {}),
  });
  // A film must not lose its picture or its sound without a word.
  const lost = job.discardedTracks.find((t) => t.reason !== 'discarded_by_user');
  if (!job.isValid || lost) throw Error(lost?.reason ?? 'format');
  job.onProgress = progress;
  const stop = () => void job.cancel();
  signal.addEventListener('abort', stop, { once: true });
  try { await job.execute(); } finally { signal.removeEventListener('abort', stop); }
  signal.throwIfAborted();
  return new Blob([target.buffer!], { type: `${video ? 'video' : 'audio'}/${to}` });
}
export const low = () => new Quality('low');

/** Raises or lowers the sound so that its loudest moment is just below the limit. */
export async function normalize(file: File, to: string): Promise<Blob> {
  await encoders();
  const context = new OfflineAudioContext(1, 1, 48000);
  const sound = await context.decodeAudioData(await file.arrayBuffer());
  let peak = 0;
  const channels = Array.from({ length: sound.numberOfChannels }, (_, i) => sound.getChannelData(i));
  for (const c of channels) for (const s of c) peak = Math.max(peak, Math.abs(s));
  if (peak > 0.0001) for (const c of channels) for (let i = 0; i < c.length; i++) c[i] *= 0.89 / peak;
  const target = new BufferTarget(), output = new Output({ format: formats[to](), target });
  const source = new AudioBufferSource({ codec: codecs[to], ...(to === 'wav' || to === 'flac' ? {} : { quality: new Quality('high') }) });
  output.addAudioTrack(source);
  await output.start();
  await source.add(sound);
  await output.finalize();
  return new Blob([target.buffer!], { type: 'audio/' + to });
}
async function picture(file: File) {
  const input = open(file), track = await input.getPrimaryVideoTrack();
  if (!track || !(await track.canDecode())) throw Error('undecodable_source_codec');
  return { input, track, seconds: await input.computeDuration() };
}
/** Six pictures spread over the video. */
export async function snapshots(file: File, each: (c: HTMLCanvasElement, i: number) => Promise<void>) {
  const { track, seconds } = await picture(file), sink = new CanvasSink(track);
  for (let i = 0; i < 6; i++) {
    const shot = await sink.getCanvas((seconds * (i + 0.5)) / 6);
    if (!shot) continue;
    const c = document.createElement('canvas');
    c.width = shot.canvas.width;
    c.height = shot.canvas.height;
    c.getContext('2d')!.drawImage(shot.canvas, 0, 0);
    await each(c, i);
  }
}
/** Ten pictures a second, 480 px wide, at most the first 30 seconds. */
export async function gif(file: File, progress: (n: number) => void, signal: AbortSignal): Promise<Blob> {
  const { GIFEncoder, quantize, applyPalette } = await import('gifenc');
  const { track, seconds } = await picture(file), width = Math.min(480, await track.getDisplayWidth());
  const length = Math.min(30, seconds), count = Math.max(1, Math.floor(length * 10)), out = GIFEncoder();
  const times = Array.from({ length: count }, (_, i) => i / 10);
  let n = 0;
  for await (const shot of new CanvasSink(track, { width, poolSize: 1 }).canvasesAtTimestamps(times)) {
    signal.throwIfAborted();
    if (shot) {
      const { width: w, height: h } = shot.canvas;
      const { data } = (shot.canvas.getContext('2d') as CanvasRenderingContext2D).getImageData(0, 0, w, h), palette = quantize(data, 256);
      out.writeFrame(applyPalette(data, palette), w, h, { palette, delay: 100 });
    }
    progress(++n / count);
  }
  out.finish();
  return new Blob([out.bytes() as BlobPart], { type: 'image/gif' });
}
