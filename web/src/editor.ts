import { audioRecorder } from './microphone';
import { t } from './i18n';
import { Editor, Extension, InputRule } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { TaskItem, TaskList } from '@tiptap/extension-list';
import { TableKit } from '@tiptap/extension-table';
import Image from '@tiptap/extension-image';
import { Placeholder } from '@tiptap/extensions';
import { Markdown } from '@tiptap/markdown';
import { Fragment, type Node } from '@tiptap/pm/model';
import { commonPairs } from './note-merge';
import { icons } from './icons';
import { MAX_AUDIO_SECONDS, MAX_ATTACHMENT_BYTES, renderAttachment, prepareImage, uploadAttachment } from './attachments';

/** Images and audio stored as encrypted attachments, written as ![alt](att:id) / ![alt](att:id "audio"). */
const Attachment = Image.extend({
  draggable: true,
  addNodeView() {
    return ({ node }) => {
      const dom = document.createElement('figure');
      dom.className = 'att';
      dom.contentEditable = 'false';
      let current = node;
      renderAttachment(dom, node.attrs.src, node.attrs.alt ?? '', node.attrs.title);
      return {
        dom,
        // Attachment rendering changes its player and image DOM without changing the note.
        ignoreMutation: () => true,
        update: (next) => {
          if (next.type !== current.type) return false;
          if (next.attrs.src !== current.attrs.src || next.attrs.title !== current.attrs.title) {
            renderAttachment(dom, next.attrs.src, next.attrs.alt ?? '', next.attrs.title);
          }
          current = next;
          return true;
        },
      };
    };
  },
});

/** "[ ] " or "[x] " typed at the start of a bullet item turns the list into a checklist. */
const BulletToTask = Extension.create({
  name: 'bulletToTask',
  priority: 200,
  addInputRules() {
    return [
      new InputRule({
        find: /^\[( |x|X)?\]\s$/,
        handler: ({ state, range, chain }) => {
          const $from = state.doc.resolve(range.from);
          if ($from.depth < 2 || $from.node(-1).type.name !== 'listItem') return null;
          const checked = /x/i.test(state.doc.textBetween(range.from, range.to));
          chain().deleteRange(range).toggleTaskList().updateAttributes('taskItem', { checked }).run();
        },
      }),
    ];
  },
});

function audioMime(file: string): string {
  const extension = file.split('.').at(-1)?.toLowerCase() ?? '';
  const types: Record<string, string> = {
    mp3: 'audio/mpeg', m4a: 'audio/mp4', aac: 'audio/aac', wav: 'audio/wav', webm: 'audio/webm',
    opus: 'audio/ogg', oga: 'audio/ogg', ogg: 'audio/ogg', flac: 'audio/flac',
  };
  return types[extension] ?? 'application/octet-stream';
}

export type NoteEditor = {
  editor: Editor;
  markdown: () => string;
  /** Turns the text from `from` (what it says now) into `to`, touching only what differs: the caret and undo stay. */
  patch: (from: string, to: string) => void;
  destroy: () => void;
  isBusy: () => boolean;
};

const blocksOf = (doc: Node) => Array.from({ length: doc.childCount }, (_, i) => doc.child(i));
const isBlank = (node: Node) => node.type.name === 'paragraph' && !node.content.size;

