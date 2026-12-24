// Problems shown in the Files editor: syntax errors from the parser of any language that has one,
// strict JSON, a few cheap JavaScript, CSS and HTML checks, and whitespace hints.
//
// A full JavaScript linter (ESLint in the browser) was left out on purpose: it adds megabytes to the
// download and is slow on phones, while most mistakes in a quick edit are syntax errors.
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { linter, type Diagnostic } from '@codemirror/lint';
import type { EditorState, Extension, Text } from '@codemirror/state';
import type { SyntaxNode } from '@lezer/common';
import { t } from './i18n';
import { jsonErrorOffset, mixedIndentation, trailingWhitespace } from './languages';

const MAX = 200;

/** JSON files that by convention allow comments and trailing commas. */
const jsonWithComments = (name: string) => /(^|\/)(tsconfig[\w.-]*|jsconfig[\w.-]*|\.eslintrc|devcontainer|settings|launch|tasks|extensions|keybindings)\.json$|\.jsonc$|\.json5$/i.test(name);

const slice = (doc: Text, from: number, to: number) => doc.sliceString(from, Math.min(to, from + 40));

/** Error nodes the parser left in a finished tree; null while parsing is still going on. */
function syntaxErrors(state: EditorState): Diagnostic[] | null {
  const tree = ensureSyntaxTree(state, state.doc.length, 150);
  if (!tree) return null;
  const out: Diagnostic[] = [];
  const lines = new Set<number>();
  const len = state.doc.length;
  tree.iterate({
    enter: (n) => {
      if (out.length >= MAX) return false;
      if (!n.type.isError) return;
      let from = n.from;
      let to = n.to;
      const line = state.doc.lineAt(from).number;
      // One report per line: a single slip often leaves a run of error nodes behind it.
      if (lines.has(line)) return;
      lines.add(line);
      if (from === to) { if (to < len) to++; else if (from > 0) from--; }
      const text = n.from === n.to ? '' : slice(state.doc, n.from, n.to).trim();
      out.push({ from, to, severity: 'error', source: 'syntax', message: text ? t('files.beklenmeyen', { p0: text }) : t('files.eksik_ifade') });
    },
  });
  return out;
}

function jsonProblems(state: EditorState, name: string): Diagnostic[] {
  const text = state.doc.toString();
  const out: Diagnostic[] = [];
  if (!jsonWithComments(name) && text.trim()) {
    try {
      JSON.parse(text);
    } catch (e) {
      const at = jsonErrorOffset(text, (e as Error).message);
      const from = Math.max(0, Math.min(at, text.length - 1));
      out.push({ from, to: Math.min(from + 1, text.length), severity: 'error', source: 'json', message: (e as Error).message.replace(/^JSON\.parse: /, '') });
    }
  }
  // Duplicate keys parse fine but the first value is silently lost.
  const tree = syntaxTree(state);
  tree.iterate({
    enter: (n) => {
      if (n.name !== 'Object' || out.length >= MAX) return;
      const seen = new Set<string>();
      for (let p = n.node.firstChild; p; p = p.nextSibling) {
        if (p.name !== 'Property') continue;
        const key = p.getChild('PropertyName');
        if (!key) continue;
        const k = state.doc.sliceString(key.from, key.to);
        if (seen.has(k)) out.push({ from: key.from, to: key.to, severity: 'warning', source: 'json', message: t('files.yinelenen_anahtar', { p0: k.replace(/^"|"$/g, '') }) });
        seen.add(k);
      }
    },
  });
  return out;
}

function scriptProblems(state: EditorState): Diagnostic[] {
  const out: Diagnostic[] = [];
  syntaxTree(state).iterate({
    enter: (n) => {
      if (out.length >= MAX) return false;
      if (n.name === 'DebuggerStatement') {
        out.push({ from: n.from, to: n.to, severity: 'warning', source: 'js', message: t('files.debugger_kaldi') });
      } else if (n.name === 'CompareOp') {
        const op = state.doc.sliceString(n.from, n.to);
        if (op !== '==' && op !== '!=') return;
        // "x == null" is the usual way to test for both null and undefined.
        const side = (s: SyntaxNode | null) => (s ? state.doc.sliceString(s.from, s.to) : '');
        const near = [side(n.node.prevSibling), side(n.node.nextSibling)];
        if (near.includes('null') || near.includes('undefined')) return;
        out.push({ from: n.from, to: n.to, severity: 'info', source: 'js', message: t('files.gevsek_esitlik', { p0: op, p1: `${op}=` }) });
      }
    },
  });
  return out;
}

