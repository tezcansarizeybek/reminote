PRAGMA journal_mode = WAL;
    PRAGMA synchronous = NORMAL;
    PRAGMA busy_timeout = 5000;
    PRAGMA cache_size = -4000;
    CREATE TABLE IF NOT EXISTS records (
      scope TEXT NOT NULL, coll TEXT NOT NULL, id TEXT NOT NULL,
      sealed TEXT NOT NULL, seq INTEGER NOT NULL,
      PRIMARY KEY (scope, coll, id)
    ) WITHOUT ROWID;
    CREATE INDEX IF NOT EXISTS records_seq ON records (scope, seq);
    CREATE TABLE IF NOT EXISTS docs (
      scope TEXT NOT NULL, name TEXT NOT NULL, data TEXT NOT NULL,
      PRIMARY KEY (scope, name)
    ) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS users (
      uid TEXT PRIMARY KEY, email TEXT, migrated INTEGER NOT NULL DEFAULT 0, created TEXT NOT NULL
    ) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS profiles (
      email TEXT PRIMARY KEY, uid TEXT NOT NULL, public_key TEXT NOT NULL, verified INTEGER NOT NULL
    ) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS spaces (id TEXT PRIMARY KEY, data TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS space_people (
      sid TEXT NOT NULL, who TEXT NOT NULL, PRIMARY KEY (sid, who)
    ) WITHOUT ROWID;
    CREATE INDEX IF NOT EXISTS space_people_who ON space_people (who);
    CREATE TABLE IF NOT EXISTS space_keys (
      sid TEXT NOT NULL, uid TEXT NOT NULL, email TEXT NOT NULL, versions TEXT NOT NULL,
      PRIMARY KEY (sid, uid)
    ) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS push_tokens (
      token TEXT PRIMARY KEY, uid TEXT NOT NULL, locale TEXT NOT NULL, updated TEXT NOT NULL
    ) WITHOUT ROWID;
    CREATE INDEX IF NOT EXISTS push_tokens_uid ON push_tokens (uid);
    -- Earlier versions of notes, still sealed: `uid` wrote it, between `first` and `at` (ms).
    CREATE TABLE IF NOT EXISTS history (
      scope TEXT NOT NULL, id TEXT NOT NULL, ver INTEGER NOT NULL,
      sealed TEXT NOT NULL, uid TEXT NOT NULL, first INTEGER NOT NULL, at INTEGER NOT NULL,
      PRIMARY KEY (scope, id, ver)
    ) WITHOUT ROWID;
    -- `uid` is the owner: an account, or "s:<space>" for what a shared space holds.
    CREATE TABLE IF NOT EXISTS attachments (
      uid TEXT NOT NULL, id TEXT NOT NULL, part TEXT NOT NULL, size INTEGER NOT NULL,
      PRIMARY KEY (uid, id, part)
    ) WITHOUT ROWID;
