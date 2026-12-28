// SPDX-License-Identifier: AGPL-3.0-or-later
// One conversion between an Office file and the editor's own format with x2t, in a worker (bridge.js).
// x2t.js fills the worker's global scope with names of its own, hence the function around this.
(() => {
  'use strict';
  self.onmessage = ({ data: job }) => {
    const fail = (error) => self.postMessage({ error: String(error?.message ?? error) });
    self.Module = {
      // The build looks for it next to the page; compiled as it arrives, too.
      instantiateWasm(imports, done) {
        WebAssembly.instantiateStreaming(self.fetch(`${job.base}x2t/x2t.wasm`), imports)
          .then(({ instance, module }) => done(instance, module)).catch(fail);
        return {};
      },
      print() {}, printErr() {},
      onAbort: fail,
      onRuntimeInitialized() {
        try { run(self.Module, job); } catch (e) { fail(e); }
      },
    };
    self.importScripts(`${job.base}x2t/x2t.js`);
  };

  function run(x2t, { bytes, from, to, media = {}, themes = {}, fonts = {}, pdf }) {
    const { FS } = x2t;
    const folder = (path) => { try { FS.mkdir(path); } catch { /* It is there. */ } };
    ['/working', '/working/media', '/working/fonts', '/working/themes'].forEach(folder);
    const plain = (name) => !/[\\/]|^\.\.?$/.test(name);
    FS.writeFile(`/working/document.${from}`, bytes);
    if (pdf) FS.writeFile('/working/pdf.bin', pdf);
    for (const [name, data] of Object.entries(media)) if (plain(name)) FS.writeFile(`/working/media/${name}`, data);
    for (const [name, data] of Object.entries(fonts)) if (plain(name)) FS.writeFile(`/working/fonts/${name}`, data);
    for (const [name, data] of Object.entries(themes)) {
      const [theme, file] = name.split('/');
      folder(`/working/themes/${theme}`);
      folder(`/working/themes/${theme}/media`);
      FS.writeFile(`/working/themes/${theme}/media/${file}`, data);
    }
    FS.writeFile('/working/params.xml', `<?xml version="1.0" encoding="utf-8"?>
<TaskQueueDataConvert xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:xsd="http://www.w3.org/2001/XMLSchema">
<m_sFileFrom>/working/document.${from}</m_sFileFrom><m_sThemeDir>/working/themes</m_sThemeDir>
<m_sFileTo>/working/result.${to}</m_sFileTo>${pdf ? '<m_sFontDir>/working/fonts/</m_sFontDir>' : ''}
<m_bIsNoBase64>false</m_bIsNoBase64></TaskQueueDataConvert>`);
    const code = x2t.ccall('main1', 'number', ['string'], ['/working/params.xml']);
    let result;
    try { result = FS.readFile(`/working/result.${to}`); } catch { throw new Error(`x2t ${code}`); }
    if (!result.length) throw new Error(`x2t ${code}`);
    const found = {};
    if (to === 'bin') for (const name of FS.readdir('/working/media')) if (plain(name)) found[name] = FS.readFile(`/working/media/${name}`);
    self.postMessage({ bytes: result, media: found });
  }
})();