const cssKnown = new Map<string, boolean>();
function cssProblems(state: EditorState): Diagnostic[] {
  if (typeof CSS === 'undefined' || !CSS.supports) return [];
  const out: Diagnostic[] = [];
  syntaxTree(state).iterate({
    enter: (n) => {
      if (n.name !== 'PropertyName' || out.length >= MAX) return;
      const prop = state.doc.sliceString(n.from, n.to).trim().toLowerCase();
      // Custom properties, vendor prefixes and preprocessor interpolation are not ours to judge.
      if (!prop || prop.startsWith('-') || /[$@#{}]/.test(prop)) return;
      let ok = cssKnown.get(prop);
      if (ok === undefined) cssKnown.set(prop, (ok = CSS.supports(prop, 'inherit')));
      if (!ok) out.push({ from: n.from, to: n.to, severity: 'warning', source: 'css', message: t('files.bilinmeyen_css_ozelligi', { p0: prop }) });
    },
  });
  return out;
}

const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr', '!doctype']);
// Elements whose end tag HTML lets you leave out.
const OPTIONAL_END = new Set(['p', 'li', 'dt', 'dd', 'option', 'optgroup', 'tr', 'td', 'th', 'thead', 'tbody', 'tfoot', 'colgroup', 'caption', 'rt', 'rp', 'html', 'head', 'body']);

function markupProblems(state: EditorState, html: boolean): Diagnostic[] {
  const out: Diagnostic[] = [];
  syntaxTree(state).iterate({
    enter: (n) => {
      if (out.length >= MAX) return false;
      if (n.name === 'MismatchedCloseTag') {
        out.push({ from: n.from, to: n.to, severity: 'error', source: 'markup', message: t('files.eslesmeyen_kapanis', { p0: slice(state.doc, n.from, n.to) }) });
      } else if (n.name === 'Element') {
        const open = n.node.firstChild;
        if (!open || open.name !== 'OpenTag') return;
        const tag = open.getChild('TagName');
        const name = tag ? state.doc.sliceString(tag.from, tag.to) : '';
        if (!name || (html && (VOID.has(name.toLowerCase()) || OPTIONAL_END.has(name.toLowerCase())))) return;
        const last = n.node.lastChild;
        const closed = last && last !== open && (last.name === 'CloseTag' || last.name === 'SelfClosingTag') && last.to > last.from;
        if (!closed) out.push({ from: open.from, to: open.to, severity: html ? 'warning' : 'error', source: 'markup', message: t('files.kapatilmamis_etiket', { p0: name }) });
      }
    },
  });
  return out;
}

function whitespaceHints(state: EditorState, keepTrailing: boolean): Diagnostic[] {
  const text = state.doc.toString();
  const out: Diagnostic[] = [];
  if (!keepTrailing) {
    for (const [i, col] of trailingWhitespace(text, 100)) {
      const line = state.doc.line(i + 1);
      out.push({ from: line.from + col, to: line.to, severity: 'info', source: 'whitespace', message: t('files.satir_sonu_bosluk') });
    }
  }
  for (const i of mixedIndentation(text, 100)) {
    const line = state.doc.line(i + 1);
    const indent = /^[ \t]*/.exec(line.text)![0].length;
    out.push({ from: line.from, to: line.from + indent, severity: 'info', source: 'whitespace', message: t('files.karisik_girinti') });
  }
  return out;
}

/** Every problem in a file of language `lang` (a language-data name) called `name`; null while still parsing. */
export function findProblems(state: EditorState, lang: string, name: string): Diagnostic[] | null {
  const json = lang === 'JSON';
  const html = ['HTML', 'Vue', 'Angular Template', 'PHP'].includes(lang);
  let found: Diagnostic[];
  if (json) found = jsonProblems(state, name);
  else {
    const syntax = syntaxErrors(state);
    if (!syntax) return null;
    found = syntax;
    if (['JavaScript', 'TypeScript', 'JSX', 'TSX'].includes(lang)) found.push(...scriptProblems(state));
    if (['CSS', 'SCSS', 'LESS'].includes(lang)) found.push(...cssProblems(state));
    if (html || lang === 'XML') found.push(...markupProblems(state, html));
  }
  // Markdown and YAML use trailing spaces on purpose (line breaks, block scalars).
  if (!(json && jsonWithComments(name))) found.push(...whitespaceHints(state, ['Markdown', 'YAML'].includes(lang)));
  return found.slice(0, MAX * 2);
}

/** The lint extension for a file of language `lang` called `name`. */
export function problemsFor(lang: string, name: string): Extension {
  return linter((view) => findProblems(view.state, lang, name) ?? [], {
    delay: 600,
    // Run again when the parser gets further, so errors show once a long file is fully parsed.
    needsRefresh: (u) => syntaxTree(u.startState) !== syntaxTree(u.state),
  });
}
