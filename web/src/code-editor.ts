// CodeMirror for the Files screen, loaded only there: syntax colours by file name or content, search
// and replace, multiple cursors, completion with snippets, problems (lint), and a notepad mode for
// plain text.
import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap } from '@codemirror/autocomplete';
import { defaultKeymap, history, historyKeymap, indentLess, indentMore, indentWithTab, redo, undo } from '@codemirror/commands';
import { bracketMatching, foldGutter, foldKeymap, getIndentUnit, HighlightStyle, indentOnInput, LanguageDescription, syntaxHighlighting } from '@codemirror/language';
import { languages } from '@codemirror/language-data';
import { forEachDiagnostic, lintGutter, lintKeymap, openLintPanel } from '@codemirror/lint';
import { gotoLine, highlightSelectionMatches, openSearchPanel, searchKeymap } from '@codemirror/search';
import { Compartment, EditorSelection, EditorState, Transaction, type Extension } from '@codemirror/state';
import {
  crosshairCursor, drawSelection, dropCursor, EditorView, highlightActiveLine, highlightActiveLineGutter, highlightSpecialChars,
  keymap, lineNumbers, rectangularSelection,
} from '@codemirror/view';
import { tags } from '@lezer/highlight';
import { openFileWords, snippetSource } from './completions';
import { t } from './i18n';
import { formatJson, isPlainName, sniffLanguage } from './languages';
import { problemsFor } from './lint';

const colours = HighlightStyle.define([
  { tag: [tags.keyword, tags.operatorKeyword, tags.modifier], color: 'var(--cm-keyword)' },
  { tag: [tags.string, tags.special(tags.string), tags.regexp], color: 'var(--cm-string)' },
  { tag: [tags.number, tags.bool, tags.null, tags.atom], color: 'var(--cm-number)' },
  { tag: [tags.comment, tags.lineComment, tags.blockComment], color: 'var(--cm-comment)', fontStyle: 'italic' },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: 'var(--cm-function)' },
  { tag: [tags.typeName, tags.className, tags.namespace], color: 'var(--cm-type)' },
  { tag: [tags.propertyName, tags.attributeName], color: 'var(--cm-property)' },
  { tag: [tags.tagName, tags.heading], color: 'var(--cm-tag)', fontWeight: '600' },
  { tag: tags.link, color: 'var(--cm-string)', textDecoration: 'underline' },
  { tag: tags.emphasis, fontStyle: 'italic' },
  { tag: tags.strong, fontWeight: '700' },
  { tag: tags.strikethrough, textDecoration: 'line-through' },
  { tag: [tags.meta, tags.processingInstruction], color: 'var(--cm-comment)' },
  { tag: tags.invalid, color: 'var(--danger, #e5484d)' },
]);

const theme = EditorView.theme({
  '&': { height: '100%', fontSize: 'var(--cm-font, 14px)', background: 'var(--cm-bg)', color: 'var(--text)' },
  '.cm-scroller': { fontFamily: 'ui-monospace, "Cascadia Code", Consolas, monospace', lineHeight: '1.55' },
  '.cm-gutters': { background: 'var(--cm-bg)', color: 'var(--muted)', border: 'none' },
  '.cm-activeLine, .cm-activeLineGutter': { background: 'var(--cm-line)' },
  '&.cm-focused .cm-cursor': { borderLeftColor: 'var(--brand)' },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': { background: 'var(--cm-selection) !important' },
  '.cm-panels': { background: 'var(--surface)', color: 'var(--text)' },
  '.cm-searchMatch': { background: 'var(--cm-match)', outline: '1px solid var(--brand)' },
  '.cm-tooltip': { background: 'var(--surface)', border: '1px solid var(--line)', borderRadius: '8px' },
  '.cm-tooltip-autocomplete > ul > li[aria-selected]': { background: 'color-mix(in srgb, var(--brand) 22%, transparent)', color: 'var(--text)' },
  '.cm-diagnostic-error': { borderLeftColor: 'var(--danger)' },
  '.cm-panel.cm-panel-lint ul': { maxHeight: '160px' },
  '.cm-panel.cm-panel-lint [aria-selected]': { background: 'color-mix(in srgb, var(--brand) 18%, transparent)' },
});

/** Pseudo language: text without colours, edited like a notepad. */
export const PLAIN = 'Plain text';
/** Every language the editor can colour, by display name. */
export const languageNames = () => [...new Set(languages.map((l) => l.name))].sort((a, b) => a.localeCompare(b));

