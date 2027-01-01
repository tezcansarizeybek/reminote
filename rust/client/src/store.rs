//! What is kept on this device: the sealed records, how far each place has been read, the writes that wait to
//! be sent, and a few settings of the account.
use crate::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
};

/// A record as the server has it. `scope` is `u:<account>` or `s:<space>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Sealed {
    pub scope: String,
    pub coll: String,
    pub id: String,
    pub sealed: Value,
}
/// A write on its way to the server.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Write {
    /// `me` or a space.
    pub scope: String,
    pub coll: String,
    pub id: String,
    pub sealed: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<Value>,
    /// The second half of a move: this one only goes out when the copy written to that scope was accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// The server's copy this one was made from: when the server has another by then, the two are merged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Value>,
    /// Replaces whatever the server has, as a deletion does.
    #[serde(default)]
    pub replaces: bool,
    /// Deleted for good: the server drops the earlier versions too.
    #[serde(default)]
    pub forget: bool,
    /// A text file: a run of saves by one person makes one version, like a note.
    #[serde(default)]
    pub text: bool,
}
/// Everything returns at once. Where a device can only store in the background, it answers from memory.
pub trait Store {
    fn records(&self) -> Result<Vec<Sealed>>;
    fn record(&self, scope: &str, coll: &str, id: &str) -> Result<Option<Value>>;
    fn cursors(&self) -> Result<Vec<(String, i64)>>;
    /// Saves a page from the server together with the cursor it moves to.
    fn apply(&self, scope: &str, records: &[Sealed], cursor: i64) -> Result<()>;
    /// Reads this place again from its beginning.
    fn rewind(&self, scope: &str) -> Result<()>;
    /// Forgets a space this account no longer belongs to.
    fn drop_scope(&self, scope: &str) -> Result<()>;
    /// Keeps a record and the write that sends it: both or neither.
    fn queue(&self, record: &Sealed, write: &Write) -> Result<i64>;
    fn waiting(&self) -> Result<Vec<(i64, Write)>>;
    fn unqueue(&self, keys: &[i64]) -> Result<()>;
    fn setting(&self, name: &str) -> Result<Option<String>>;
    fn set(&self, name: &str, value: Option<&str>) -> Result<()>;
    /// Signing out: this device keeps nothing of the account.
    fn clear(&self) -> Result<()>;
}

#[cfg(feature = "sqlite")]
pub use sqlite::Sqlite;
#[cfg(feature = "sqlite")]
mod sqlite {
    use super::*;
    use crate::Error;
    use rusqlite::{Connection, OptionalExtension, Transaction, params};
    use std::path::Path;

