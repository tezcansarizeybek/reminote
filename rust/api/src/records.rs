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
/** Where an owner's attachments are kept; no account id has an "@". */
pub fn folder(base: &Path, owner: &str) -> Result<PathBuf> {
    Ok(match owner.strip_prefix("s:") {
        Some(sid) => base.join("@spaces").join(id(sid)?),
        None => base.join(id(owner)?),
    })
}
/** The attachments an owner has in full: the "meta" part is written last. */
pub fn attachments(db: &Connection, owner: &str) -> Result<Value> {
    let mut q = db.prepare_cached("SELECT id FROM attachments WHERE uid=? AND part='meta'")?;
    let ids = q
        .query_map([owner], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"ids":ids}))
}
pub fn save_part(
    db: &Connection,
    base: &Path,
    owner: &str,
    item: &str,
    part: &str,
    data: &str,
) -> Result<()> {
    use std::io::Write;
    let dir = folder(base, owner)?.join(id(item)?);
    ensure!(part == "meta" || digits(part, 4), bad(400, "invalid part"));
    fs::create_dir_all(&dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    tmp.write_all(data.as_bytes())?;
    tmp.persist(dir.join(format!("{part}.json")))?;
    db.execute(
        "INSERT OR REPLACE INTO attachments VALUES(?,?,?,?)",
        params![owner, item, part, data.len()],
    )?;
    Ok(())
}
/** One person's edits within this many milliseconds make one version of a note. */
const VERSION_SPAN: i64 = 60_000;
/** Adds what was just written to the note's versions; `before` is the record it replaced. */
fn keep_version(
    db: &Connection,
    (scope, item): (&str, &str),
    before: Option<(i64, String)>,
    (seq, sealed): (i64, &str),
    uid: &str,
) -> Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis() as i64;
    let last: Option<(i64, String, i64)> = db
        .query_row(
            "SELECT ver,uid,first FROM history WHERE scope=? AND id=? ORDER BY ver DESC LIMIT 1",
            [scope, item],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let insert =
        "INSERT OR REPLACE INTO history(scope,id,ver,sealed,uid,first,at) VALUES(?,?,?,?,?,?,?)";
    match &last {
        Some((ver, by, first)) if by == uid && (0..VERSION_SPAN).contains(&(now - first)) => {
            db.execute(
                "UPDATE history SET sealed=?,at=? WHERE scope=? AND id=? AND ver=?",
                params![sealed, now, scope, item, ver],
            )?;
            return Ok(());
        }
        // Written before versions were kept: nobody knows by whom.
        None => {
            if let Some((ver, sealed)) = before {
                db.execute(insert, params![scope, item, ver, sealed, "", 0, 0])?;
            }
        }
        _ => {}
    }
    db.execute(insert, params![scope, item, seq, sealed, uid, now, now])?;
    db.execute(
        "DELETE FROM history WHERE scope=?1 AND id=?2 AND ver IN (SELECT ver FROM (
           SELECT ver, ROW_NUMBER() OVER w AS n, SUM(LENGTH(sealed)) OVER w AS total
           FROM history WHERE scope=?1 AND id=?2 WINDOW w AS (ORDER BY ver DESC)
         ) WHERE n>200 OR (n>1 AND total>10000000))",
        [scope, item],
    )?;
    Ok(())
}
pub fn digits(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit())
}
impl Context<'_> {
    /** A note's versions, newest first, a page at a time; `before` is the last one already read. */
    pub fn history(&self, place: &str, item: &str, before: &str) -> Result<Value> {
        let scope = if place == "me" {
            self.me.scope()
        } else {
            format!("s:{}", self.member(place)?.id)
        };
        let mut q = self.db.prepare_cached(
            "SELECT ver,uid,at,sealed FROM history WHERE scope=? AND id=? AND ver<? ORDER BY ver DESC",
        )?;
        let mut rows = q.query(params![
            scope,
            id(item)?,
            before.parse::<i64>().unwrap_or(i64::MAX)
        ])?;
        let mut versions = vec![];
        let mut bytes = 0;
        while let Some(r) = rows.next()? {
            if versions.len() == 50 || bytes > 2_000_000 {
                return Ok(json!({"versions":versions,"more":true}));
            }
            let sealed: Value = r.get(3)?;
            bytes += string(&sealed["ciphertext"]).len();
            versions.push(json!({"ver":r.get::<_,i64>(0)?,"uid":r.get::<_,String>(1)?,"at":r.get::<_,i64>(2)?,"sealed":sealed}));
        }
        Ok(json!({"versions":versions,"more":false}))
    }
    pub fn write(&mut self, b: &Value) -> Result<Value> {
        let writes = b["writes"]
            .as_array()
            .filter(|a| (1..=500).contains(&a.len()))
            .ok_or_else(|| bad(400, "invalid writes"))?;
        let mut seqs = Vec::new();
        let mut conflicts = Vec::new();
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
                ensure!(shares(&s.modules, coll), bad(403, "module not shared"));
                readers.extend(s.members);
                format!("s:{}", s.id)
            };
            let nonce = |sealed: &str| -> Result<String> {
                Ok(string(&serde_json::from_str::<Value>(sealed)?["nonce"]).to_owned())
            };
            let mut before: Option<(i64, String)> = None;
            if coll == "notes" || w["base"].is_string() {
                before = self
                    .db
                    .query_row(
                        "SELECT seq,sealed FROM records WHERE scope=? AND coll=? AND id=?",
                        [scope.as_str(), coll, item],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
            }
            // The same write sent again, after an answer that never arrived, is no conflict.
            let mut again = false;
            if let Some((_, current)) = &before {
                let current_nonce = nonce(current)?;
                again = current_nonce == string(&w["sealed"]["nonce"]);
                if !again && w["base"].as_str().is_some_and(|b| b != current_nonce) {
                    // Somebody else wrote it meanwhile: the sender merges that in and tries again.
                    conflicts.push(json!({"index":seqs.len(),"sealed":serde_json::from_str::<Value>(current)?}));
                    seqs.push(Value::Null);
                    continue;
                }
            }
            seq += 1;
            stmt.execute(params![scope, coll, item, sealed, seq])?;
            seqs.push(json!(seq));
            if coll == "notes" {
                if w["forget"] == true {
                    self.db.execute(
                        "DELETE FROM history WHERE scope=? AND id=?",
                        [scope.as_str(), item],
                    )?;
                } else if !again {
                    keep_version(
                        self.db,
                        (&scope, item),
                        before,
                        (seq, &sealed),
                        &self.me.uid,
                    )?;
                }
            }
        }
        if conflicts.len() < seqs.len() {
            self.events
                .send(&readers.into_iter().collect::<Vec<_>>(), &[], "records");
        }
        Ok(json!({"seqs":seqs,"conflicts":conflicts}))
    }
    pub fn attachment(
        &self,
        method: &str,
        owner: &str,
        item: &str,
        part: &str,
        b: &Value,
    ) -> Result<Output> {
        id(item)?;
        ensure!(part == "meta" || digits(part, 4), bad(400, "invalid part"));
        let db = self.db;
        if method == "GET" {
            ensure!(
                db.has_row(
                    "SELECT 1 FROM attachments WHERE uid=? AND id=? AND part=?",
                    [owner, item, part]
                )?,
                bad(404, "no such attachment")
            );
            let body = fs::read(
                folder(&self.api.att, owner)?
                    .join(item)
                    .join(format!("{part}.json")),
            )?;
            return Ok(Output::Response(
                (
                    [
                        ("content-type", "application/json"),
                        // A shared file's "meta" is sealed again when the space gets a new key.
                        (
                            "cache-control",
                            if owner.starts_with("s:") && part == "meta" {
                                "no-store"
                            } else {
                                "private, max-age=31536000, immutable"
                            },
                        ),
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
            [owner],
            |r| r.get(0),
        )?;
        ensure!(
            used + data.len() <= 500 * 1024 * 1024,
            bad(507, "storage full")
        );
        save_part(db, &self.api.att, owner, item, part, &data)?;
        Ok(Output::Json(json!({"ok":true})))
    }
}
