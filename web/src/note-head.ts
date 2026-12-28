import { attachmentIds } from './note-merge.ts';
import type { NoteDoc } from './sync';

export const PREVIEW_LENGTH = 4096;
export const previewText = (content: string) => content.slice(0, PREVIEW_LENGTH).replace(/[\uD800-\uDBFF]$/, '');

// Only listing fields are duplicated in the separately sealed index. Never copy
// unknown fields here: older clients also stored media and transcripts inline.
export function noteHead(n: NoteDoc) {
  const { title, kind, is_done, is_pinned, due_at, tags, has_audio, created_at, updated_at,
    folder, position, color, repeat, remind, source, all_day, occasion } = n;
  return { title, kind, is_done, is_pinned, due_at, tags, has_audio, created_at, updated_at,
    folder, position, color, repeat, remind, source, all_day, occasion,
    attachments: attachmentIds(n.content), _hasBody: !!n.content, _hasPreview: n.content.length > PREVIEW_LENGTH,
    _lines: Math.min(12, Math.ceil(n.content.length / 48)),
    _firstLine: title.trim() ? '' : n.content.trimStart().split('\n', 1)[0].slice(0, 160) };
}