function patchEditor(editor: Editor, from: string, to: string) {
  const read = (markdown: string) => blocksOf(editor.schema.nodeFromJSON(editor.markdown!.parse(markdown))).filter((b) => !isBlank(b));
  const text = (blocks: Node[]) => blocks.map((b) => JSON.stringify(b.toJSON()));
  const { tr } = editor.state;
  const [was, will] = [read(from), read(to)];
  // Empty paragraphs (the one just started, say) are not in the text and keep their place.
  const inDoc = blocksOf(tr.doc).flatMap((b, i) => (isBlank(b) ? [] : [i]));
  if (inDoc.length !== was.length) throw new Error('the document differs from its text');
  const pairs = [...commonPairs(text(was), text(will)), [was.length, will.length]];
  const changes: { a: [number, number]; b: [number, number] }[] = [];
  let a = 0;
  let b = 0;
  for (const [x, y] of pairs) {
    if (x > a || y > b) changes.push({ a: [a, x], b: [b, y] });
    a = x + 1;
    b = y + 1;
  }
  // From the end, so that earlier positions still hold.
  for (const change of changes.reverse()) {
    const [first, end] = change.a;
    const at = first < inDoc.length ? inDoc[first] : inDoc.length ? inDoc[inDoc.length - 1] + 1 : 0;
    const until = end > first ? inDoc[end - 1] + 1 : at;
    const blocks = blocksOf(tr.doc);
    blocks.splice(at, until - at, ...will.slice(...change.b));
    if (!blocks.length) blocks.push(editor.schema.nodes.paragraph.create());
    const target = tr.doc.copy(Fragment.from(blocks));
    const start = tr.doc.content.findDiffStart(target.content);
    const ends = tr.doc.content.findDiffEnd(target.content);
    if (start === null || !ends) continue;
    // Repeated letters can make the two searches overlap.
    const overlap = Math.max(0, start - Math.min(ends.a, ends.b));
    tr.replace(start, ends.a + overlap, target.slice(start, ends.b + overlap));
  }
  if (tr.docChanged) editor.view.dispatch(tr.setMeta('addToHistory', false).setMeta('preventUpdate', true));
}

