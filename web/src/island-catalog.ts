// What the File Island offers for the files over it: three wheels, one per key. No DOM here.

export type Kind = 'image' | 'audio' | 'video' | 'pdf' | 'document' | 'table' | 'subtitle' | 'office' | 'archive' | 'folder' | 'other';
export type Wheel = 'convert' | 'tools' | 'actions';
export type Dropped = { name: string; dir: boolean; size: number };

export const extension = (name: string) => {
  const e = /\.([^.\\/]+)$/.exec(name)?.[1].toLowerCase() ?? '';
  if (/\.tar\.(gz|bz2|xz|zst)$/i.test(name)) return 'tar';
  return ({ jpeg: 'jpg', jfif: 'jpg', heif: 'heic', tif: 'tiff', markdown: 'md', htm: 'html', m4v: 'mp4', oga: 'ogg', aif: 'aiff', m2ts: 'ts', mts: 'ts', mpeg: 'mpg', log: 'txt', tgz: 'tar', tbz2: 'tar', txz: 'tar' } as Record<string, string>)[e] ?? e;
};
const kinds: Record<string, Kind> = {};
for (const [kind, list] of Object.entries({
  image: 'jpg png webp bmp gif avif svg ico heic tiff',
  audio: 'mp3 m4a aac wav flac ogg opus aiff wma amr',
  video: 'mp4 mov mkv webm avi wmv ts mpg 3gp flv',
  pdf: 'pdf',
  document: 'txt md html docx rtf epub',
  // Only LibreOffice reads these.
  office: 'doc odt odp ppt pptx xls ods',
  table: 'csv tsv json xlsx',
  subtitle: 'srt vtt',
  archive: 'zip rar 7z tar',
})) for (const e of list.split(' ')) kinds[e] = kind as Kind;

export const kindOf = (f: Dropped): Kind => (f.dir ? 'folder' : kinds[extension(f.name)] ?? 'other');

const image = ['jpg', 'png', 'webp', 'bmp', 'tiff', 'ico', 'pdf'];
const audio = ['mp3', 'm4a', 'wav', 'flac', 'ogg', 'opus', 'aiff', 'wma'];
const video = ['mp4', 'mov', 'mkv', 'webm', 'avi', 'wmv'];
const document = ['pdf', 'docx', 'md', 'html', 'txt'];
const table = ['pdf', 'xlsx', 'csv', 'tsv', 'json', 'html', 'md', 'docx'];
const targets: Record<Kind, string[]> = {
  image, audio, document, table,
  video: [...video, 'gif', 'mp3', 'm4a', 'wav', 'flac'],
  pdf: ['jpg', 'png', 'webp', ...document.filter((t) => t !== 'pdf')],
  office: ['pdf'],
  subtitle: ['srt', 'vtt', 'txt'],
  archive: [], folder: [], other: [],
};
type Tool = { id: string; one?: boolean; many?: boolean };
const tool = (id: string, when?: 'one' | 'many'): Tool => ({ id, one: when !== 'many', many: when !== 'one' });
const tools: Record<Kind, Tool[]> = {
  image: [tool('compress'), tool('resize'), tool('crop', 'one'), tool('redact', 'one'), tool('rotate'), tool('frame'), tool('gray'), tool('strip'), tool('ocr'), tool('collage', 'many')],
  pdf: [tool('merge', 'many'), tool('redact', 'one'), tool('split'), tool('organize', 'one'), tool('rotate'), tool('strip'), tool('ocr')],
  audio: [tool('compress'), tool('trim', 'one'), tool('bleep', 'one'), tool('join', 'many'), tool('normalize'), tool('speed'), tool('mono'), tool('split', 'one'), tool('strip')],
  video: [tool('compress'), tool('trim', 'one'), tool('crop', 'one'), tool('redact', 'one'), tool('bleep', 'one'), tool('join', 'many'), tool('resize'), tool('rotate'), tool('speed'), tool('mute'), tool('snapshot'), tool('split', 'one'), tool('strip')],
  archive: [tool('extract')],
  document: [], table: [], subtitle: [], office: [], folder: [], other: [],
};
/** Documents that are not text to look at. */
export const PACKED = ['docx', 'xlsx', 'rtf', 'epub'];
const WITH_OFFICE = 'docx rtf xlsx doc odt odp ppt pptx xls ods'.split(' ');
let printers = { page: true, office: false };
/** What makes PDFs here, asked once when the island opens. */
export const setPrinters = (p: typeof printers) => { printers = p; };
/** LibreOffice keeps a document's own look; the browser prints ours. */
export const byOffice = (name: string) => printers.office && WITH_OFFICE.includes(extension(name));
const prints = (f: Dropped) => byOffice(f.name) || (printers.page && kindOf(f) !== 'office');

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
    // A moving picture is a film as well.
    const list = kind === 'image' && from.every((e) => e === 'gif') ? ['mp4', 'webm', ...targets.image] : targets[kind];
    return list.filter((t) => (from.length > 1 || t !== from[0]) && (t !== 'pdf' || !['document', 'table', 'office'].includes(kind) || files.every(prints)));
  }
  if (wheel === 'tools') {
    if (all.length > 1) return all.every((k) => k === 'image' || k === 'pdf') ? ['merge', 'rotate', 'strip', 'ocr'] : [];
    return tools[kind].filter((t) => (files.length > 1 ? t.many : t.one)).map((t) => t.id);
  }
  const folders = all.includes('folder');
  return actions.filter((a) =>
    a === 'copy' ? files.length === 1 && ['image', 'document', 'table', 'subtitle'].includes(kind) && !PACKED.includes(extension(files[0].name))
    : a === 'open' ? files.every((f) => f.dir || ['txt', 'md', 'csv', 'tsv', 'json', 'html', 'srt', 'vtt'].includes(extension(f.name)))
    : a === 'path' || !folders);
}

/** What FFmpeg does; the rest is done in the page. */
export const byFfmpeg = (kind: Kind, wheel: Wheel, item: string) =>
  ((kind === 'audio' || kind === 'video') && wheel !== 'actions') || (kind === 'image' && wheel === 'convert' && (item === 'mp4' || item === 'webm'));

/** Shift 1, Alt 2, Ctrl or Command 4. Only the key pressed last arrives here. */
export const byKey = (key: number): Wheel | null => ({ 1: 'convert', 2: 'actions', 4: 'tools' } as const)[key] ?? null;

/** The item under a point of the 320 × 320 wheel, clockwise from the top; -1 on the hub or outside. */
export function sector(count: number, x: number, y: number, inner: number, outer: number): number {
  const distance = Math.hypot(x - 160, y - 160);
  if (!count || distance < inner || distance > outer) return -1;
  const clockwise = (Math.atan2(x - 160, 160 - y) * 180) / Math.PI + (count === 3 ? 90 : 0);
  return ((Math.round((clockwise * count) / 360) % count) + count) % count;
}
