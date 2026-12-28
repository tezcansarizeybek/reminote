//! Personal quota relief. Offline devices can still refer to any blob, so retain
//! the bytes and cap the entire account's recovery allowance, even for hostile clients.
use super::*;
const RESERVE: i64 = 32 * 1024 * 1024;

pub fn scan(db: &Connection, scope: &str, uid: &str) -> Result<Value> {
    let mut q = db.prepare(
        "SELECT coll,id,sealed FROM records WHERE scope=?1 UNION ALL
         SELECT CASE WHEN id LIKE 'docs:%' THEN 'docs' ELSE 'notes' END,
         CASE WHEN id LIKE 'docs:%' THEN substr(id,6) ELSE id END,sealed FROM history WHERE scope=?1"
    )?;
    let mut rows = q.query([scope])?;
    let mut records = vec![];
    let mut bytes = 0;
    while let Some(row) = rows.next()? {
        let sealed: String = row.get(2)?;
        bytes += sealed.len();
        ensure!(
            bytes <= 24 * 1024 * 1024 && records.len() < 20000,
            bad(413, "scan too large")
        );
        records.push(json!([
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            serde_json::from_str::<Value>(&sealed)?
        ]));
    }
    let seq: i64 = db.query_row(
        "SELECT coalesce(max(seq),0) FROM records WHERE scope=?",
        [scope],
        |r| r.get(0),
    )?;
    Ok(json!({"uid":uid,"seq":seq.to_string(),"records":records,"ids":attachments(db,uid)?["ids"]}))
}

pub fn apply(db: &Connection, scope: &str, uid: &str, b: &Value) -> Result<Value> {
    ensure!(b["uid"] == uid, bad(409, "account changed"));
    let seq: i64 = db.query_row(
        "SELECT coalesce(max(seq),0) FROM records WHERE scope=?",
        [scope],
        |r| r.get(0),
    )?;
    ensure!(b["seq"] == seq.to_string(), bad(409, "records changed"));
    let ids = b["ids"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 2000)
        .ok_or_else(|| bad(400, "invalid candidates"))?;
    let mut seen = HashSet::new();
    let mut credit = 0;
    let mut q = db.prepare(
        "SELECT coalesce(sum(size),0) FROM attachments WHERE uid=?1 AND id=?2 AND EXISTS
      (SELECT 1 FROM attachments WHERE uid=?1 AND id=?2 AND part='meta')",
    )?;
    for item in ids {
        let key = id(string(item))?;
        ensure!(seen.insert(key), bad(400, "duplicate candidate"));
        credit += q.query_row(params![uid, key], |r| r.get::<_, i64>(0))?;
    }
    let credit = credit.min(RESERVE);
    db.execute(
        "INSERT OR REPLACE INTO attachment_credit(scope,seq,bytes) VALUES(?,?,?)",
        params![scope, seq, credit],
    )?;
    Ok(json!({"credit":credit}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credit_is_bounded_private_and_invalidated_by_writes() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute_batch("INSERT INTO attachments(uid,id,part,size) VALUES('alice','file','meta',10),('alice','file','0',20),
          ('alice','partial','0',100),('bob','file','meta',100),('s:room','file','meta',100);
          INSERT INTO records VALUES('u:alice','trash','t','{}',1),('u:bob','docs','d','{}',2);
          INSERT INTO history VALUES('u:alice','docs:d',3,'{}','alice',0,0),('u:alice','n',4,'{}','alice',0,0);")?;
        let mut b = scan(&db, "u:alice", "alice")?;
        assert_eq!(b["ids"], json!(["file"]));
        assert_eq!(b["records"].as_array().unwrap().len(), 3);
        assert!(
            b["records"]
                .as_array()
                .unwrap()
                .contains(&json!(["docs", "d", {}]))
        );
        b["ids"] = json!(["file", "partial"]);
        apply(&db, "u:alice", "alice", &b)?;
        assert_eq!(credit(&db, "alice")?, 30);
        assert_eq!(credit(&db, "s:room")?, 0);
        assert_eq!(credit(&db, "bob")?, 0);
        assert!(apply(&db, "u:bob", "bob", &b).is_err());
        db.execute("UPDATE attachments SET size=? WHERE part='meta'", [RESERVE])?;
        apply(&db, "u:alice", "alice", &b)?;
        assert_eq!(credit(&db, "alice")?, RESERVE as usize);
        db.execute("UPDATE records SET seq=5 WHERE scope='u:alice'", [])?;
        assert_eq!(credit(&db, "alice")?, 0);
        assert!(apply(&db, "u:alice", "alice", &b).is_err());
        Ok(())
    }
}

pub fn credit(db: &Connection, owner: &str) -> Result<usize> {
    if owner.starts_with("s:") {
        return Ok(0);
    }
    Ok(db.query_row("SELECT bytes FROM attachment_credit WHERE scope=?1 AND seq=(SELECT coalesce(max(seq),0) FROM records WHERE scope=?1)",[format!("u:{owner}")],|r|r.get(0)).optional()?.unwrap_or(0))
}
