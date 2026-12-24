use super::*;

pub fn doc(db: &Connection, scope: &str, name: &str) -> Result<Value> {
    Ok(db
        .query_row(
            "SELECT data FROM docs WHERE scope=? AND name=?",
            [scope, name],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_default())
}
pub fn put_doc(db: &Connection, scope: &str, name: &str, d: &Value, create: bool) -> Result<bool> {
    let sql = if create {
        "INSERT OR IGNORE INTO docs VALUES(?,?,?)"
    } else {
        "INSERT OR REPLACE INTO docs VALUES(?,?,?)"
    };
    Ok(db.execute(sql, params![scope, name, d])? > 0)
}
pub fn envelope(v: &Value) -> bool {
    v.as_object().is_some_and(|m| m.len() == 4)
        && v["v"] == 1
        && string(&v["nonce"]).len() == 16
        && string(&v["tag"]).len() == 24
        && !string(&v["ciphertext"]).is_empty()
}
pub fn put_account(db: &Connection, scope: &str, name: &str, b: &Value) -> Result<Value> {
    let d = &b["data"];
    match name {
        "config" | "identity" => {
            let key = if name == "config" {
                "verifier"
            } else {
                "sealed"
            };
            ensure!(
                d.as_object().is_some_and(|m| m.len() == 1) && envelope(&d[key]),
                bad(400, "invalid document")
            );
            ensure!(
                put_doc(db, scope, name, d, name == "config" || b["create"] == true)?,
                bad(409, "exists")
            );
        }
        "keys" => {
            let mut current = doc(db, scope, name)?;
            for (k, v) in d.as_object().ok_or_else(|| bad(400, "invalid keys"))? {
                let valid = match k.as_str() {
                    "account" => string(v).len() == 43,
                    "password" => {
                        v.as_object().is_some_and(|m| m.len() == 6)
                            && v["iterations"].is_i64()
                            && string(&v["salt"]).len() == 24
                            && envelope(
                                &json!({"v":v["v"],"nonce":v["nonce"],"tag":v["tag"],"ciphertext":v["ciphertext"]}),
                            )
                    }
                    _ => false,
                };
                ensure!(valid, bad(400, "invalid keys"));
                current[k] = v.clone();
            }
            if current.is_null() {
                current = json!({})
            }
            put_doc(db, scope, name, &current, false)?;
        }
        _ => bail!(bad(404, "unknown document")),
    }
    Ok(json!({"ok":true}))
}
pub fn sync(db: &Connection, u: &User, cursors: &str) -> Result<Value> {
    let mut scopes = json!({});
    let mut budget = 2000usize;
    let after: HashMap<_, _> = cursors
        .split(',')
        .filter_map(|pair| pair.rsplit_once(':'))
        .collect();
    let mut changes = db.prepare_cached(
        "SELECT coll,id,sealed,seq FROM records WHERE scope=? AND seq>? ORDER BY seq LIMIT ?",
    )?;
    for scope in std::iter::once(u.scope())
        .chain(spaces_of(db, &u.uid)?.iter().map(|s| format!("s:{}", s.id)))
    {
        let mut seq = after
            .get(scope.as_str())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or_default();
        let limit = budget.min(500);
        let mut records = vec![];
        let mut rows = changes.query(params![scope, seq, limit])?;
        while let Some(r) = rows.next()? {
            seq = r.get(3)?;
            records.push(json!({"coll":r.get::<_,String>(0)?,"id":r.get::<_,String>(1)?,"sealed":r.get::<_,Value>(2)?,"seq":seq}));
        }
        budget -= records.len();
        scopes[&scope] = json!({"seq":seq,"more":records.len()==limit,"records":records});
    }
    Ok(json!({"scopes":scopes}))
}
pub fn next_seq(db: &Connection) -> Result<i64> {
    Ok(db.query_row("SELECT COALESCE(MAX(seq),0) FROM records", [], |r| r.get(0))?)
}
pub fn save_part(
    db: &Connection,
    base: &Path,
    uid: &str,
    item: &str,
    part: &str,
    data: &str,
) -> Result<()> {
    use std::io::Write;
    let dir = base.join(id(uid)?).join(id(item)?);
    ensure!(part == "meta" || digits(part, 4), bad(400, "invalid part"));
    fs::create_dir_all(&dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    tmp.write_all(data.as_bytes())?;
    tmp.persist(dir.join(format!("{part}.json")))?;
    db.execute(
        "INSERT OR REPLACE INTO attachments VALUES(?,?,?,?)",
        params![uid, item, part, data.len()],
    )?;
    Ok(())
}
pub fn digits(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit())
}
impl Context<'_> {
    pub fn write(&mut self, b: &Value) -> Result<Value> {
        let writes = b["writes"]
            .as_array()
            .filter(|a| (1..=500).contains(&a.len()))
            .ok_or_else(|| bad(400, "invalid writes"))?;
        let mut seqs = Vec::new();
        let mut seq = next_seq(self.db)?;
        let mut readers = HashSet::new();
        let mut stmt = self.db.prepare_cached(
            "INSERT OR REPLACE INTO records(scope,coll,id,sealed,seq) VALUES(?,?,?,?,?)",
        )?;
        for w in writes {
            let item = id(string(&w["id"]))?;
            let coll = string(&w["coll"]);
            ensure!(envelope(&w["sealed"]), bad(400, "invalid envelope"));
            let sealed = w["sealed"].to_string();
            ensure!(sealed.len() <= 1400000, bad(413, "record too large"));
            let scope = if w["scope"] == "me" {
                ensure!(PRIVATE.contains(&coll), bad(400, "invalid collection"));
                let scope = self.me.scope();
                ensure!(
                    !doc(self.db, &scope, "config")?.is_null(),
                    bad(409, "encryption not set up")
                );
                readers.insert(self.me.uid.clone());
                scope
            } else {
                let s = self.member(string(&w["scope"]))?;
                ensure!(
                    SHARED.contains(&coll) && s.modules[coll] == true,
                    bad(403, "module not shared")
                );
                readers.extend(s.members);
                format!("s:{}", s.id)
            };
            seq += 1;
            stmt.execute(params![scope, coll, item, sealed, seq])?;
            seqs.push(seq);
        }
        self.events
            .send(&readers.into_iter().collect::<Vec<_>>(), &[], "records");
        Ok(json!({"seqs":seqs}))
    }
    pub fn attachment(&self, method: &str, item: &str, part: &str, b: &Value) -> Result<Output> {
        id(item)?;
        ensure!(part == "meta" || digits(part, 4), bad(400, "invalid part"));
        let uid = &self.me.uid;
        let db = self.db;
        if method == "GET" {
            ensure!(
                db.has_row(
                    "SELECT 1 FROM attachments WHERE uid=? AND id=? AND part=?",
                    [uid, item, part]
                )?,
                bad(404, "no such attachment")
            );
            let body = fs::read(
                self.api
                    .att
                    .join(uid)
                    .join(item)
                    .join(format!("{part}.json")),
            )?;
            return Ok(Output::Response(
                (
                    [
                        ("content-type", "application/json"),
                        ("cache-control", "private, max-age=31536000, immutable"),
                    ],
                    body,
                )
                    .into_response(),
            ));
        }
        ensure!(
            !doc(db, &self.me.scope(), "config")?.is_null(),
            bad(409, "encryption not set up")
        );
        ensure!(envelope(&b["sealed"]), bad(400, "invalid envelope"));
        let data = b["sealed"].to_string();
        ensure!(data.len() <= 800000, bad(413, "part too large"));
        let used: usize = db.query_row(
            "SELECT COALESCE(SUM(size),0) FROM attachments WHERE uid=?",
            [uid],
            |r| r.get(0),
        )?;
        ensure!(
            used + data.len() <= 500 * 1024 * 1024,
            bad(507, "storage full")
        );
        save_part(db, &self.api.att, uid, item, part, &data)?;
        Ok(Output::Json(json!({"ok":true})))
    }
}
