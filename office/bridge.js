// SPDX-License-Identifier: AGPL-3.0-or-later
// The first script inside the editor's frame. The frame is sandboxed, without an origin: what the editor
// misses there is made up for, and documents are converted to and from its own format.
(() => {
  'use strict';
  const base = new URL('.', document.currentScript.src).href;

  // Settings last as long as the document is open.
  for (const name of ['localStorage', 'sessionStorage']) {
    try { void window[name].length; } catch {
      const kept = new Map();
      Object.defineProperty(window, name, { configurable: true, value: {
        getItem: (k) => kept.get(String(k)) ?? null,
        setItem: (k, v) => void kept.set(String(k), String(v)),
        removeItem: (k) => void kept.delete(String(k)),
        clear: () => kept.clear(),
        key: (i) => [...kept.keys()][i] ?? null,
        get length() { return kept.size; },
      } });
    }
  }
  // A worker's file must come from the page's own origin, and there is none: a small one here loads it.
  const NativeWorker = window.Worker;
  window.Worker = function (url, options) {
    const full = new URL(url, location.href).href;
    if (/^(blob|data):/.test(full)) return new NativeWorker(full, options);
    // Inside, addresses are taken from the file's own place, as they would be.
    const code = `const at=${JSON.stringify(full)};const load=self.importScripts.bind(self),get=self.fetch.bind(self),go=XMLHttpRequest.prototype.open;
self.importScripts=(...u)=>load(...u.map((x)=>new URL(x,at).href));
self.fetch=(u,o)=>get(typeof u==='string'?new URL(u,at).href:u,o);
XMLHttpRequest.prototype.open=function(m,u,...r){return go.call(this,m,new URL(u,at).href,...r)};
load(at);`;
    return new NativeWorker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })), options);
  };
  window.SharedWorker = undefined;

  let port;
  let format;
  const say = (message, transfer = []) => port.postMessage(message, transfer);
  const urls = () => window.AscCommon.g_oDocumentUrls;
  const read = async (url) => {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`${res.status}`);
    return new Uint8Array(await res.arrayBuffer());
  };

  /** Each conversion gets a new worker: its memory goes with it, and a bad file harms nothing else. */
  function convert(job) {
    return new Promise((resolve, reject) => {
      const worker = new Worker(`${base}convert.js`);
      const end = (then) => { worker.terminate(); then(); };
      worker.onmessage = ({ data }) => end(() => data.error ? reject(new Error(data.error)) : resolve(data));
      worker.onerror = (e) => end(() => reject(new Error(e.message || 'conversion')));
      worker.postMessage({ ...job, base });
    });
  }

  async function load({ bytes, format: f }) {
    format = f;
    const { bytes: bin, media } = await convert({ bytes, from: format, to: 'bin' });
    const all = { 'Editor.bin': URL.createObjectURL(new Blob([bin])) };
    for (const [name, data] of Object.entries(media)) all[`media/${name}`] = URL.createObjectURL(new Blob([data], { type: mime(name) }));
    return { urls: all };
  }

  const mime = (name) => ({ png: 'image/png', gif: 'image/gif', svg: 'image/svg+xml', bmp: 'image/bmp', webp: 'image/webp' })[name.split('.').pop().toLowerCase()] ?? 'image/jpeg';

  /** The pictures the document shows now, those of the slide themes too. */
  async function pictures() {
    const media = {};
    const themes = {};
    for (const [name, url] of Object.entries(urls().getUrls())) {
      if (/\.bin$/.test(name) || !url) continue;
      const data = await read(url).catch(() => null);
      if (data) media[name.replace(/^media\//, '')] = data;
    }
    for (const url of Object.keys(window.AscCommon.g_image_loader?.map_image_index ?? {})) {
      const m = /themes\/([^/]+)\/media\/([^/?]+)/.exec(url);
      const data = m && await read(url).catch(() => null);
      if (data) themes[`${m[1]}/${m[2]}`] = data;
    }
    return { media, themes };
  }

  async function save() {
    const editor = window.Asc.editor ?? window.editor;
    // What is still being typed into a cell belongs to the document.
    editor.asc_closeCellEditor?.();
    const { bytes } = await convert({ bytes: editor.asc_nativeGetFile(), from: 'bin', to: format, ...await pictures() });
    return { bytes };
  }

  /** The fonts a PDF needs, under the names the converter looks for. */
  async function fonts() {
    const loader = (window.Asc.editor ?? window.editor).FontLoader;
    const found = {};
    const suffixes = { indexR: '', indexB: '_Bold', indexI: '_Italic', indexBI: '_Bold_Italic' };
    await Promise.all(loader.fontInfos.filter((f) => f.NeedStyles).flatMap((font) => Object.entries(suffixes).map(async ([key, suffix]) => {
      const file = font[key] >= 0 && loader.fontFiles[font[key]];
      if (file) await read(`${base}fonts${file.Id}`).then((data) => { found[`${font.Name}${suffix}.ttf`] = data; }, () => {});
    })));
    return found;
  }

  /** Puts pictures into the document and returns their addresses. */
  function addPictures(files) {
    return files.map((file) => {
      const name = `image-${crypto.getRandomValues(new Uint32Array(2)).join('')}.${{ 'image/png': 'png', 'image/gif': 'gif', 'image/bmp': 'bmp' }[file.type] ?? 'jpg'}`;
      const url = URL.createObjectURL(file);
      urls().addImageUrl(name, url);
      return { name, url };
    });
  }
  const usable = (files) => [...files].filter((f) => /^image\/(png|jpe?g|gif|bmp)$/.test(f.type));

  // What the editor asks for in CryptPad's build.
  window.APP = {
    urlArgs: '',
    getImageURL: (name, done) => done(urls().getUrls()[`media/${name}`] ?? urls().getUrls()[name] ?? ''),
    UploadImageFiles(files, _type, _id, _jwt, done) {
      done(null, addPictures(usable(files)).map((p) => p.url));
    },
    AddImage(done) {
      const input = document.createElement('input');
      input.type = 'file';
      input.accept = 'image/png,image/jpeg,image/gif,image/bmp';
      input.onchange = () => { const [picture] = addPictures(usable(input.files)); if (picture) done(picture); };
      input.click();
    },
    /** Printing and "Download as PDF" both make a PDF, which the app saves. */
    printPdf(output, done) {
      void (async () => {
        try {
          const editor = window.Asc.editor ?? window.editor;
          const { bytes } = await convert({ bytes: editor.asc_nativeGetFile(), pdf: output.data, from: 'bin', to: 'pdf', fonts: await fonts(), ...await pictures() });
          say({ type: 'file', extension: 'pdf', bytes }, [bytes.buffer]);
        } catch (e) {
          say({ type: 'notice', message: e.message });
        } finally { done(); }
      })();
    },
    openURL: (url) => { if (/^(https?|mailto):/i.test(url)) window.open(url, '_blank', 'noopener'); },
    remoteTheme() {}, changeTheme() {}, onFastChange() {}, getUserColor() {},
  };

  const jobs = {
    load,
    export: save,
    images: async ({ names }) => ({ list: names.map((path) => ({ path, url: /^data:image/.test(path) ? path : urls().getUrls()[`media/${path}`] ?? urls().getUrls()[path] })).filter((i) => i.url) }),
  };
  addEventListener('message', function first(e) {
    if (e.source !== parent || e.data !== 'reminote-bridge' || !e.ports[0]) return;
    removeEventListener('message', first);
    port = e.ports[0];
    port.onmessage = async ({ data }) => {
      try {
        const result = await jobs[data.type](data);
        say({ ...result, id: data.id }, result.bytes ? [result.bytes.buffer] : []);
      } catch (error) {
        say({ id: data.id, error: error.message || 'error' });
      }
    };
  });
  parent.postMessage('reminote-bridge-ready', '*');
})();
