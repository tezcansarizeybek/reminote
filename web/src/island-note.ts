/** Notes and tasks the island hands over: only the main window has the account. */
export const NOTE_CHANNEL = 'reminote.island.note';

/** The main window opens the note, when someone is signed in there; false when nobody is. */
export const handOver = (kind: 'note' | 'todo', title: string, content: string) => new Promise<boolean>((resolve) => {
  const channel = new BroadcastChannel(NOTE_CHANNEL), id = crypto.randomUUID();
  const done = (taken: boolean) => { clearTimeout(timer); channel.close(); resolve(taken); };
  const timer = setTimeout(() => done(false), 2500);
  channel.onmessage = ({ data }) => { if (data?.taken === id) done(true); };
  channel.postMessage({ id, kind, title, content });
});