/**
 * The language of a file: the user's choice, else by file name, else guessed from the text when the
 * name says nothing. `plain` is the notepad mode (word wrap, no line numbers, no lint).
 */
export function resolveLanguage(name: string, text: string, override?: string | null) {
  let desc: LanguageDescription | null = null;
  if (override === PLAIN) return { desc, label: PLAIN, plain: true };
  if (override) desc = LanguageDescription.matchLanguageName(languages, override, false);
  if (!desc && !override) {
    desc = LanguageDescription.matchFilename(languages, name.split('/').pop() ?? name);
    if (!desc && !/\.(txt|text|log|csv|tsv)$/i.test(name)) {
      const guess = sniffLanguage(text);
      if (guess) desc = LanguageDescription.matchLanguageName(languages, guess, false);
    }
  }
  const plain = !desc || desc.name === 'Markdown' || (!override && isPlainName(name));
  return { desc, label: desc?.name ?? PLAIN, plain };
}

export type Counts = { error: number; warning: number; info: number };
export type CodeEditor = {
  destroy(): void;
  state: unknown;
  setState(s: unknown): void;
  focus(): void;
  /** Swaps the whole text (a newer version from elsewhere); undo brings the old one back. */
  /** `remote`: written by somebody else, so it stays out of the undo history. */
  replaceText(text: string, remote?: boolean): void;
  /** Types `text` at the cursor; `caret` puts the cursor that many characters into it. */
  insert(text: string, caret?: number): void;
  undo(): void;
  redo(): void;
  indent(less?: boolean): void;
  /** Pretty-prints the file when its language has a formatter; false when it has none. */
  format(): boolean;
  openProblems(): void;
  find(): void;
  gotoLine(): void;
};

// Shared by every editor, so a state kept from an earlier editor can be reconfigured by the next one.
const languageSlot = new Compartment();
const modeSlot = new Compartment();
const lintSlot = new Compartment();
const hooksSlot = new Compartment();

const phrases = () => EditorState.phrases.of({
  'Go to line': t('files.satira_git'),
  go: t('files.git'),
  Diagnostics: t('files.sorunlar'),
  'No diagnostics': t('files.sorun_yok'),
});

