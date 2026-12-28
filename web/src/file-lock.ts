// PDF and Office files cannot be merged, so one window at a time edits them. The server only knows that
// somebody has the record open; the hold ends by itself when the window goes away.
import { api } from './api';
import { newId } from './sync';

export type FileLock = { mine: boolean; by: string | null; release(): void };
const RENEW_MS = 20_000;

export async function lockFile(space: string | null, id: string): Promise<FileLock> {
  const holder = newId();
  const ask = (release = false) => api<{ mine: boolean; by: string | null }>('POST', '/api/file-lock', { space, id, holder, release });
  // Offline, saving is refused anyway; a save that crosses another one becomes a file of its own (sync.ts).
  const state = await ask().catch(() => ({ mine: true, by: null }));
  if (!state.mine) return { ...state, release() {} };
  const timer = setInterval(() => void ask().catch(() => {}), RENEW_MS);
  let held = true;
  return {
    ...state,
    release() {
      if (!held) return;
      held = false;
      clearInterval(timer);
      void ask(true).catch(() => {});
    },
  };
}
