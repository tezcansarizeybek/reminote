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
    CREATE TABLE IF NOT EXISTS note_heads (
      scope TEXT NOT NULL, id TEXT NOT NULL, seq INTEGER NOT NULL,
      nonce TEXT NOT NULL, head TEXT NOT NULL, PRIMARY KEY(scope,id)
    ) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS note_previews (
      scope TEXT NOT NULL, id TEXT NOT NULL, seq INTEGER NOT NULL,
      preview TEXT NOT NULL, PRIMARY KEY(scope,id)
    ) WITHOUT ROWID;
    CREATE TRIGGER IF NOT EXISTS forget_note_preview AFTER DELETE ON note_heads
    BEGIN DELETE FROM note_previews WHERE scope=OLD.scope AND id=OLD.id; END;
    CREATE TRIGGER IF NOT EXISTS forget_note_head AFTER DELETE ON records WHEN OLD.coll='notes'
    BEGIN DELETE FROM note_heads WHERE scope=OLD.scope AND id=OLD.id; END;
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
    CREATE TABLE IF NOT EXISTS attachment_credit (
      scope TEXT PRIMARY KEY, seq INTEGER NOT NULL, bytes INTEGER NOT NULL
    ) WITHOUT ROWID;
    CREATE TRIGGER IF NOT EXISTS clear_attachment_credit AFTER DELETE ON records
      BEGIN DELETE FROM attachment_credit WHERE scope=OLD.scope; END;
    CREATE TABLE IF NOT EXISTS attachments (
      uid TEXT NOT NULL, id TEXT NOT NULL, part TEXT NOT NULL, size INTEGER NOT NULL, payload INTEGER,
      PRIMARY KEY (uid, id, part)
    ) WITHOUT ROWID;
    -- Ad removal purchase, tied to one account. Source plus external reference are unique
    -- together, so the same payment is recorded only once and for one account.
    CREATE TABLE IF NOT EXISTS purchases (
      uid TEXT NOT NULL, source TEXT NOT NULL, external_ref TEXT NOT NULL,
      purchased_at INTEGER NOT NULL, refunded_at INTEGER,
      PRIMARY KEY (uid, source, external_ref)
    ) WITHOUT ROWID;
    CREATE UNIQUE INDEX IF NOT EXISTS purchases_unique_ref ON purchases (source, external_ref);
    -- Which account a payment reference belongs to, written before the payment starts.
    CREATE TABLE IF NOT EXISTS payment_refs (
      source TEXT NOT NULL, external_ref TEXT NOT NULL, uid TEXT NOT NULL, created INTEGER NOT NULL,
      PRIMARY KEY (source, external_ref)
    ) WITHOUT ROWID;
    -- Every verified payment event, once. Rows are only ever added: purchases can be rebuilt from them.
    CREATE TABLE IF NOT EXISTS purchase_events (
      source TEXT NOT NULL, event_id TEXT NOT NULL, kind TEXT NOT NULL, external_ref TEXT NOT NULL,
      uid TEXT NOT NULL, occurred_at INTEGER NOT NULL, received_at INTEGER NOT NULL,
      PRIMARY KEY (source, event_id)
    ) WITHOUT ROWID;
    CREATE INDEX IF NOT EXISTS purchase_events_ref ON purchase_events (source, external_ref);
    CREATE TRIGGER IF NOT EXISTS purchase_events_keep BEFORE UPDATE ON purchase_events
      BEGIN SELECT RAISE(ABORT, 'purchase events are append-only'); END;
    CREATE TRIGGER IF NOT EXISTS purchase_events_stay BEFORE DELETE ON purchase_events
      BEGIN SELECT RAISE(ABORT, 'purchase events are append-only'); END;