export function createCodeEditor(host: HTMLElement, opts: {
  name: string; text: string; state: unknown | null; language?: string | null; readOnly?: boolean;
  onChange(text: string): void; onCursor(line: number, col: number): void; onFocus(): void;
  onLanguage?(label: string, plain: boolean): void;
  onProblems?(counts: Counts): void;
  /** Text of the other open files, for word suggestions. */
  words?: () => { key: string; text: string }[];
}): CodeEditor {
  const resolved = resolveLanguage(opts.name, opts.text, opts.language);
  let last = '';
  const counts = (state: EditorState) => {
    const c: Counts = { error: 0, warning: 0, info: 0 };
    forEachDiagnostic(state, (d) => { if (d.severity === 'error') c.error++; else if (d.severity === 'warning') c.warning++; else c.info++; });
    return c;
  };
  const report = (state: EditorState) => {
    if (!opts.onProblems) return;
    const c = counts(state);
    const key = `${c.error}/${c.warning}/${c.info}`;
    if (key !== last) { last = key; opts.onProblems(c); }
  };
  const hooks = [
    EditorState.readOnly.of(!!opts.readOnly), EditorView.editable.of(!opts.readOnly),
    EditorView.updateListener.of((u) => {
      if (u.docChanged) opts.onChange(u.state.doc.toString());
      if (u.selectionSet || u.docChanged) {
        const head = u.state.selection.main.head;
        const line = u.state.doc.lineAt(head);
        opts.onCursor(line.number, head - line.from + 1);
      }
      if (u.focusChanged && u.view.hasFocus) opts.onFocus();
      if (u.transactions.length) report(u.state);
    }),
    EditorState.languageData.of(() => [{ autocomplete: openFileWords(opts.words ?? (() => [])) }]),
  ];
  const mode = (plain: boolean, label: string): Extension => {
    const snippets = snippetSource(label);
    return [
      plain ? EditorView.lineWrapping : [lineNumbers(), highlightActiveLineGutter(), foldGutter()],
      // Phones bring their own word suggestions; popping ours over prose would fight them.
      autocompletion({ activateOnTyping: !plain, icons: false }),
      snippets ? EditorState.languageData.of(() => [{ autocomplete: snippets }]) : [],
      EditorView.contentAttributes.of(plain ? { spellcheck: 'true', autocorrect: 'on', autocapitalize: 'sentences' } : { spellcheck: 'false', autocorrect: 'off', autocapitalize: 'off' }),
    ];
  };
  const extensions = [
    highlightSpecialChars(), history(), drawSelection(), dropCursor(),
    EditorState.allowMultipleSelections.of(true), indentOnInput(), syntaxHighlighting(colours), bracketMatching(), closeBrackets(),
    rectangularSelection(), crosshairCursor(), highlightActiveLine(), highlightSelectionMatches(),
    keymap.of([
      { key: 'Shift-Alt-f', run: (v) => format(v) },
      { key: 'Mod-g', run: gotoLine },
      ...closeBracketsKeymap, ...defaultKeymap, ...searchKeymap, ...historyKeymap, ...foldKeymap, ...completionKeymap, ...lintKeymap, indentWithTab,
    ]),
    theme, phrases(),
    languageSlot.of([]), modeSlot.of(mode(resolved.plain, resolved.label)), lintSlot.of([]), hooksSlot.of(hooks),
  ];
  const fresh = () => EditorState.create({ doc: opts.text, extensions });
  // A kept state is reused (cursor, undo history) only if it still holds the same text.
  const kept = opts.state as EditorState | null;
  const view = new EditorView({ state: kept && kept.doc.toString() === opts.text ? kept : fresh(), parent: host });
  // A kept state still carries the hooks and mode of the editor it came from.
  view.dispatch({ effects: [hooksSlot.reconfigure(hooks), modeSlot.reconfigure(mode(resolved.plain, resolved.label))] });
  let label = resolved.label;
  opts.onLanguage?.(label, resolved.plain);
  if (resolved.desc) {
    const desc = resolved.desc;
    void desc.load().then((support) => {
      if (destroyed) return;
      view.dispatch({ effects: [languageSlot.reconfigure(support), lintSlot.reconfigure(resolved.plain ? [] : [problemsFor(desc.name, opts.name), lintGutter()])] });
    }).catch(() => {});
  } else view.dispatch({ effects: [languageSlot.reconfigure([]), lintSlot.reconfigure([])] });

  const format = (v: EditorView) => {
    if (label !== 'JSON') return false;
    const pretty = formatJson(v.state.doc.toString(), getIndentUnit(v.state) === 4 ? 4 : 2);
    if (pretty === null || pretty === v.state.doc.toString()) return pretty !== null;
    v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: pretty }, selection: EditorSelection.cursor(Math.min(v.state.selection.main.head, pretty.length)) });
    return true;
  };

  let destroyed = false;
  const head = view.state.selection.main.head;
  const line = view.state.doc.lineAt(head);
  opts.onCursor(line.number, head - line.from + 1);
  report(view.state);
  return {
    destroy: () => { destroyed = true; view.destroy(); },
    get state() { return view.state; },
    setState: (s) => view.setState(s as EditorState),
    focus: () => view.focus(),
    replaceText: (text, remote) => {
      // Only what differs is replaced, so the cursor stays where it was while others write elsewhere.
      const was = view.state.doc.toString();
      const most = Math.min(was.length, text.length);
      let from = 0;
      while (from < most && was[from] === text[from]) from++;
      let tail = 0;
      while (tail < most - from && was[was.length - 1 - tail] === text[text.length - 1 - tail]) tail++;
      if (from === was.length && from === text.length) return;
      view.dispatch({
        changes: { from, to: was.length - tail, insert: text.slice(from, text.length - tail) },
        // Undo takes back one's own typing, not what somebody else wrote.
        annotations: remote ? Transaction.addToHistory.of(false) : [],
      });
    },
    insert: (text, caret = text.length) => {
      view.dispatch(view.state.changeByRange((r) => ({
        changes: { from: r.from, to: r.to, insert: text },
        range: EditorSelection.cursor(r.from + caret),
      })));
      view.focus();
    },
    undo: () => { undo(view); view.focus(); },
    redo: () => { redo(view); view.focus(); },
    indent: (less) => { (less ? indentLess : indentMore)(view); view.focus(); },
    format: () => format(view),
    openProblems: () => { openLintPanel(view); },
    find: () => { openSearchPanel(view); },
    gotoLine: () => { gotoLine(view); },
  };
}