    impl From<rusqlite::Error> for Error {
        fn from(e: rusqlite::Error) -> Self {
            Self::Store(e.to_string())
        }
    }
    pub struct Sqlite(RefCell<Connection>);
    const SCHEMA: &str = "
        PRAGMA journal_mode=WAL;
        PRAGMA synchronous=NORMAL;
        PRAGMA secure_delete=ON;
        CREATE TABLE IF NOT EXISTS records(scope TEXT, coll TEXT, id TEXT, sealed TEXT NOT NULL, PRIMARY KEY(scope,coll,id)) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS cursors(scope TEXT PRIMARY KEY, seq INTEGER NOT NULL) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS outbox(key INTEGER PRIMARY KEY AUTOINCREMENT, data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS settings(name TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;";
    impl Sqlite {
        /// The account's key is in here as well, so nobody else on the computer may read the file.
        pub fn open(path: &Path) -> Result<Self> {
            let lost = |e: std::io::Error| Error::Store(e.to_string());
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(lost)?;
            }
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(lost)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(0o600))
                    .map_err(lost)?;
            }
            drop(file);
            Self::with(Connection::open(path)?)
        }
        pub fn in_memory() -> Result<Self> {
            Self::with(Connection::open_in_memory()?)
        }
        fn with(db: Connection) -> Result<Self> {
            db.busy_timeout(std::time::Duration::from_secs(5))?;
            db.execute_batch(SCHEMA)?;
            Ok(Self(RefCell::new(db)))
        }
        fn change<T>(&self, run: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
            let mut db = self.0.borrow_mut();
            let tx = db.transaction()?;
            let out = run(&tx)?;
            tx.commit()?;
            Ok(out)
        }
    }
    fn put(tx: &Transaction, r: &Sealed) -> Result<()> {
        tx.prepare_cached("INSERT OR REPLACE INTO records VALUES(?,?,?,?)")?
            .execute(params![r.scope, r.coll, r.id, r.sealed.to_string()])?;
        Ok(())
    }
    impl Store for Sqlite {
        fn records(&self) -> Result<Vec<Sealed>> {
            let db = self.0.borrow();
            let mut q = db.prepare("SELECT scope,coll,id,sealed FROM records")?;
            let rows = q.query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, String>(3)?))
            })?;
            rows.map(|r| {
                let (scope, coll, id, sealed) = r?;
                Ok(Sealed {
                    scope,
                    coll,
                    id,
                    sealed: serde_json::from_str(&sealed)?,
                })
            })
            .collect()
        }
        fn record(&self, scope: &str, coll: &str, id: &str) -> Result<Option<Value>> {
            let db = self.0.borrow();
            let text: Option<String> = db
                .prepare_cached("SELECT sealed FROM records WHERE scope=? AND coll=? AND id=?")?
                .query_row([scope, coll, id], |r| r.get(0))
                .optional()?;
            Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
        }
        fn cursors(&self) -> Result<Vec<(String, i64)>> {
            let db = self.0.borrow();
            let mut q = db.prepare("SELECT scope,seq FROM cursors")?;
            Ok(q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?)
        }
        fn apply(&self, scope: &str, records: &[Sealed], cursor: i64) -> Result<()> {
            self.change(|tx| {
                records.iter().try_for_each(|r| put(tx, r))?;
                tx.execute(
                    "INSERT OR REPLACE INTO cursors VALUES(?,?)",
                    params![scope, cursor],
                )?;
                Ok(())
            })
        }
        fn rewind(&self, scope: &str) -> Result<()> {
            self.0
                .borrow()
                .execute("DELETE FROM cursors WHERE scope=?", [scope])?;
            Ok(())
        }
        fn drop_scope(&self, scope: &str) -> Result<()> {
            self.change(|tx| {
                tx.execute("DELETE FROM records WHERE scope=?", [scope])?;
                tx.execute("DELETE FROM cursors WHERE scope=?", [scope])?;
                Ok(())
            })
        }
        fn queue(&self, record: &Sealed, write: &Write) -> Result<i64> {
            self.change(|tx| {
                put(tx, record)?;
                tx.execute(
                    "INSERT INTO outbox(data) VALUES(?)",
                    [serde_json::to_string(write)?],
                )?;
                Ok(tx.last_insert_rowid())
            })
        }
        fn waiting(&self) -> Result<Vec<(i64, Write)>> {
            let db = self.0.borrow();
            let mut q = db.prepare("SELECT key,data FROM outbox ORDER BY key")?;
            let rows = q.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
            rows.map(|r| {
                let (key, data) = r?;
                Ok((key, serde_json::from_str(&data)?))
            })
            .collect()
        }
        fn unqueue(&self, keys: &[i64]) -> Result<()> {
            self.change(|tx| {
                for key in keys {
                    tx.execute("DELETE FROM outbox WHERE key=?", [key])?;
                }
                Ok(())
            })
        }
        fn setting(&self, name: &str) -> Result<Option<String>> {
            Ok(self
                .0
                .borrow()
                .query_row("SELECT value FROM settings WHERE name=?", [name], |r| {
                    r.get(0)
                })
                .optional()?)
        }
        fn set(&self, name: &str, value: Option<&str>) -> Result<()> {
            let db = self.0.borrow();
            match value {
                Some(v) => db.execute("INSERT OR REPLACE INTO settings VALUES(?,?)", [name, v])?,
                None => db.execute("DELETE FROM settings WHERE name=?", [name])?,
            };
            Ok(())
        }
        fn clear(&self) -> Result<()> {
            let db = self.0.borrow();
            db.execute_batch("BEGIN; DELETE FROM records; DELETE FROM cursors; DELETE FROM outbox; DELETE FROM settings; COMMIT; PRAGMA wal_checkpoint(TRUNCATE);")?;
            Ok(())
        }
    }
}

