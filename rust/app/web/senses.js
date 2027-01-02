// The browser's side of src/platform/senses_web.rs.
let worker, next = 0, share = 0;
const waiting = new Map();

export const progress = () => share;
export function stop() {
  worker?.terminate();
  worker = undefined;
  for (const { reject } of waiting.values()) reject(new Error('stopped'));
  waiting.clear();
}
/** One question to the worker, which answers them one after the other. */
export function ask(what, data, more) {
  if (!worker) {
    worker = new Worker('/worker.js', { type: 'module' });
    worker.onerror = stop;
    worker.onmessage = ({ data: { id, progress, answer, error } }) => {
      if (progress !== undefined) { share = progress; return; }
      const asked = waiting.get(id);
      waiting.delete(id);
      if (error) asked?.reject(new Error(error)); else asked?.resolve(answer);
    };
  }
  return new Promise((resolve, reject) => {
    const id = ++next;
    waiting.set(id, { resolve, reject });
    worker.postMessage({ id, what, data, more }, [data.buffer]);
  });
}

const RATE = 16000;
/** What is heard, brought to the model's rate by the browser; take() gives what came since the last time. */
export async function openMicrophone() {
  const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
  const sound = new AudioContext({ sampleRate: RATE });
  const code = 'registerProcessor("hear", class extends AudioWorkletProcessor { process([[one]]) { if (one) this.port.postMessage(one.slice()); return true; } })';
  const url = URL.createObjectURL(new Blob([code], { type: 'text/javascript' }));
  let heard = [];
  try {
    await sound.audioWorklet.addModule(url);
  } finally {
    URL.revokeObjectURL(url);
  }
  const node = new AudioWorkletNode(sound, 'hear', { numberOfOutputs: 0 });
  node.port.onmessage = ({ data }) => heard.push(data);
  sound.createMediaStreamSource(stream).connect(node);
  return {
    take() {
      const all = new Float32Array(heard.reduce((n, h) => n + h.length, 0));
      let at = 0;
      for (const h of heard) { all.set(h, at); at += h.length; }
      heard = [];
      return all;
    },
    close() {
      stream.getTracks().forEach((t) => t.stop());
      void sound.close();
    },
  };
}
/** The camera at the back where there is one; take() gives a picture to search in and a small one to show. */
export async function openCamera() {
  const stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment', width: { ideal: 1280 }, height: { ideal: 720 } } });
  const video = document.createElement('video');
  video.muted = true;
  video.playsInline = true;
  video.srcObject = stream;
  await video.play();
  const whole = document.createElement('canvas'), small = document.createElement('canvas');
  return {
    take() {
      const width = video.videoWidth, height = video.videoHeight;
      if (!width) return null;
      whole.width = width; whole.height = height;
      const pen = whole.getContext('2d', { willReadFrequently: true });
      pen.drawImage(video, 0, 0);
      const colors = pen.getImageData(0, 0, width, height).data, gray = new Uint8Array(width * height);
      for (let i = 0; i < gray.length; i++) gray[i] = (colors[i * 4] * 77 + colors[i * 4 + 1] * 150 + colors[i * 4 + 2] * 29) >> 8;
      small.width = 360; small.height = Math.round(360 * height / width);
      small.getContext('2d').drawImage(whole, 0, 0, small.width, small.height);
      return { width, height, gray, shown: small.toDataURL('image/jpeg', 0.7) };
    },
    close() {
      stream.getTracks().forEach((t) => t.stop());
      video.srcObject = null;
    },
  };
}
export async function batteryNow() {
  const b = await navigator.getBattery();
  return [b.level, b.charging ? 1 : 0, b.charging ? b.chargingTime : b.dischargingTime];
}

// The phone's shell (rust/app/android) does what its web view does not.
const shell = globalThis.ReminoteShell;
export const inShell = () => !!shell;
export const tellInShell = (title, body) => shell.tell(title, body);
export const planInShell = (list) => shell.plan(list);
/** Google's ID token, or with `scopes` the leave to read those; null when nothing came of it. */
export const signInShell = (scopes) =>
  new Promise((resolve) => {
    window.reminoteSignedIn = resolve;
    shell.signIn(scopes);
  });
/** True once the user chose where to, and the file is there. */
export async function saveInShell(name, type, bytes) {
  const url = await new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(r.result);
    r.onerror = reject;
    r.readAsDataURL(new Blob([bytes]));
  });
  return new Promise((resolve) => {
    window.reminoteSaved = resolve;
    shell.save(name, type, url.slice(url.indexOf(',') + 1));
  });
}
// A photo of the fridge. What finds the products in it is the web client's own (web/src/fridge-worker.ts, built into
// fridge.js); the photo stays here.
/** A photo that was taken or chosen, not larger than the model needs and without what the camera wrote into it. */
export const takePhoto = (camera) =>
  new Promise((resolve, reject) => {
    const input = Object.assign(document.createElement('input'), { type: 'file', accept: 'image/*' });
    if (camera) input.capture = 'environment';
    input.addEventListener('cancel', () => resolve(null));
    input.addEventListener('change', async () => {
      const file = input.files[0];
      if (!file) return resolve(null);
      try {
        const image = await createImageBitmap(file);
        const scale = Math.min(1, 1280 / Math.max(image.width, image.height));
        const canvas = Object.assign(document.createElement('canvas'), { width: Math.max(1, Math.round(image.width * scale)), height: Math.max(1, Math.round(image.height * scale)) });
        canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
        image.close();
        const blob = await new Promise((done) => canvas.toBlob(done, 'image/jpeg', 0.94));
        resolve({ blob, width: canvas.width, height: canvas.height, address: URL.createObjectURL(blob) });
      } catch (e) {
        reject(e);
      }
    });
    input.click();
  });
let finder, end;
/** What is in it, as JSON; `tell` hears how much of the model is there, and -1 when it begins to look. */
export const findProducts = (photo, tell) =>
  new Promise((resolve, reject) => {
    stopFinding();
    const active = (finder = new Worker(new URL('fridge.js', document.baseURI), { type: 'module' }));
    const timer = setTimeout(() => end?.(), 300000);
    end = () => {
      clearTimeout(timer);
      active.terminate();
      finder = end = undefined;
      reject(new Error('stopped'));
    };
    active.onerror = () => end?.();
    active.onmessage = ({ data }) => {
      if (finder !== active) return;
      if (data.type === 'loading') tell(data.percent);
      if (data.type === 'running') tell(-1);
      if (data.type === 'results') resolve(JSON.stringify(data.detections));
      if (data.type === 'results' || data.type === 'error') end();
    };
    active.postMessage(photo.blob);
  });
export const stopFinding = () => end?.();
