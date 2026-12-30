// The parts of the trash and of backups that need no browser: labels, ages, the backup file
// format and how an imported copy is merged with what is already here. Kept free of browser
// imports so the node tests can load it.

import { readableNoteMarkdown } from './note-markdown.ts';

export const TRASH_DAYS = 30;
const DAY = 86_400_000;

type Fields = Record<string, unknown>;

const text = (v: unknown) => (typeof v === 'string' ? v.trim() : '');
const firstLine = (v: unknown) => text(v).split('\n').map((l) => l.replace(/^[#>*\-\s[\]x]+/i, '').trim()).find(Boolean) ?? '';

/** A short name for a deleted record, whatever module it came from. */
export function trashLabel(doc: Fields): string {
  // Files are known by their path ("proje/app.json", or "proje/" for a folder).
  const path = text(doc.path);
  if (path) return path.slice(0, 120);
  for (const key of ['title', 'name', 'label', 'text', 'item', 'description', 'note']) {
    const v = text(doc[key]);
    if (v) return v.slice(0, 120);
  }
  const fromBody = firstLine(doc.content) || firstLine(doc.notes);
  if (fromBody) return fromBody.slice(0, 120);
  if (typeof doc.amount === 'number') return String(doc.amount);
  return '';
}

/** Whole days until a record deleted at `deletedAt` is purged (0 on its last day). */
export function daysLeft(deletedAt: string, now = Date.now()): number {
  const at = Date.parse(deletedAt);
  if (!Number.isFinite(at)) return 0;
  return Math.max(0, Math.ceil((at + TRASH_DAYS * DAY - now) / DAY) - 1);
}

export const isExpired = (deletedAt: string, now = Date.now()) => {
  const at = Date.parse(deletedAt);
  // An entry without a readable date is treated as old rather than kept forever.
  return !Number.isFinite(at) || now - at >= TRASH_DAYS * DAY;
};

// Backup files

export type Backup = { app: 'reminote'; version: 1; exported_at: string; collections: Record<string, Fields[]> };

/** A record as it goes into a backup: fields kept only on this device are dropped, its space kept as `space`. */
export function exportable(doc: Fields): Fields {
  const out: Fields = {};
  for (const [k, v] of Object.entries(doc)) if (!k.startsWith('_')) out[k] = v;
  out.space = typeof doc._space === 'string' && doc._space ? doc._space : null;
  return out;
}

export function makeBackup(collections: Record<string, Fields[]>, now = new Date()): Backup {
  return {
    app: 'reminote',
    version: 1,
    exported_at: now.toISOString(),
    collections: Object.fromEntries(Object.entries(collections).map(([name, docs]) => [name, docs.map(exportable)])),
  };
}

/**
 * Reads a backup file; throws on anything that is not one. Only `known` collections are kept,
 * and only records with a usable id.
 */
export function parseBackup(raw: string, known: readonly string[]): Backup {
  let data: unknown;
  try {
    data = JSON.parse(raw);
  } catch {
    throw new Error('not-json');
  }
  const b = data as Partial<Backup> | null;
  if (!b || typeof b !== 'object' || b.app !== 'reminote' || !b.collections || typeof b.collections !== 'object') {
    throw new Error('not-backup');
  }
  if (typeof b.version !== 'number' || b.version > 1) throw new Error('newer-version');
  const collections: Record<string, Fields[]> = {};
  for (const [name, docs] of Object.entries(b.collections)) {
    if (!known.includes(name) || !Array.isArray(docs)) continue;
    const valid = docs.filter((d): d is Fields =>
      !!d && typeof d === 'object' && typeof (d as Fields).id === 'string' && /^[A-Za-z0-9_-]{1,128}$/.test((d as Fields).id as string));
    if (valid.length) collections[name] = valid;
  }
  return { app: 'reminote', version: 1, exported_at: typeof b.exported_at === 'string' ? b.exported_at : '', collections };
}

/** Splits a backup record into its fields and the space it was in. */
export function importable(doc: Fields): { fields: Fields; space: string | null } {
  const { space, ...fields } = doc;
  for (const k of Object.keys(fields)) if (k.startsWith('_')) delete fields[k];
  return { fields, space: typeof space === 'string' && space ? space : null };
}

/** What to do with a backup record: add it, replace the copy here (only when the backup is newer), or skip it. */
export function mergeAction(existing: Fields | undefined, incoming: Fields): 'add' | 'replace' | 'skip' {
  if (!existing) return 'add';
  const mine = text(existing.updated_at);
  const theirs = text(incoming.updated_at);
  return theirs && (!mine || Date.parse(theirs) > Date.parse(mine)) ? 'replace' : 'skip';
}

// Notes as Markdown

export type MarkdownLabels = { untitled: string; folder: string; tags: string };

/** Every note in one Markdown file: a heading per note, then its folder, tags and text. */
export function notesMarkdown(notes: Fields[], labels: MarkdownLabels, folderOf: (note: Fields) => string | null): string {
  const sorted = [...notes].sort((a, b) => text(b.updated_at).localeCompare(text(a.updated_at)));
  const parts = sorted.map((n) => {
    const title = text(n.title) || firstLine(n.content) || labels.untitled;
    const lines = [`## ${n.kind === 'todo' ? (n.is_done === true ? '[x] ' : '[ ] ') : ''}${title.replace(/\n/g, ' ')}`, ''];
    const meta: string[] = [];
    const folder = folderOf(n);
    if (folder) meta.push(`**${labels.folder}:** ${folder}`);
    const tags = Array.isArray(n.tags) ? n.tags.map(String).filter(Boolean) : [];
    if (tags.length) meta.push(`**${labels.tags}:** ${tags.map((t) => `#${t}`).join(' ')}`);
    if (meta.length) lines.push(meta.join('  \n'), '');
    const body = readableNoteMarkdown(text(n.content));
    if (body) lines.push(body, '');
    return lines.join('\n');
  });
  return `${parts.join('\n---\n\n').trimEnd()}\n`;
}
