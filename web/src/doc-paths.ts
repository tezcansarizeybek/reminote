// Paths of cloud files ('docs' records). A record holds its whole path, "folder/sub/name.ext"; folders
// exist because files are in them. An empty folder is kept by a marker record whose path ends in "/"
// ("folder/sub/"), so creating a folder is writing that marker and deleting one removes every record
// under its prefix, marker included.

export type PathRecord = { id: string; path: string };
export type FileNode = { id: string; name: string; path: string };
export type FolderNode = { name: string; path: string; folders: FolderNode[]; files: FileNode[]; marker?: string };

/** Slashes, "." and empty segments tidied; "" for the root. ".." is not allowed and dropped. */
export function normalizePath(path: string): string {
  const folder = /[\\/]\s*$/.test(path);
  const parts = path.replace(/\\/g, '/').split('/').map((s) => s.trim()).filter((s) => s && s !== '.' && s !== '..');
  return parts.join('/') + (folder && parts.length ? '/' : '');
}

export const isFolderMarker = (path: string) => path.endsWith('/');
export const baseName = (path: string) => path.replace(/\/$/, '').split('/').pop() ?? '';
/** The folder a path is in: "" for the root. */
export const parentOf = (path: string) => { const p = path.replace(/\/$/, ''); const i = p.lastIndexOf('/'); return i < 0 ? '' : p.slice(0, i); };
export const joinPath = (folder: string, name: string) => (folder ? `${folder.replace(/\/$/, '')}/${name}` : name);

/** Why a file or folder name cannot be used, or null when it can. */
export function badName(name: string): 'empty' | 'chars' | 'long' | null {
  const n = name.trim();
  if (!n || n === '.' || n === '..') return 'empty';
  if (/[\\/\u0000-\u001f]/.test(n)) return 'chars';
  if (n.length > 200) return 'long';
  return null;
}

/** True when `path` is `folder` itself or anything inside it ("" holds everything). */
export const isWithin = (path: string, folder: string) => !folder || path === folder || path === `${folder}/` || path.startsWith(`${folder}/`);

/** `path` with its `from` folder prefix swapped for `to` (moving or renaming a folder). */
export function rebase(path: string, from: string, to: string): string {
  if (!from) return joinPath(to, path);
  if (path === from || path === `${from}/`) return to + path.slice(from.length);
  return isWithin(path, from) ? joinPath(to, path.slice(from.length + 1)) : path;
}

/** `name`, or "name (2).ext", "name (3).ext"… whichever is not in `taken`. */
export function uniqueName(name: string, taken: Set<string>): string {
  if (!taken.has(name)) return name;
  const dot = name.lastIndexOf('.');
  const [stem, ext] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
  const plain = stem.replace(/ \(\d+\)$/, '');
  for (let n = 2; ; n++) {
    const candidate = `${plain} (${n})${ext}`;
    if (!taken.has(candidate)) return candidate;
  }
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/** The folder tree of a set of records: folders first, then files, both in natural order. */
export function buildTree(records: PathRecord[]): FolderNode {
  const root: FolderNode = { name: '', path: '', folders: [], files: [] };
  const index = new Map<string, FolderNode>([['', root]]);
  const folder = (path: string): FolderNode => {
    const found = index.get(path);
    if (found) return found;
    const node: FolderNode = { name: baseName(path), path, folders: [], files: [] };
    index.set(path, node);
    folder(parentOf(path)).folders.push(node);
    return node;
  };
  for (const r of records) {
    const path = normalizePath(r.path);
    if (!path) continue;
    if (isFolderMarker(path)) { folder(path.slice(0, -1)).marker = r.id; continue; }
    folder(parentOf(path)).files.push({ id: r.id, name: baseName(path), path });
  }
  const sort = (n: FolderNode) => {
    n.folders.sort((a, b) => collator.compare(a.name, b.name));
    n.files.sort((a, b) => collator.compare(a.name, b.name));
    n.folders.forEach(sort);
  };
  sort(root);
  return root;
}

/** Every folder path in a tree, "" (the root) first. */
export function folderPaths(node: FolderNode): string[] {
  return [node.path, ...node.folders.flatMap(folderPaths)];
}

/** Names directly inside `folder`, files and folders alike. */
export function namesIn(records: PathRecord[], folder: string): Set<string> {
  const out = new Set<string>();
  for (const r of records) {
    const p = normalizePath(r.path);
    if (!p || !isWithin(p, folder) || p === `${folder}/`) continue;
    const rest = folder ? p.slice(folder.length + 1) : p;
    if (rest) out.add(rest.split('/')[0]);
  }
  return out;
}
