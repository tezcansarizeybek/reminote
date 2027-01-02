// What the note editor here and the one of the client in Rust (rich.ts) share.
import { type Editor, Extension, InputRule } from '@tiptap/core';
import { Fragment, type Node } from '@tiptap/pm/model';
import { planPatch } from './editor-patch';

/** "[ ] " or "[x] " typed at the start of a bullet item turns the list into a checklist. */
export const BulletToTask = Extension.create({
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

const blocksOf = (doc: Node) => Array.from({ length: doc.childCount }, (_, i) => doc.child(i));
const isBlank = (node: Node) => node.type.name === 'paragraph' && !node.content.size;

/** Turns the text from `from` (what it says now) into `to`, touching only what differs: the caret and undo stay. */
export function patchEditor(editor: Editor, from: string, to: string) {
  const read = (markdown: string) => blocksOf(editor.schema.nodeFromJSON(editor.markdown!.parse(markdown)));
  const text = (blocks: Node[]) => blocks.map((b) => JSON.stringify(b.toJSON()));
  const { tr } = editor.state;
  const [was, will] = [read(from), read(to)];
  // Empty paragraphs at the ends (the one just started, say) are not in the text and keep their
  // place; blank lines inside the note are part of it, so changes to them are applied too.
  const doc = blocksOf(tr.doc).map((b) => ({ blank: isBlank(b), text: JSON.stringify(b.toJSON()) }));
  const changes = planPatch(doc, text(was), text(will)).reverse();
  // From the end, so that earlier positions still hold.
  for (const change of changes) {
    const blocks = blocksOf(tr.doc);
    blocks.splice(change.at, change.remove, ...will.slice(change.from, change.to));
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
