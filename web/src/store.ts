// This device's copy of the account's sealed records, in IndexedDB: the app opens from it
// at once (and offline), then asks the server only for what changed. Writes made offline
// wait in an outbox. Nothing here is readable without the account key.

export type SealedRecord = { scope: string; coll: string; id: string; sealed: unknown };
export type Write = {
  scope: string; coll: string; id: string; sealed: unknown;
  /** The second half of a move: this delete only goes out when the copy written to that scope was accepted. */
  after?: string;
  /** The server's copy this one was made from: when the server has another by then, the two are merged. Null: replaces any. */
  base?: unknown;
  /** The window that wrote it, and sends it: windows of one account share this outbox. */
  by?: string;
  /** Deleted for good: the server drops the earlier versions too. */
  forget?: boolean;
};

const VERSION = 1;

function request<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
}

function done(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
    tx.onabort = () => reject(tx.error);
  });
}

const dbName = (uid: string) => `reminote.${uid}`;

export async function openCache(uid: string) {
  const open = indexedDB.open(dbName(uid), VERSION);
  open.onupgradeneeded = () => {
    const db = open.result;
    db.createObjectStore('records', { keyPath: ['scope', 'coll', 'id'] });
    db.createObjectStore('cursors');
    db.createObjectStore('outbox', { autoIncrement: true });
  };
  const db = await request(open);
  // Another window or tab is signing out: holding on would keep it waiting for ever.
  db.onversionchange = () => db.close();

  return {
    async load(): Promise<{ records: SealedRecord[]; cursors: Map<string, number> }> {
      const tx = db.transaction(['records', 'cursors'], 'readonly');
      const records = (await request(tx.objectStore('records').getAll())) as SealedRecord[];
      const store = tx.objectStore('cursors');
      const [keys, values] = await Promise.all([request(store.getAllKeys()), request(store.getAll())]);
      return { records, cursors: new Map(keys.map((k, i) => [String(k), Number(values[i])])) };
    },
    /** Saves a page from the server together with the cursor it moves to. */
    async apply(scope: string, records: SealedRecord[], cursor: number) {
      const tx = db.transaction(['records', 'cursors'], 'readwrite');
      const store = tx.objectStore('records');
      for (const r of records) store.put(r);
      tx.objectStore('cursors').put(cursor, scope);
      await done(tx);
    },
    async put(records: SealedRecord[]) {
      const tx = db.transaction('records', 'readwrite');
      for (const r of records) tx.objectStore('records').put(r);
      await done(tx);
    },
    /** Forgets a space this account no longer belongs to. */
    async dropScope(scope: string) {
      const tx = db.transaction(['records', 'cursors'], 'readwrite');
      tx.objectStore('records').delete(IDBKeyRange.bound([scope], [scope, []]));
      tx.objectStore('cursors').delete(scope);
      await done(tx);
    },
    async queue(writes: Write[]): Promise<number[]> {
      const tx = db.transaction('outbox', 'readwrite');
      const keys = writes.map((w) => request(tx.objectStore('outbox').add(w)));
      await done(tx);
      return (await Promise.all(keys)).map(Number);
    },
    async pending(): Promise<{ key: number; write: Write }[]> {
      const tx = db.transaction('outbox', 'readonly');
      const store = tx.objectStore('outbox');
      const [keys, values] = await Promise.all([request(store.getAllKeys()), request(store.getAll())]);
      return keys.map((k, i) => ({ key: Number(k), write: values[i] as Write }));
    },
    /** Hands what closed windows left behind to this one, and returns all that is now its own. */
    async adopt(tab: string, open: Set<string>): Promise<{ key: number; write: Write }[]> {
      const tx = db.transaction('outbox', 'readwrite');
      const store = tx.objectStore('outbox');
      const [keys, values] = await Promise.all([request(store.getAllKeys()), request(store.getAll())]);
      const own = keys.map((k, i) => ({ key: Number(k), write: values[i] as Write })).filter(({ write: w }) => !w.by || !open.has(w.by));
      for (const { key, write: w } of own) {
        w.by = tab;
        store.put(w, key);
      }
      await done(tx);
      return own;
    },
    async unqueue(keys: number[]) {
      const tx = db.transaction('outbox', 'readwrite');
      for (const k of keys) tx.objectStore('outbox').delete(k);
      await done(tx);
    },
    close: () => db.close(),
  };
}

export type Cache = Awaited<ReturnType<typeof openCache>>;

/** Signing out never waits long for this: a window that still holds the database lets it go when it closes. */
export const deleteCache = (uid: string) => Promise.race([
  request(indexedDB.deleteDatabase(dbName(uid))).then(() => {}, () => {}),
  new Promise<void>((resolve) => setTimeout(resolve, 3000)),
]);
