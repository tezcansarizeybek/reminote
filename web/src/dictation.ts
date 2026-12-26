import { locale, speechLocale, t } from './i18n';
import { audioRecorder } from './microphone';

interface Recognition extends EventTarget {
  lang: string;
  interimResults: boolean;
  start(): void;
  stop(): void;
  abort(): void;
  onresult: ((event: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
  onerror: ((event: { error: string }) => void) | null;
  onend: (() => void) | null;
}

const modelLanguages = {
  tr: 'turkish', en: 'english', 'zh-CN': 'chinese', hi: 'hindi', es: 'spanish', ar: 'arabic',
  fr: 'french', bn: 'bengali', pt: 'portuguese', ru: 'russian', id: 'indonesian', ur: 'urdu',
  de: 'german', ja: 'japanese', mr: 'marathi',
};

async function recognizeRecording(blob: Blob, signal: AbortSignal, progress: () => void): Promise<string> {
  const context = new OfflineAudioContext(1, 1, 16000);
  const buffer = await context.decodeAudioData(await blob.arrayBuffer());
  signal.throwIfAborted();
  const samples = buffer.getChannelData(0).slice();
  if (samples.length < 6000 || !samples.some((sample) => Math.abs(sample) > 0.006)) return '';
  const worker = new Worker(new URL('./transcription-worker.ts', import.meta.url), { type: 'module' });
  return new Promise<string>((resolve, reject) => {
    const stop = () => {
      worker.terminate();
      clearTimeout(timer);
      signal.removeEventListener('abort', interrupted);
    };
    const interrupted = () => {
      stop();
      reject(signal.reason);
    };
    const timer = window.setTimeout(() => {
      stop();
      reject(new Error('transcription-timeout'));
    }, 150_000);
    signal.addEventListener('abort', interrupted, { once: true });
    worker.onmessage = ({ data }: MessageEvent<{ type: string; text?: string }>) => {
      if (data.type === 'transcribing') {
        progress();
        return;
      }
      stop();
      if (data.type === 'result') resolve(data.text ?? '');
      else reject(new Error('transcription-failed'));
    };
    worker.onerror = () => {
      stop();
      reject(new Error('transcription-worker-failed'));
    };
    worker.postMessage({ samples, language: modelLanguages[locale()] }, [samples.buffer]);
  });
}

export function wireDictation(dlg: HTMLDialogElement, area: HTMLTextAreaElement, button: HTMLButtonElement, status: HTMLElement, localOnly = false) {
  const browser = window as typeof window & {
    SpeechRecognition?: new () => Recognition;
    webkitSpeechRecognition?: new () => Recognition;
  };
  const Recognizer = browser.SpeechRecognition ?? browser.webkitSpeechRecognition;
  const recognition = !localOnly && Recognizer ? new Recognizer() : null;
  const abort = new AbortController();
  const localAvailable = !!(navigator.mediaDevices && window.MediaRecorder && window.OfflineAudioContext && window.Worker);
  let local = !recognition;
  let phase: 'idle' | 'native' | 'starting' | 'recording' | 'transcribing' = 'idle';
  let base = '';
  let mic: MediaStream | undefined;
  let recorder: MediaRecorder | undefined;
  let timer = 0;

  function reset() {
    phase = 'idle';
    button.disabled = local && !localAvailable;
    button.textContent = t(local && localAvailable ? 'dictation.local' : 'create.konusarak_yaz');
    area.readOnly = false;
  }
  const append = (value: string) => {
    const result = [base, value.trim()].filter(Boolean).join(' ');
    area.value = area.maxLength > 0 ? result.slice(0, area.maxLength) : result;
  };
  const offerLocal = () => {
    local = localAvailable;
    status.textContent = t(localAvailable ? 'dictation.useLocal' : 'dictation.bu_tarayici_sesle_yazmayi_desteklemiyor_metni');
    reset();
  };
  const stopMic = () => {
    clearTimeout(timer);
    mic?.getTracks().forEach((track) => track.stop());
    mic = undefined;
    recorder = undefined;
  };

  if (recognition) {
    recognition.lang = speechLocale();
    recognition.interimResults = true;
    recognition.onresult = (e) => {
      if (phase === 'native') append(Array.from(e.results, (row) => row[0].transcript).join(' '));
    };
    recognition.onerror = () => {
      if (phase === 'native') offerLocal();
    };
    recognition.onend = () => {
      if (phase !== 'native') return;
      if (area.value.trim() === base) offerLocal();
      else {
        status.textContent = '';
        reset();
      }
    };
  } else {
    offerLocal();
  }

  async function startLocal() {
    phase = 'starting';
    area.readOnly = true;
    button.disabled = true;
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1 } });
      mic = stream;
      if (abort.signal.aborted) {
        stopMic();
        return;
      }
      const rec = recorder = audioRecorder(stream);
      const parts: Blob[] = [];
      rec.ondataavailable = ({ data }) => { if (data.size) parts.push(data); };
      rec.onerror = () => {
        parts.length = 0;
        stopMic();
        status.textContent = t('editor.ses_kaydi_kesildi');
        reset();
      };
      rec.onstop = async () => {
        stopMic();
        if (abort.signal.aborted || phase !== 'recording') return;
        phase = 'transcribing';
        button.disabled = true;
        status.textContent = t('dictation.loadingModel');
        try {
          const text = await recognizeRecording(new Blob(parts, { type: rec.mimeType }), abort.signal, () => {
            status.textContent = t('dictation.transcribing');
          });
          if (abort.signal.aborted) return;
          if (text) append(text);
          status.textContent = text ? '' : t('dictation.noSpeech');
        } catch {
          if (!abort.signal.aborted) status.textContent = t('dictation.localFailed');
        } finally {
          reset();
        }
      };
      rec.start(1000);
      phase = 'recording';
      button.disabled = false;
      button.textContent = t('dictation.dikteyi_bitir');
      status.textContent = t('dictation.localListening');
      timer = window.setTimeout(() => { if (rec.state === 'recording') rec.stop(); }, 60000);
    } catch (error) {
      stopMic();
      if (!abort.signal.aborted) {
        status.textContent = (error as Error).name === 'NotAllowedError'
          ? t('dictation.mikrofon_izni_gerekiyor')
          : t('editor.mikrofon_acilamadi_izinleri_kontrol_edin');
      }
      reset();
    }
  }

  button.addEventListener('click', () => {
    if (phase === 'native') {
      recognition?.stop();
    } else if (phase === 'recording') {
      if (recorder?.state === 'recording') recorder.stop();
    } else if (phase === 'idle') {
      base = area.value.trim();
      if (local) {
        if (localAvailable) void startLocal();
        return;
      }
      try {
        phase = 'native';
        recognition!.start();
        area.readOnly = true;
        button.textContent = t('dictation.dikteyi_bitir');
        status.textContent = t('dictation.dinleniyor');
      } catch {
        offerLocal();
      }
    }
  });
  dlg.addEventListener('close', () => {
    abort.abort();
    if (phase === 'native') {
      phase = 'idle';
      recognition?.abort();
    }
    if (recorder?.state === 'recording') recorder.stop();
    stopMic();
  }, { once: true });
}
