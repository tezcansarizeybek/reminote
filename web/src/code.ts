// The Files screen's editor for the client in Rust when it runs in a browser (rust/app/src/code/browser.rs): the same
// as in files.ts, without what lies around it. Built by rust/app/web/build.sh into code/main.js.
import { createCodeEditor, type CodeEditor, type Counts } from './code-editor';
import { initializeLocale } from './i18n';

type Host = {
  changed: (text: string) => void;
  /** The language, where the cursor is, and how many errors and warnings there are. */
  state: (language: string, line: number, column: number, errors: number, warnings: number) => void;
};

export async function mount(element: HTMLElement, name: string, text: string, language: string, readOnly: boolean, host: Host) {
  await initializeLocale(language);
  let label = '', at = [1, 1], found: Counts = { error: 0, warning: 0, info: 0 };
  const tell = () => host.state(label, at[0], at[1], found.error, found.warning);
  // What the last key wrote is not told back to who wrote it.
  let quiet = false;
  const editor: CodeEditor = createCodeEditor(element, {
    name, text, state: null, readOnly,
    onChange: (now) => { if (!quiet) host.changed(now); },
    onCursor: (line, column) => { at = [line, column]; tell(); },
    onFocus: () => {},
    onLanguage: (now) => { label = now; tell(); },
    onProblems: (now) => { found = now; tell(); },
  });
  const acts: Record<string, () => void> = {
    undo: editor.undo, redo: editor.redo, indent: () => editor.indent(), outdent: () => editor.indent(true),
    format: () => void editor.format(), problems: editor.openProblems, find: editor.find,
  };
  return {
    run: (what: string) => acts[what]?.(),
    set: (to: string) => {
      quiet = true;
      try { editor.replaceText(to, true); } finally { quiet = false; }
    },
    destroy: () => editor.destroy(),
  };
}
