import './tauri';
import type { Job } from './island-media-tools';
// The desktop app (Electron or Tauri) adds window.reminoteDesktop; on the web and the phone it is missing.

export type FileEntry = { name: string; path: string; dir: boolean };
export type FileRead = { text?: string; bom?: boolean; eol?: '\n' | '\r\n'; encoding?: string; mtime?: number; size?: number; binary?: boolean; tooBig?: boolean };

/** A copied text, or a picture with its type. */
export type ShelfItem = { id: number; time: number; text?: string; type?: string };

/** Where the widgets on the desktop stand, in cells of each screen's grid (rust/desktop/src/arrangement.rs). */
export type Arrangement = {
  screens: [columns: number, rows: number][];
  widgets: { id: string; screen: number; cells: [x: number, y: number, width: number, height: number]; pinned: boolean }[];
};

/** A file or folder on the computer's own desktop. */
export type DesktopItem = { name: string; dir: boolean; path: string };

/** The windows that need no web view and are opened from the tools page (rust/native). */
export type NativeWindow = 'aquarium' | 'baby' | 'color' | 'cut' | 'launcher' | 'picture' | 'player' | 'record';

export type Desktop = {
  kind: 'main' | 'quick' | 'today' | 'island' | 'widget' | 'shelf' | 'snip' | 'assistant' | 'meeting';
  /** Which widget this window shows, in a widget's own window. */
  widget?: string;
  /** Widgets in windows of their own behind the other programs (missing before 2.8). */
  widgets?: {
    list(): Promise<string[]>;
    set(id: string, open: boolean, size: [width: number, height: number]): Promise<string[]>;
    /** Closes this widget window and removes it, trusting the window label (missing in older builds). */
    close?(): Promise<string[]>;
    onChanged(cb: (list: string[]) => void): () => void;
    /** What is on the desktop now, null with nothing there; and how to bring a saved one back (missing before 2.9). */
    arrangement?(): Promise<Arrangement | null>;
    arrange?(to: Arrangement): Promise<string[]>;
    /** Whether they keep to the grid; `on` switches that. */
    grid?(on?: boolean): Promise<boolean>;
  };
  show(hash?: string): Promise<void>;
  stats?(): Promise<{ cpu: number; available: number; total: number; diskFree: number; disk: number }>;
  /** What lies on the computer's desktop, only in the main window and that widget's own; the main window shows an item in its folder instead of opening it. */
  desktopFiles?(): Promise<DesktopItem[]>;
  openDesktopFile?(item: DesktopItem): Promise<void>;
  /** Opens the shelf, or lets the user cut a part of the screen (missing in older desktop builds). */
  openShelf?(): Promise<void>;
  /** Opens one of the windows that need no web view (rust/native). */
  openNative?(kind: NativeWindow): Promise<void>;
  startSnip?(): Promise<void>;
  /** Opens an assistant in its own window (missing in older desktop builds). */
  openAssistant?(which: 'assistant' | 'meeting'): Promise<void>;
  /** Opens AImece, the coding assistants' own program, next to Reminote (macOS and Linux). */
  openAimece?(): Promise<void>;
  /** Puts AImece's window at `rect` of the main window, in device pixels, or hides it; `start` opens it first (Windows). */
  aimece?(rect: [x: number, y: number, width: number, height: number] | null, start?: boolean): Promise<{ state: 'open' | 'starting' | 'closed' | 'busy'; used: boolean }>;
  /** Hands the Reminote Firebase session to the shell, which stores it for AImece; null signs it out. */
  aimeceSession?(session: {
    v: number; uid: string; email: string | null; refreshToken: string; apiKey: string; projectId: string;
  } | null): Promise<void>;
  /** Only in the personal assistant's window. */
  clipboardText?(): Promise<string>;
  quick(): Promise<void>;
  today(open?: boolean): Promise<void>;
  hide(): Promise<void>;
  /** Keeps the window above the others; a widget's window in its place instead. */
  pin(pinned: boolean): Promise<void>;
  pinned(): Promise<boolean>;
  keys(): Promise<{ quick: string; today: string; shelf?: string; snip?: string; assistant?: string; meeting?: string; launcher?: string; color?: string; record?: string }>;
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
  /** Only in the windows of the shelf and the screen snip. */
  shelf?: {
    list(): Promise<{ on: boolean; items: ShelfItem[] }>;
    tell(op: 'on' | 'pin' | 'remove' | 'clear' | 'text' | 'snip' | 'ready' | 'close', arg?: unknown): Promise<void>;
    picture(id: number): Promise<ArrayBuffer>;
    /** Puts a picture on the clipboard; without a number it goes on the shelf too. */
    copy(image: ImageData, id?: number): Promise<void>;
    save(name: string, contents: Blob): Promise<string>;
    /** What the snip is for, or null when there is none. */
    mode(): Promise<string | null>;
    /** Width and height as 32-bit numbers, then the pixels. */
    screen(): Promise<ArrayBuffer>;
    onChange(cb: () => void): void;
    onSnip(cb: () => void): void;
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
    /** The whole file, for the PDF and Office editors (missing in the Electron version). */
    bytes?(file: string): Promise<ArrayBuffer>;
    /** Returns the new time, or null and writes nothing when the file is not the one from `mtime` any more. */
    writeBytes?(file: string, contents: Blob, mtime?: number): Promise<number | null>;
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
/** The windows that hold one assistant and nothing else. */
export const assistantWindow = desktop?.kind === 'assistant' || desktop?.kind === 'meeting' ? desktop.kind : null;
export const isDesktop = () => !!desktop;
/** Which window of the desktop app this page is: the main one, quick add, or Today. */
export const desktopWindow = () => desktop?.kind ?? null;

if (desktop) document.documentElement.classList.add('desktop', `desktop-${desktop.kind}`);
if (assistantWindow) document.documentElement.classList.add('desktop-mini');
