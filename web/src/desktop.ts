import './tauri';
// The desktop app (Electron or Tauri) adds window.reminoteDesktop; on the web and the phone it is missing.

export type FileEntry = { name: string; path: string; dir: boolean };
export type FileRead = { text?: string; bom?: boolean; eol?: '\n' | '\r\n'; encoding?: string; mtime?: number; size?: number; binary?: boolean; tooBig?: boolean };

export type Desktop = {
  kind: 'main' | 'quick' | 'today';
  show(hash?: string): Promise<void>;
  stats?(): Promise<{ cpu: number; available: number; total: number; diskFree: number; disk: number }>;
  screenImage?(): Promise<string>;
  clips?(action: 'start' | 'read' | 'stop'): Promise<string[] | null>;
  quick(): Promise<void>;
  today(open?: boolean): Promise<void>;
  hide(): Promise<void>;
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
  pendingFiles(): Promise<string[]>;
  onOpenFiles(cb: (list: string[]) => void): () => void;
  files: {
    roots(): Promise<{ name: string; path: string }[]>;
    openFolder(): Promise<{ name: string; path: string } | null>;
    openFiles(): Promise<string[]>;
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
