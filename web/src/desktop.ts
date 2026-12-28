import './tauri';
import type { Job } from './island-media-tools';
// The desktop app (Electron or Tauri) adds window.reminoteDesktop; on the web and the phone it is missing.

export type FileEntry = { name: string; path: string; dir: boolean };
export type FileRead = { text?: string; bom?: boolean; eol?: '\n' | '\r\n'; encoding?: string; mtime?: number; size?: number; binary?: boolean; tooBig?: boolean };

/** Where the widgets on the desktop stand, in cells of each screen's grid (rust/desktop/src/arrangement.rs). */
export type Arrangement = {
  screens: [columns: number, rows: number][];
  widgets: { id: string; screen: number; cells: [x: number, y: number, width: number, height: number]; pinned: boolean }[];
};

export type Desktop = {
  kind: 'main' | 'quick' | 'today' | 'island' | 'widget';
  /** Which widget this window shows, in a widget's own window. */
  widget?: string;
  /** Widgets in windows of their own behind the other programs (missing before 2.8). */
  widgets?: {
    list(): Promise<string[]>;
    set(id: string, open: boolean, size: [width: number, height: number]): Promise<string[]>;
    onChanged(cb: (list: string[]) => void): () => void;
    /** What is on the desktop now, null with nothing there; and how to bring a saved one back (missing before 2.9). */
    arrangement?(): Promise<Arrangement | null>;
    arrange?(to: Arrangement): Promise<string[]>;
    /** Whether they keep to the grid; `on` switches that. */
    grid?(on?: boolean): Promise<boolean>;
  };
  show(hash?: string): Promise<void>;
  stats?(): Promise<{ cpu: number; available: number; total: number; diskFree: number; disk: number }>;
  screenImage?(): Promise<string>;
  clips?(action: 'start' | 'read' | 'stop'): Promise<string[] | null>;
  quick(): Promise<void>;
  today(open?: boolean): Promise<void>;
  hide(): Promise<void>;
  /** Keeps the window above the others; a widget's window in its place instead. */
  pin(pinned: boolean): Promise<void>;
  pinned(): Promise<boolean>;
  keys(): Promise<{ quick: string; today: string }>;
  version(): Promise<string>;
  /** Node's process.platform: win32, darwin or linux (missing before 2.1). */
  platform?: string;
  openExternal(url: string): Promise<void>;
  /** The focus timer's countdown for the tray, or null when it is idle (missing in older desktop builds). */
  setFocusStatus?(text: string | null): Promise<void>;
  onQuick(cb: () => void): () => void;
  /** Only in the window that opens over files dragged outside the app: the shortcut held, as bits (0: none). */
  island?: {
    keys(): Promise<number>;
    onKeys(cb: (keys: number) => void): void;
    onDrag(cb: (drag: { files?: { name: string; dir: boolean; size: number }[]; at?: [number, number]; drop?: true; leave?: true }) => void): void;
    onClosed(cb: () => void): void;
    tell(op: 'take' | 'card' | 'tools' | 'done' | 'close' | 'reveal' | 'undo' | 'stop' | 'paths' | 'text' | 'files', text?: string): Promise<void>;
    /** The contents of dropped file `n`. */
    read(n: number): Promise<ArrayBuffer>;
    /** Saves a result next to dropped file `n` and returns its path. */
    save(n: number, name: string, contents: Blob): Promise<string>;
    copyPicture(image: ImageData): Promise<void>;
    /** Whether FFmpeg is there; if not, how many MB `install` fetches (null: only the user can install it). */
    setup(install: boolean): Promise<{ ready: boolean; megabytes: number | null }>;
    /** Works on dropped file `n` on the disk; returns what was made. */
    media(n: number, job: Job, suffix: string): Promise<string[]>;
    look(n: number, what: 'info' | 'preview' | 'frame' | 'picture', at?: number): Promise<ArrayBuffer>;
    /** Unpacks archive `n` into a new folder. */
    unpack(n: number): Promise<string>;
    /** What can make a PDF of a document: a browser for our own page, LibreOffice for the file itself. */
    printers(): Promise<{ page: boolean; office: boolean }>;
    print(html: string): Promise<ArrayBuffer>;
    office(n: number): Promise<ArrayBuffer>;
    onProgress(cb: (n: number) => void): void;
  };
  pendingFiles(): Promise<string[]>;
  onOpenFiles(cb: (list: string[]) => void): () => void;
  files: {
    roots(): Promise<{ name: string; path: string }[]>;
    openFolder(): Promise<{ name: string; path: string } | null>;
    openFiles(): Promise<string[]>;
    saveBinary?(suggested: string, data: Blob): Promise<string | null>;
    saveAs(suggested: string, text: string): Promise<string | null>;
    closeFolder(root: string): Promise<void>;
    list(dir: string): Promise<FileEntry[]>;
    all(): Promise<string[]>;
    read(file: string): Promise<FileRead>;
    write(file: string, text: string, opts?: { bom?: boolean; eol?: string; encoding?: string }): Promise<number>;
    create(dir: string, name: string, folder: boolean): Promise<string>;
    rename(from: string, name: string): Promise<string>;
    trash(file: string): Promise<void>;
    reveal(file: string): Promise<void>;
    watch(): Promise<void>;
    onChanged(cb: (list: string[]) => void): () => void;
    grantDropped(file: File): Promise<string | null>;
  };
};

export const desktop = (globalThis as { reminoteDesktop?: Desktop }).reminoteDesktop ?? null;
export const isDesktop = () => !!desktop;
/** Which window of the desktop app this page is: the main one, quick add, or Today. */
export const desktopWindow = () => desktop?.kind ?? null;

if (desktop) document.documentElement.classList.add('desktop', `desktop-${desktop.kind}`);
