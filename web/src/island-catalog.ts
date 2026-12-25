// What the File Island offers for the files over it: three wheels, one per key. No DOM here.

export type Kind = 'image' | 'audio' | 'video' | 'pdf' | 'document' | 'table' | 'subtitle' | 'archive' | 'folder' | 'other';
export type Wheel = 'convert' | 'tools' | 'actions';
export type Dropped = { name: string; dir: boolean; size: number };

export const extension = (name: string) => {
  const e = /\.([^.\\/]+)$/.exec(name)?.[1].toLowerCase() ?? '';
  return ({ jpeg: 'jpg', jfif: 'jpg', heif: 'heic', markdown: 'md', htm: 'html', m4v: 'mp4', oga: 'ogg', opus: 'ogg', log: 'txt' } as Record<string, string>)[e] ?? e;
};
const kinds: Record<string, Kind> = {};
for (const [kind, list] of Object.entries({
  image: 'jpg png webp bmp gif avif svg ico heic',
  audio: 'mp3 m4a aac wav flac ogg',
  video: 'mp4 mov mkv webm ts',
  pdf: 'pdf',
  document: 'txt md html docx',
  table: 'csv tsv json xlsx',
  subtitle: 'srt vtt',
  archive: 'zip',
})) for (const e of list.split(' ')) kinds[e] = kind as Kind;

export const kindOf = (f: Dropped): Kind => (f.dir ? 'folder' : kinds[extension(f.name)] ?? 'other');

const image = ['jpg', 'png', 'webp', 'bmp', 'tiff', 'ico', 'pdf'];
const audio = ['mp3', 'm4a', 'wav', 'flac', 'ogg'];
const document = ['txt', 'md', 'html', 'docx'];
const table = ['xlsx', 'csv', 'tsv', 'json', 'html', 'md'];
const targets: Record<Kind, string[]> = {
  image, audio, document, table,
  video: ['mp4', 'mov', 'mkv', 'webm', 'gif', 'mp3', 'm4a', 'wav'],
  pdf: ['jpg', 'png', 'webp', ...document],
  subtitle: ['srt', 'vtt', 'txt'],
  archive: [], folder: [], other: [],
};
type Tool = { id: string; one?: boolean; many?: boolean };
const tool = (id: string, when?: 'one' | 'many'): Tool => ({ id, one: when !== 'many', many: when !== 'one' });
const tools: Record<Kind, Tool[]> = {
  image: [tool('compress'), tool('resize'), tool('crop', 'one'), tool('redact', 'one'), tool('rotate'), tool('frame'), tool('gray'), tool('strip'), tool('ocr'), tool('collage', 'many')],
  pdf: [tool('merge', 'many'), tool('split'), tool('organize', 'one'), tool('rotate'), tool('strip'), tool('ocr')],
  audio: [tool('compress'), tool('trim', 'one'), tool('normalize'), tool('mono'), tool('strip')],
  video: [tool('compress'), tool('resize'), tool('trim', 'one'), tool('mute'), tool('rotate'), tool('snapshot'), tool('strip')],
  archive: [tool('extract')],
  document: [], table: [], subtitle: [], folder: [], other: [],
};
const actions = ['note', 'todo', 'copy', 'zip', 'path', 'hash', 'open'];

/** The kind all files share, or 'other' for a mix. */
export function common(files: Dropped[]): Kind {
  const list = [...new Set(files.map(kindOf))];
  return list.length === 1 ? list[0] : 'other';
}

export function items(wheel: Wheel, files: Dropped[]): string[] {
  if (!files.length) return [];
  const all = [...new Set(files.map(kindOf))];
  const kind = common(files);
  if (wheel === 'convert') {
    // Pictures and PDFs together still make one PDF.
    if (all.length > 1) return all.every((k) => k === 'image' || k === 'pdf') ? ['pdf'] : [];
    const from = [...new Set(files.map((f) => extension(f.name)))];
    return targets[kind].filter((t) => from.length > 1 || t !== from[0]);
  }
  if (wheel === 'tools') {
    if (all.length > 1) return all.every((k) => k === 'image' || k === 'pdf') ? ['merge', 'rotate', 'strip', 'ocr'] : [];
    return tools[kind].filter((t) => (files.length > 1 ? t.many : t.one)).map((t) => t.id);
  }
  const folders = all.includes('folder');
  return actions.filter((a) =>
    a === 'copy' ? files.length === 1 && ['image', 'document', 'table', 'subtitle'].includes(kind) && extension(files[0].name) !== 'docx' && extension(files[0].name) !== 'xlsx'
    : a === 'open' ? files.every((f) => f.dir || ['txt', 'md', 'csv', 'tsv', 'json', 'html', 'srt', 'vtt'].includes(extension(f.name)))
    : a === 'path' || !folders);
}

/** Shift 1, Alt 2, Ctrl or Command 4. Two keys open the wheel with one of its items chosen already. */
export function byMask(mask: number): { wheel: Wheel; item?: string } | null {
  return ([null, { wheel: 'convert' }, { wheel: 'actions' }, { wheel: 'tools', item: 'compress' }, { wheel: 'tools' },
    { wheel: 'tools', item: 'ocr' }, { wheel: 'actions', item: 'note' }, null] as const)[mask] ?? null;
}

/** The item under a point of the 320 × 320 wheel, clockwise from the top; -1 on the hub or outside. */
export function sector(count: number, x: number, y: number, inner: number, outer: number): number {
  const distance = Math.hypot(x - 160, y - 160);
  if (!count || distance < inner || distance > outer) return -1;
  const clockwise = (Math.atan2(x - 160, 160 - y) * 180) / Math.PI + (count === 3 ? 90 : 0);
  return ((Math.round((clockwise * count) / 360) % count) + count) % count;
}
