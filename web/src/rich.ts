// The note editor of the client in Rust when it runs in a browser (rust/app/src/rich/browser.rs): the same as in
// editor.ts, without the buttons, which that client draws itself. Built by rust/app/web/build.sh into rich.js.
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { TaskItem, TaskList } from '@tiptap/extension-list';
import { TableKit } from '@tiptap/extension-table';
import Image from '@tiptap/extension-image';
import { Placeholder } from '@tiptap/extensions';
import { Markdown } from '@tiptap/markdown';
import { noteMarkdown } from './note-markdown';
import { BulletToTask, patchEditor } from './rich-core';

type Host = {
  /** What the text says now, in Markdown. */
  changed: (markdown: string) => void;
  /** What holds where the caret is, and the address of the link there. */
  state: (on: string, address: string) => void;
  /** The address and the kind of a file of the account; null when it cannot be had. */
  picture: (id: string) => Promise<[string, string] | null>;
  /** Keeps a file that was pasted or dropped; gives the Markdown that shows it. */
  keep: (name: string, bytes: Uint8Array) => Promise<string | null>;
};

/** `data:` and `blob:` addresses come from the host only; anything else a note names must be a web address. */
const isWeb = (src: string) => /^https?:\/\//i.test(src);

const Picture = (host: Host) => Image.extend({
  draggable: true,
  addNodeView() {
    return ({ node }) => {
      const dom = document.createElement('figure');
      dom.className = 'att';
      dom.contentEditable = 'false';
      const src = String(node.attrs.src ?? ''), name = String(node.attrs.alt ?? '');
      const say = (text: string) => dom.replaceChildren(Object.assign(document.createElement('span'), { className: 'pill', textContent: text }));
      const show = (url: string, mime: string) => {
        const thing = mime.startsWith('audio/') ? Object.assign(document.createElement('audio'), { controls: true }) : Object.assign(document.createElement('img'), { alt: name, referrerPolicy: 'no-referrer' });
        thing.src = url;
        dom.replaceChildren(thing);
      };
      if (isWeb(src)) show(src, 'image/');
      else if (src.startsWith('att:')) {
        say(`📎 ${name}…`);
        void host.picture(src.slice(4)).then((found) => (found ? show(...found) : say(`📎 ${name}`)), () => say(`📎 ${name}`));
      } else say(`📎 ${name}`);
      return {
        dom,
        ignoreMutation: () => true,
        update: (next) => next.type === node.type && next.attrs.src === node.attrs.src,
      };
    };
  },
});

export function mount(element: HTMLElement, markdown: string, hint: string, label: string, host: Host) {
  const editor = new Editor({
    element,
    extensions: [
      StarterKit.configure({ link: { openOnClick: false, autolink: true } }),
      TaskList,
      TaskItem.configure({ nested: true }),
      TableKit.configure({ table: { resizable: false } }),
      Picture(host).configure({ inline: false, allowBase64: false }),
      Placeholder.configure({ placeholder: hint }),
      BulletToTask,
      Markdown,
    ],
    content: markdown,
    contentType: 'markdown',
    editorProps: { attributes: { 'aria-label': label } },
  });
  const text = () => noteMarkdown(editor.getMarkdown());
  const c = () => editor.chain().focus();
  /** Tables and the like go below the block the caret is in, never into a list item. */
  const below = () => {
    const { $from } = editor.state.selection;
    // What is selected stays.
    if ($from.depth <= 1) return c().setTextSelection(editor.state.selection.to);
    const after = $from.after(1);
    return c().insertContentAt(after, { type: 'paragraph' }).setTextSelection(after + 1);
  };
  const acts: Record<string, () => boolean> = {
    bold: () => c().toggleBold().run(),
    italic: () => c().toggleItalic().run(),
    strike: () => c().toggleStrike().run(),
    code: () => c().toggleCode().run(),
    h1: () => c().toggleHeading({ level: 1 }).run(),
    h2: () => c().toggleHeading({ level: 2 }).run(),
    bullet: () => c().toggleBulletList().run(),
    number: () => c().toggleOrderedList().run(),
    check: () => c().toggleTaskList().run(),
    quote: () => c().toggleBlockquote().run(),
    rule: () => c().setHorizontalRule().run(),
    table: () => below().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
    'row+': () => c().addRowAfter().run(),
    'column+': () => c().addColumnAfter().run(),
    'row-': () => c().deleteRow().run(),
    'column-': () => c().deleteColumn().run(),
    'table-': () => c().deleteTable().run(),
    undo: () => c().undo().run(),
    redo: () => c().redo().run(),
  };
  const insert = (more: string) => {
    const { $from, to } = editor.state.selection;
    const at = $from.depth === 0 ? to : $from.after(1);
    const nodes = editor.markdown!.parse(more).content ?? [];
    c().insertContentAt(at, nodes).run();
  };
  const link = (address: string) => {
    if (!address) return void c().extendMarkRange('link').unsetLink().run();
    if (editor.state.selection.empty && !editor.isActive('link')) {
      return void c().insertContent({ type: 'text', text: address, marks: [{ type: 'link', attrs: { href: address } }] }).run();
    }
    c().extendMarkRange('link').setLink({ href: address }).run();
  };
  const state = () => {
    const on = ['bold', 'italic', 'strike', 'code', 'link', 'table'].filter((n) => editor.isActive(n));
    for (const [name, node, attrs] of [['h1', 'heading', { level: 1 }], ['h2', 'heading', { level: 2 }], ['bullet', 'bulletList', {}], ['number', 'orderedList', {}], ['check', 'taskList', {}], ['quote', 'blockquote', {}]] as const) {
      if (editor.isActive(node, attrs)) on.push(name);
    }
    host.state(on.join(' '), String(editor.getAttributes('link').href ?? ''));
  };
  const keep = (e: Event, files: FileList | undefined | null) => {
    const wanted = [...(files ?? [])].filter((f) => /^(image|audio)\//.test(f.type));
    if (!wanted.length) return;
    e.preventDefault();
    void (async () => {
      for (const [i, f] of wanted.entries()) {
        const name = f.name || `${i + 1}.${f.type.split('/')[1]}`;
        const shown = await host.keep(name, new Uint8Array(await f.arrayBuffer()));
        if (shown && !editor.isDestroyed) insert(shown);
      }
    })();
  };
  element.addEventListener('paste', (e) => keep(e, e.clipboardData?.files), { capture: true });
  element.addEventListener('dragover', (e) => e.preventDefault());
  element.addEventListener('drop', (e) => keep(e, e.dataTransfer?.files), { capture: true });
  // A link opens with Ctrl, as in other editors.
  element.addEventListener('click', (e) => {
    const to = (e.target as HTMLElement).closest('a')?.href;
    if (to && (e.ctrlKey || e.metaKey) && /^(https?|mailto|tel):/i.test(to)) window.open(to, '_blank', 'noopener');
  });
  editor.on('update', () => host.changed(text()));
  editor.on('transaction', state);
  state();
  return {
    /** What the text says before anything is written: a note reads a little differently once this writes it. */
    text,
    run: (what: string) => void acts[what]?.(),
    link,
    insert,
    readonly: (on: boolean) => editor.setEditable(!on, false),
    focus: () => void editor.commands.focus('end'),
    set: (to: string) => {
      try {
        patchEditor(editor, text(), to);
      } catch (e) {
        console.warn('Replacing the whole text', e);
        editor.commands.setContent(to, { contentType: 'markdown', emitUpdate: false });
      }
    },
    destroy: () => editor.destroy(),
  };
}