/// The same store in memory, for where the device itself can only be written to in the background: every
/// change is handed on, in one piece, to whatever keeps it.
pub struct Rows<F> {
    /// "r", "c", "o" or "s" (record, cursor, outbox, setting) and the rest of the key; BREAK stands between.
    rows: RefCell<BTreeMap<String, String>>,
    last: Cell<i64>,
    keep: F,
}
/// A row to keep, or to delete when there is nothing in it.
pub type Row = (String, Option<String>);
const BREAK: char = '\u{1}';

fn key(parts: &[&str]) -> String {
    parts.join("\u{1}")
}
impl<F: Fn(&[Row])> Rows<F> {
    pub fn new(rows: BTreeMap<String, String>, keep: F) -> Self {
        let last = rows
            .range("o\u{1}".to_owned().."o\u{2}".to_owned())
            .next_back();
        let last = last.and_then(|(k, _)| k[2..].parse().ok()).unwrap_or(0);
        Self {
            rows: RefCell::new(rows),
            last: Cell::new(last),
            keep,
        }
    }
    fn change(&self, changes: Vec<Row>) {
        (self.keep)(&changes);
        let mut rows = self.rows.borrow_mut();
        for (k, v) in changes {
            match v {
                Some(v) => rows.insert(k, v),
                None => rows.remove(&k),
            };
        }
    }
    /// Rows that start with these parts, with the rest of their keys.
    fn under(&self, parts: &[&str]) -> Vec<(String, String)> {
        let start = key(parts) + "\u{1}";
        let rows = self.rows.borrow();
        let found = rows
            .range(start.clone()..)
            .take_while(|(k, _)| k.starts_with(&start));
        found
            .map(|(k, v)| (k[start.len()..].to_owned(), v.clone()))
            .collect()
    }
    fn gone(&self, parts: &[&str]) -> Vec<Row> {
        self.under(parts)
            .into_iter()
            .map(|(rest, _)| (key(parts) + "\u{1}" + &rest, None))
            .collect()
    }
}
fn record_row(r: &Sealed) -> Row {
    (
        key(&["r", &r.scope, &r.coll, &r.id]),
        Some(r.sealed.to_string()),
    )
}
impl<F: Fn(&[Row])> Store for Rows<F> {
    fn records(&self) -> Result<Vec<Sealed>> {
        let sealed = |(k, v): (String, String)| {
            let mut parts = k.splitn(3, BREAK).map(str::to_owned);
            let mut part = || parts.next().unwrap_or_default();
            Ok(Sealed {
                scope: part(),
                coll: part(),
                id: part(),
                sealed: serde_json::from_str(&v)?,
            })
        };
        self.under(&["r"]).into_iter().map(sealed).collect()
    }
    fn record(&self, scope: &str, coll: &str, id: &str) -> Result<Option<Value>> {
        let rows = self.rows.borrow();
        Ok(rows
            .get(&key(&["r", scope, coll, id]))
            .map(|v| serde_json::from_str(v))
            .transpose()?)
    }
    fn cursors(&self) -> Result<Vec<(String, i64)>> {
        Ok(self
            .under(&["c"])
            .into_iter()
            .map(|(k, v)| (k, v.parse().unwrap_or_default()))
            .collect())
    }
    fn apply(&self, scope: &str, records: &[Sealed], cursor: i64) -> Result<()> {
        let mut changes: Vec<Row> = records.iter().map(record_row).collect();
        changes.push((key(&["c", scope]), Some(cursor.to_string())));
        self.change(changes);
        Ok(())
    }
    fn rewind(&self, scope: &str) -> Result<()> {
        self.change(vec![(key(&["c", scope]), None)]);
        Ok(())
    }
    fn drop_scope(&self, scope: &str) -> Result<()> {
        let mut changes = self.gone(&["r", scope]);
        changes.push((key(&["c", scope]), None));
        self.change(changes);
        Ok(())
    }
    fn queue(&self, record: &Sealed, write: &Write) -> Result<i64> {
        let at = self.last.get() + 1;
        self.last.set(at);
        self.change(vec![
            record_row(record),
            (outbox(at), Some(serde_json::to_string(write)?)),
        ]);
        Ok(at)
    }
    fn waiting(&self) -> Result<Vec<(i64, Write)>> {
        let found = self.under(&["o"]).into_iter();
        found
            .map(|(k, v)| Ok((k.parse().unwrap_or_default(), serde_json::from_str(&v)?)))
            .collect()
    }
    fn unqueue(&self, keys: &[i64]) -> Result<()> {
        self.change(keys.iter().map(|k| (outbox(*k), None)).collect());
        Ok(())
    }
    fn setting(&self, name: &str) -> Result<Option<String>> {
        Ok(self.rows.borrow().get(&key(&["s", name])).cloned())
    }
    fn set(&self, name: &str, value: Option<&str>) -> Result<()> {
        self.change(vec![(key(&["s", name]), value.map(str::to_owned))]);
        Ok(())
    }
    fn clear(&self) -> Result<()> {
        let all = self
            .rows
            .borrow()
            .keys()
            .map(|k| (k.clone(), None))
            .collect();
        self.change(all);
        Ok(())
    }
}
/// Filled up with zeros, so that the order of the keys is the order of the writes.
fn outbox(at: i64) -> String {
    key(&["o", &format!("{at:015}")])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn used(store: &dyn Store) {
        let record = |scope: &str, id: &str, n: i32| Sealed {
            scope: scope.into(),
            coll: "notes".into(),
            id: id.into(),
            sealed: json!({"n": n}),
        };
        store
            .apply("u:1", &[record("u:1", "a", 1), record("u:1", "b", 2)], 7)
            .unwrap();
        store.apply("u:10", &[record("u:10", "a", 3)], 9).unwrap();
        let write: Write = serde_json::from_value(
            json!({"scope": "me", "coll": "notes", "id": "a", "sealed": {"n": 4}}),
        )
        .unwrap();
        let keys: Vec<i64> = (0..11)
            .map(|_| store.queue(&record("u:1", "a", 4), &write).unwrap())
            .collect();
        assert_eq!(
            store
                .waiting()
                .unwrap()
                .iter()
                .map(|w| w.0)
                .collect::<Vec<_>>(),
            keys
        );
        store.unqueue(&keys[1..]).unwrap();
        store.set("key", Some("x")).unwrap();
        store.drop_scope("u:10").unwrap();
    }
    fn holds(store: &dyn Store) {
        let mut ids: Vec<_> = store
            .records()
            .unwrap()
            .into_iter()
            .map(|r| (r.scope, r.id, r.sealed["n"].clone()))
            .collect();
        ids.sort_by_key(|i| i.1.clone());
        assert_eq!(
            ids,
            [
                ("u:1".into(), "a".into(), json!(4)),
                ("u:1".into(), "b".into(), json!(2))
            ]
        );
        assert_eq!(
            store.record("u:1", "notes", "a").unwrap(),
            Some(json!({"n": 4}))
        );
        assert_eq!(store.cursors().unwrap(), [("u:1".into(), 7)]);
        assert_eq!(
            (
                store.waiting().unwrap().len(),
                store.setting("key").unwrap().as_deref()
            ),
            (1, Some("x"))
        );
    }
    fn cleared(store: &dyn Store) {
        store.rewind("u:1").unwrap();
        assert!(store.cursors().unwrap().is_empty());
        store.clear().unwrap();
        assert!(
            store.records().unwrap().is_empty()
                && store.waiting().unwrap().is_empty()
                && store.setting("key").unwrap().is_none()
        );
    }
    #[test]
    fn in_memory_and_what_it_hands_on() {
        let kept = RefCell::new(BTreeMap::new());
        let keep = |changes: &[Row]| {
            for (k, v) in changes {
                match v {
                    Some(v) => kept.borrow_mut().insert(k.clone(), v.clone()),
                    None => kept.borrow_mut().remove(k),
                };
            }
        };
        let store = Rows::new(BTreeMap::new(), keep);
        used(&store);
        holds(&store);
        // Opened again from what was kept
        let first = store.waiting().unwrap()[0].clone();
        let again = Rows::new(kept.borrow().clone(), keep);
        holds(&again);
        assert!(again.queue(&again.records().unwrap()[0], &first.1).unwrap() > first.0);
        cleared(&again);
        assert!(kept.borrow().is_empty());
    }
    #[cfg(feature = "sqlite")]
    #[test]
    fn on_disk() {
        let store = Sqlite::in_memory().unwrap();
        used(&store);
        holds(&store);
        cleared(&store);
    }
}