/** `space` tells where the note is, so that what is added to it goes there. */
export function createEditor(mount: HTMLElement, markdown: string, { onChange, space }: { onChange?: () => void; space?: () => string | null } = {}): NoteEditor {
  mount.classList.add('rich');
  const toolbar = document.createElement('div');
  toolbar.className = 'rich-toolbar';
  const media = document.createElement('div');
  media.className = 'rich-media';
  const surface = document.createElement('div');
  surface.className = 'rich-surface';
  const status = document.createElement('span');
  status.className = 'rich-status';
  mount.replaceChildren(toolbar, media, surface);

  const editor = new Editor({
    element: surface,
    extensions: [
      StarterKit.configure({ link: { openOnClick: false, autolink: true } }),
      TaskList,
      TaskItem.configure({ nested: true }),
      TableKit.configure({ table: { resizable: false } }),
      Attachment.configure({ inline: false, allowBase64: false }),
      Placeholder.configure({ placeholder: t("editor.yazmaya_baslayin_madde_onay_kutusu_baslik") }),
      BulletToTask,
      Markdown,
    ],
    content: markdown,
    contentType: 'markdown',
    onUpdate: () => onChange?.(),
  });

  const button = (label: string, title: string, run: () => void, active?: () => boolean, container = toolbar) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'tb';
    b.innerHTML = label;
    b.title = title;
    b.setAttribute('aria-label', title);
    b.addEventListener('mousedown', (e) => e.preventDefault());
    b.addEventListener('click', run);
    if (active) actives.push([b, active]);
    container.append(b);
    return b;
  };
  const sep = () => toolbar.append(Object.assign(document.createElement('span'), { className: 'tb-sep' }));
  const actives: [HTMLButtonElement, () => boolean][] = [];
  const c = () => editor.chain().focus();

  button(`<b>${t("editor.b")}</b>`, t("editor.kalin_ctrl_b"), () => c().toggleBold().run(), () => editor.isActive('bold'));
  button(`<i>${t("editor.i")}</i>`, t("editor.italik_ctrl_i"), () => c().toggleItalic().run(), () => editor.isActive('italic'));
  button(`<s>${t("editor.s")}</s>`, t("editor.ustu_cizili"), () => c().toggleStrike().run(), () => editor.isActive('strike'));
  sep();
  button('H1', t("editor.baslik"), () => c().toggleHeading({ level: 1 }).run(), () => editor.isActive('heading', { level: 1 }));
  button('H2', t("editor.alt_baslik"), () => c().toggleHeading({ level: 2 }).run(), () => editor.isActive('heading', { level: 2 }));
  sep();
  button('•', t("editor.madde_listesi"), () => c().toggleBulletList().run(), () => editor.isActive('bulletList'));
  button('1.', t("editor.numarali_liste_1"), () => c().toggleOrderedList().run(), () => editor.isActive('orderedList'));
  button('☑', t("editor.onay_listesi"), () => c().toggleTaskList().run(), () => editor.isActive('taskList'));
  button('❝', t("editor.alinti"), () => c().toggleBlockquote().run(), () => editor.isActive('blockquote'));
  sep();
  /** Tables and attachments go below the current top-level block, never inside a list item. */
  const topLevel = () => {
    const { $from } = editor.state.selection;
    if ($from.depth <= 1) return c();
    const after = $from.after(1);
    return c().insertContentAt(after, { type: 'paragraph' }).setTextSelection(after + 1);
  };
  button('▦', t("editor.tablo_ekle"), () => topLevel().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run());
  const tableTools = [
    button('+⇣', t("editor.alta_satir_ekle"), () => c().addRowAfter().run()),
    button('+⇢', t("editor.saga_sutun_ekle"), () => c().addColumnAfter().run()),
    button('−⇣', t("editor.satiri_sil"), () => c().deleteRow().run()),
    button('−⇢', t("editor.sutunu_sil"), () => c().deleteColumn().run()),
    button('✕▦', t("editor.tabloyu_sil"), () => c().deleteTable().run()),
  ];
  sep();

  const insertAttachment = (id: string, alt: string, audio: boolean) => {
    const { $from, to } = editor.state.selection;
    const position = $from.depth === 0 ? to : $from.after(1);
    c().insertContentAt(position, { type: 'image', attrs: { src: `att:${id}`, alt, title: audio ? 'audio' : null } }).run();
  };

  let uploading = false;
  let starting = false;
  let destroyed = false;
  let recorder: MediaRecorder | null = null;
  let timer = 0;
  const isBusy = () => uploading || starting || recorder !== null;
  const busy = async (text: string, job: () => Promise<void>) => {
    if (isBusy() || destroyed) return;
    uploading = true;
    status.textContent = text;
    try {
      await job();
      status.textContent = '';
    } catch (e) {
      console.error(e);
      status.textContent = (e as { code?: string })?.code === 'permission-denied'
        ? t('media.cloudPermission')
        : e instanceof Error && e.message && !('code' in e)
          ? e.message : t('editor.ek_yuklenemedi_baglantinizi_kontrol_edin');
    } finally {
      uploading = false;
    }
  };

  const addFiles = (files: Iterable<File>) =>
    busy(t("editor.ekler_yukleniyor"), async () => {
      for (const file of files) {
        if (destroyed) return;
        const audio = file.type.startsWith('audio/') || /\.(mp3|m4a|aac|wav|opus|oga|ogg|webm|flac)$/i.test(file.name);
        if (file.size > (audio ? MAX_ATTACHMENT_BYTES : 30 * 1024 * 1024)) {
          throw new Error(t(audio ? 'attachments.ekler_en_fazla_12_mb_olabilir' : 'media.imageLimit'));
        }
        if (!audio && !file.type.startsWith('image/') && !/\.(jpg|jpeg|png|gif|webp|heic|heif)$/i.test(file.name)) {
          throw new Error(t("editor.bir_gorsel_veya_ses_dosyasi_secin"));
        }
        const blob = audio && !file.type.startsWith('audio/')
          ? file.slice(0, file.size, audioMime(file.name))
          : audio ? file : await prepareImage(file);
        const id = await uploadAttachment(blob, { name: file.name, space: space?.() });
        if (!destroyed) insertAttachment(id, file.name.replace(/\.[^.]+$/, '').replace(/[\r\n\[\]]/g, ' '), audio);
      }
    });

  const addPicker = (label: string, icon: string, accepts: string) => {
    const picker = document.createElement('input');
    picker.type = 'file';
    picker.accept = accepts;
    picker.multiple = true;
    picker.hidden = true;
    picker.addEventListener('change', () => {
      if (picker.files?.length) void addFiles([...picker.files]);
      picker.value = '';
    });
    media.append(picker);
    button(`${icon} <span>${label}</span>`, label, () => {
      if (!isBusy()) picker.click();
    }, undefined, media).classList.add('tb-media');
  };
  addPicker(t('media.addPhoto'), icons.image, 'image/*,.heic,.heif');
  addPicker(t('media.addAudio'), icons.headphones, 'audio/*,.mp3,.m4a,.webm,.wav,.aac,.ogg,.opus,.flac');

  const recordBtn = button(`${icons.mic} <span>${t("editor.ses_kaydet")}</span>`, t("editor.ses_kaydet"), async () => {
    if (recorder?.state === 'recording') {
      recorder.stop();
      return;
    }
    if (isBusy() || destroyed) return;
    if (!navigator.mediaDevices?.getUserMedia || !window.MediaRecorder) {
      status.textContent = t("editor.bu_tarayicida_kayit_acilamadi_dosya_ekleyebilirsiniz");
      return;
    }
    starting = true;
    let stream: MediaStream | undefined;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      if (destroyed) {
        stream.getTracks().forEach((track) => track.stop());
        return;
      }
      const rec = audioRecorder(stream);
      const parts: Blob[] = [];
      const started = Date.now();
      const mic = stream;
      let size = 0;
      const reset = () => {
        mic.getTracks().forEach((track) => track.stop());
        clearInterval(timer);
        recorder = null;
        recordBtn.classList.remove('rec');
        recordBtn.innerHTML = `${icons.mic} <span>${t("editor.ses_kaydet")}</span>`;
        recordBtn.setAttribute('aria-label', t("editor.ses_kaydet"));
      };
      rec.ondataavailable = (event) => {
        if (!event.data.size) return;
        size += event.data.size;
        if (size <= MAX_ATTACHMENT_BYTES) parts.push(event.data);
        else if (rec.state === 'recording') rec.stop();
      };
      rec.onerror = () => {
        parts.length = 0;
        reset();
        status.textContent = t("editor.ses_kaydi_kesildi");
      };
      rec.onstop = () => {
        reset();
        if (destroyed || !parts.length) return;
        if (size > MAX_ATTACHMENT_BYTES) {
          status.textContent = t("editor.ses_kaydi_12_mb_sinirini_asti");
          return;
        }
        const durationMs = Date.now() - started;
        const blob = new Blob(parts, { type: rec.mimeType.split(';')[0] });
        void busy(t("editor.ses_yukleniyor"), async () => {
          const id = await uploadAttachment(blob, { name: t("editor.ses_kaydi"), durationMs, space: space?.() });
          if (!destroyed) insertAttachment(id, t("editor.ses_kaydi"), true);
        });
      };
      rec.start(1000);
      recorder = rec;
      recordBtn.classList.add('rec');
      recordBtn.setAttribute('aria-label', t("editor.ses_kaydini_bitir"));
      recordBtn.textContent = t("editor.durdur_0_00");
      timer = window.setInterval(() => {
        const elapsed = Math.floor((Date.now() - started) / 1000);
        recordBtn.textContent = t("editor.durdur", { p0: (Math.floor(elapsed / 60)), p1: (String(elapsed % 60).padStart(2, '0')) });
        if (elapsed >= MAX_AUDIO_SECONDS && rec.state === 'recording') rec.stop();
      }, 500);
    } catch {
      stream?.getTracks().forEach((track) => track.stop());
      status.textContent = t("editor.mikrofon_acilamadi_izinleri_kontrol_edin");
    } finally {
      starting = false;
    }
  }, undefined, media);
  recordBtn.classList.add('tb-media');
  status.setAttribute('role', 'status');
  media.append(status);

  surface.addEventListener('paste', (e) => {
    const files = [...(e.clipboardData?.files ?? [])].filter((f) => /^(image|audio)\//.test(f.type));
    if (!files.length) return;
    e.preventDefault();
    void addFiles(files);
  });
  surface.addEventListener('dragover', (e) => e.preventDefault());
  surface.addEventListener('drop', (e) => {
    const files = [...(e.dataTransfer?.files ?? [])].filter((f) => /^(image|audio)\//.test(f.type));
    if (!files.length) return;
    e.preventDefault();
    void addFiles(files);
  });

  function syncToolbar() {
    for (const [b, active] of actives) b.classList.toggle('on', active());
    const inTable = editor.isActive('table');
    tableTools.forEach((b) => b.classList.toggle('hidden', !inTable));
  }
  editor.on('transaction', syncToolbar);
  syncToolbar();

  return {
    editor,
    markdown: () => editor.getMarkdown().replace(/\n{3,}/g, '\n\n').trim(),
    patch: (from, to) => {
      try {
        patchEditor(editor, from, to);
      } catch (e) {
        console.warn('Replacing the whole text', e);
        editor.commands.setContent(to, { contentType: 'markdown', emitUpdate: false });
      }
    },
    isBusy,
    destroy: () => {
      destroyed = true;
      if (recorder?.state === 'recording') recorder.stop();
      editor.destroy();
    },
  };
}
