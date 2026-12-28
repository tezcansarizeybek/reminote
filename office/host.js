// SPDX-License-Identifier: AGPL-3.0-or-later
// Stands between the app and the editor, in a sandboxed frame: takes one document from the app, answers the
// editor in place of a document server, and hands the changed document back. Nothing is sent anywhere.
(() => {
  'use strict';
  /** To the app. */
  let app;
  /** To bridge.js, inside the editor's own frame. */
  let bridge;
  let editor;
  let index = 0;
  const waiting = new Map();
  let calls = 0;
  const KIND = { docx: 'word', xlsx: 'cell', pptx: 'slide' };
  const ME = { id: 'me1', idOriginal: 'me', indexUser: 1, connectionId: 'me', isCloseCoAuthoring: false, view: false };
  const locks = new Map();

  const tell = (message, transfer = []) => app.postMessage(message, transfer);
  const toEditor = (message) => editor.cryptPadMessageToOO(message);
  const ask = (message, transfer = []) => new Promise((resolve, reject) => {
    const id = ++calls;
    waiting.set(id, { resolve, reject });
    bridge.port.postMessage({ ...message, id }, transfer);
  });

  function connect(frame, first) {
    const { port1, port2 } = new MessageChannel();
    bridge = { port: port1 };
    port1.onmessage = ({ data }) => {
      if (data.id) {
        const call = waiting.get(data.id);
        waiting.delete(data.id);
        if (data.error) call?.reject(new Error(data.error));
        else call?.resolve(data);
      } else tell(data, data.bytes ? [data.bytes.buffer] : []);
    };
    frame.postMessage('reminote-bridge', '*', [port2]);
    return ask(first, [first.bytes.buffer]);
  }

  function open({ bytes, format, name, lang, dark, readOnly, user }) {
    ME.username = user;
    let loaded;
    addEventListener('message', (e) => {
      const frame = document.querySelector('iframe')?.contentWindow;
      if (e.data !== 'reminote-bridge-ready' || !frame || e.source !== frame || loaded) return;
      loaded = connect(frame, { type: 'load', bytes, format });
      loaded.catch((error) => tell({ type: 'error', message: error.message }));
    });
    const kind = KIND[format];
    editor = new DocsAPI.DocEditor('editor', {
      width: '100%',
      height: '100%',
      type: 'desktop',
      documentType: kind,
      document: {
        fileType: format,
        key: 'document',
        title: name,
        url: 'https://document.invalid/',
        permissions: { edit: !readOnly, download: true, print: true, protect: format === 'xlsx', chat: false },
      },
      editorConfig: {
        mode: readOnly ? 'view' : 'edit',
        lang,
        user: { id: 'me', name: user },
        customization: {
          uiTheme: dark ? 'theme-dark' : 'theme-classic-light',
          compactHeader: true, hideRightMenu: innerWidth < 1200, forcesave: true, chat: false, help: false,
          // Code inside a document never runs.
          macros: false, macrosMode: 'disable', plugins: false, feedback: false,
          features: { featuresTips: false },
        },
      },
      events: {
        onError: (e) => tell({ type: 'error', message: String(e?.data?.errorDescription ?? 'error') }),
        onDocumentReady: () => tell({ type: 'open' }),
        onDocumentStateChange: (e) => { if (e.data) tell({ type: 'changed' }); },
        cryptPadSendMessageFromOO: (e) => void answer(e.data.msg, () => loaded),
      },
    });
  }

  /** The part of a document server's side that one person editing alone needs. */
  async function answer(message, loaded) {
    switch (message.type) {
      case 'auth': {
        const { urls } = await loaded();
        toEditor({ type: 'authChanges', changes: [] });
        toEditor({
          type: 'auth', result: 1, sessionId: 'session', participants: [ME], locks: [], changes: [], changesIndex: 0,
          indexUser: ME.indexUser, buildVersion: '9.3.2', buildNumber: 1, licenseType: 3,
        });
        toEditor({ type: 'documentOpen', data: { type: 'open', status: 'ok', data: urls } });
        break;
      }
      case 'getMessages':
        toEditor({ type: 'message' });
        break;
      case 'isSaveLock':
        toEditor({ type: 'saveLock', saveLock: false });
        break;
      case 'getLock': {
        for (const block of message.block ?? []) {
          locks.set(typeof block === 'string' ? block : JSON.stringify(block), { time: Date.now(), user: ME.id, block });
        }
        // Sheets number their locks; the others name them.
        const sheet = [...locks.values()].some((l) => l.block?.sheetId !== undefined);
        toEditor({ type: 'getLock', locks: sheet ? [...locks.values()] : Object.fromEntries(locks) });
        break;
      }
      case 'saveChanges':
        index++;
        tell({ type: 'changed' });
        toEditor(message.endSaveChanges
          ? { type: 'unSaveLock', index, time: Date.now() }
          : { type: 'savePartChanges', changesIndex: -1, time: Date.now() });
        break;
      case 'unLockDocument':
        if (message.releaseLocks && locks.size) {
          toEditor({ type: 'releaseLock', locks: Object.fromEntries(locks) });
          locks.clear();
        }
        if (message.isSave) toEditor({ type: 'unSaveLock', index: -1, time: -1 });
        break;
      case 'forceSaveStart':
        tell({ type: 'save' });
        break;
      case 'openDocument':
        if (message.message?.c === 'imgurls') {
          const { list } = await ask({ type: 'images', names: message.message.data ?? [] });
          toEditor({ type: 'documentOpen', data: { type: 'imgurls', status: 'ok', data: { urls: list, error: 0 } } });
        }
        break;
    }
  }

  addEventListener('message', function first(e) {
    if (e.source !== parent || e.data !== 'reminote-office' || !e.ports[0]) return;
    removeEventListener('message', first);
    app = e.ports[0];
    app.onmessage = ({ data }) => {
      if (data.type === 'open') {
        try { open(data); } catch (error) { tell({ type: 'error', message: error.message }); }
      } else if (data.type === 'export') {
        ask({ type: 'export' }).then(
          ({ bytes }) => tell({ type: 'exported', id: data.id, bytes }, [bytes.buffer]),
          (error) => tell({ type: 'exported', id: data.id, error: error.message }),
        );
      }
    };
  });
  parent.postMessage('reminote-office-ready', '*');
})();
