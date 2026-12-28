use super::*;
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize)]
pub struct Space {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub members: Vec<String>,
    pub member_emails: Vec<String>,
    pub invited: Vec<String>,
    pub modules: Value,
    pub key_version: i64,
    // Only dedicated document spaces have roles. Older spaces retain their existing semantics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roles: Option<std::collections::BTreeMap<String, String>>,
}
impl Space {
    pub fn authorize_write(
        &self,
        db: &Connection,
        uid: &str,
        coll: &str,
        item: &str,
    ) -> Result<()> {
        let Some(roles) = &self.roles else {
            return Ok(());
        };
        if self.owner == uid {
            return Ok(());
        }
        let role = self
            .members
            .iter()
            .position(|m| m == uid)
            .and_then(|i| self.member_emails.get(i))
            .and_then(|e| roles.get(e))
            .map(String::as_str);
        if role == Some("comment") && coll == "comments" {
            ensure!(
                !db.has_row(
                    "SELECT 1 FROM records WHERE scope=? AND coll='comments' AND id=?",
                    params![format!("s:{}", self.id), item]
                )?,
                bad(403, "comments are append only")
            );
            return Ok(());
        }
        ensure!(role == Some("edit"), bad(403, "read only"));
        Ok(())
    }
}
fn modules(m: &Value) -> Result<Value> {
    let mut out = json!({});
    for (key, v) in m.as_object().ok_or_else(|| bad(400, "invalid modules"))? {
        ensure!(SHARED.contains(&key.as_str()), bad(400, "invalid modules"));
        out[key] = json!(v == true);
    }
    Ok(out)
}
fn name(s: &Value) -> Result<String> {
    let s = string(s).trim();
    ensure!(
        (1..=80).contains(&s.encode_utf16().count()),
        bad(400, "invalid name")
    );
    Ok(s.into())
}
fn versions(v: &Value) -> Result<&serde_json::Map<String, Value>> {
    let map = v.as_object().ok_or_else(|| bad(400, "invalid versions"))?;
    for (k, v) in map {
        ensure!(
            digits(k, 6) && v.is_object() && v.to_string().len() <= 2000,
            bad(400, "invalid versions")
        )
    }
    Ok(map)
}
pub fn profile(db: &Connection, u: &User, b: &Value) -> Result<Value> {
    let e = u
        .email
        .as_deref()
        .ok_or_else(|| bad(400, "account has no email"))?;
    let key = string(&b["public_key"]);
    ensure!(key.len() == 44, bad(400, "invalid key"));
    ensure!(
        u.verified
            || !db.has_row(
                "SELECT 1 FROM profiles WHERE email=? AND uid<>? AND verified=1",
                [e, &u.uid]
            )?,
        bad(409, "email taken")
    );
    db.execute(
        "INSERT OR REPLACE INTO profiles VALUES(?,?,?,?)",
        params![e, u.uid, key, u.verified],
    )?;
    Ok(json!({"ok":true}))
}
pub fn spaces_of(db: &Connection, who: &str) -> Result<Vec<Space>> {
    let mut q = db.prepare_cached(
        "SELECT s.data FROM space_people p JOIN spaces s ON p.sid=s.id WHERE p.who=?",
    )?;
    q.query_map([who], |r| r.get::<_, String>(0))?
        .map(|s| Ok(serde_json::from_str(&s?)?))
        .collect()
}
pub fn space(db: &Connection, sid: &str) -> Result<Option<Space>> {
    let data: Option<String> = db
        .query_row("SELECT data FROM spaces WHERE id=?", [id(sid)?], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(data.map(|s| serde_json::from_str(&s)).transpose()?)
}
pub fn store_space(db: &Connection, s: &Space) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO spaces VALUES(?,?)",
        params![s.id, serde_json::to_string(s)?],
    )?;
    db.execute("DELETE FROM space_people WHERE sid=?", [&s.id])?;
    for who in s
        .members
        .iter()
        .cloned()
        .chain(s.invited.iter().map(|e| format!("@{e}")))
    {
        db.execute(
            "INSERT OR IGNORE INTO space_people VALUES(?,?)",
            [&s.id, &who],
        )?;
    }
    Ok(())
}
fn key(db: &Connection, sid: &str, uid: &str) -> Result<Option<Value>> {
    Ok(db
        .query_row(
            "SELECT versions FROM space_keys WHERE sid=? AND uid=?",
            [sid, uid],
            |r| r.get(0),
        )
        .optional()?)
}
impl Context<'_> {
    pub fn space_state(&self) -> Result<Value> {
        let mine = spaces_of(self.db, &self.me.uid)?;
        let mut invitations = if let Some(e) = &self.me.email {
            spaces_of(self.db, &format!("@{e}"))?
        } else {
            vec![]
        };
        invitations.retain(|s| {
            (s.roles.is_none() || self.me.verified) && !s.members.contains(&self.me.uid)
        });
        let mut keys = json!({});
        for s in mine.iter().chain(&invitations) {
            if let Some(k) = key(self.db, &s.id, &self.me.uid)? {
                keys[&s.id] = k
            }
        }
        Ok(json!({"spaces":mine,"invitations":invitations,"keys":keys}))
    }
    pub fn member(&self, sid: &str) -> Result<Space> {
        let s = space(self.db, sid)?.ok_or_else(|| bad(404, "no such space"))?;
        ensure!(s.members.contains(&self.me.uid), bad(403, "not a member"));
        Ok(s)
    }
    pub fn spaces(&mut self, method: &str, p: &[&str], b: &Value) -> Result<Value> {
        let db = self.db;
        let uid = &self.me.uid;
        let ok = json!({"ok":true});
        if p.is_empty() && method == "POST" {
            let email = self
                .me
                .email
                .clone()
                .ok_or_else(|| bad(400, "account has no email"))?;
            let sid = id(string(&b["id"]))?;
            ensure!(space(db, sid)?.is_none(), bad(409, "exists"));
            ensure!(
                spaces_of(db, uid)?
                    .iter()
                    .filter(|s| s.owner == *uid)
                    .count()
                    < 20,
                bad(429, "too many spaces")
            );
            let s = Space {
                id: sid.into(),
                name: name(&b["name"])?,
                owner: uid.clone(),
                members: vec![uid.clone()],
                member_emails: vec![email.clone()],
                invited: vec![],
                roles: (b["file_share"] == true).then(Default::default),
                modules: if b["file_share"] == true {
                    json!({"docs":true})
                } else if b["modules"].is_null() {
                    json!({})
                } else {
                    modules(&b["modules"])?
                },
                key_version: 1,
            };
            versions(&b["versions"])?;
            store_space(db, &s)?;
            db.execute(
                "INSERT INTO space_keys VALUES(?,?,?,?)",
                params![sid, uid, email, b["versions"]],
            )?;
            self.events.send(&s.members, &[], "spaces");
            return Ok(json!(s));
        }
        let (sid, tail) = p.split_first().ok_or_else(|| bad(404, "not found"))?;
        let mut s = space(db, sid)?.ok_or_else(|| bad(404, "no such space"))?;
        let mut users = s.members.clone();
        let mut emails = s.invited.clone();
        let owner = &s.owner == uid;
        let member = s.members.iter().position(|m| m == uid);
        if !matches!(
            (method, tail),
            ("POST", ["accept" | "decline"]) | ("DELETE", ["keys", _])
        ) {
            ensure!(member.is_some(), bad(403, "not a member"))
        }
        if matches!(
            (method, tail),
            ("PATCH" | "DELETE", []) | ("POST", ["remove"])
        ) {
            ensure!(owner, bad(403, "owner only"))
        }
        if s.roles.is_some()
            && matches!(
                (method, tail),
                ("POST", ["invite" | "withdraw"]) | ("PUT", ["keys", _])
            )
        {
            ensure!(owner, bad(403, "owner only"));
        }
        let mut result = None;
        match (method, tail) {
            ("PATCH", []) => {
                if let Some(n) = b.get("name") {
                    s.name = name(n)?
                }
                if let Some(m) = b.get("modules") {
                    ensure!(s.roles.is_none(), bad(403, "fixed modules"));
                    s.modules = modules(m)?
                }
            }
            ("DELETE", []) => {
                db.execute("DELETE FROM space_people WHERE sid=?", [sid])?;
                db.execute("DELETE FROM space_keys WHERE sid=?", [sid])?;
                db.execute("DELETE FROM spaces WHERE id=?", [sid])?;
                let scope = format!("s:{sid}");
                db.execute("DELETE FROM records WHERE scope=?", [&scope])?;
                db.execute("DELETE FROM history WHERE scope=?", [&scope])?;
                db.execute("DELETE FROM attachments WHERE uid=?", [&scope])?;
                let files = folder(&self.api.att, &scope)?;
                if files.exists() {
                    fs::remove_dir_all(files)?;
                }
                self.events.send(&users, &emails, "spaces");
                return Ok(ok);
            }
            ("POST", ["invite"]) => {
                let e = email(string(&b["email"]))?;
                if s.member_emails.contains(&e) || s.invited.contains(&e) {
                    return Ok(json!(s));
                }
                ensure!(
                    s.invited.len() < 20 && s.members.len() < 20,
                    bad(400, "space is full")
                );
                if let Some(roles) = &mut s.roles {
                    let role = b["role"].as_str().unwrap_or("view");
                    ensure!(
                        matches!(role, "view" | "comment" | "edit"),
                        bad(400, "invalid role")
                    );
                    roles.insert(e.clone(), role.into());
                }
                s.invited.push(e)
            }
            ("POST", ["withdraw"]) => {
                let e = email(string(&b["email"]))?;
                if s.invited.contains(&e) {
                    if let Some(roles) = &mut s.roles {
                        roles.remove(&e);
                    }
                }
                s.invited.retain(|x| x != &e);
            }
            ("POST", ["accept" | "decline"]) => {
                let e = self
                    .me
                    .email
                    .as_ref()
                    .filter(|e| s.invited.contains(e))
                    .ok_or_else(|| bad(403, "not invited"))?;
                ensure!(
                    s.roles.is_none() || self.me.verified,
                    bad(403, "verify email")
                );
                s.invited.retain(|x| x != e);
                if tail[0] == "decline" {
                    if let Some(roles) = &mut s.roles {
                        roles.remove(e);
                    }
                    db.execute("DELETE FROM space_keys WHERE sid=? AND uid=?", [*sid, uid])?;
                    result = Some(ok)
                } else if member.is_none() {
                    ensure!(s.members.len() < 20, bad(400, "space is full"));
                    s.members.push(uid.clone());
                    s.member_emails.push(e.clone());
                }
            }
            ("POST", ["remove" | "leave"]) => {
                let target = if tail[0] == "remove" {
                    let version = b["key_version"].as_i64().unwrap_or_default();
                    ensure!(version > s.key_version, bad(400, "invalid key version"));
                    s.key_version = version;
                    string(&b["uid"])
                } else {
                    result = Some(ok);
                    uid
                };
                let i = s
                    .members
                    .iter()
                    .position(|m| m == target && m != &s.owner)
                    .ok_or_else(|| bad(400, "not removable"))?;
                s.members.remove(i);
                let removed = s.member_emails.remove(i);
                if let Some(roles) = &mut s.roles {
                    roles.remove(&removed);
                }
                db.execute(
                    "DELETE FROM space_keys WHERE sid=? AND uid=?",
                    [*sid, target],
                )?;
            }
            ("GET", ["keys"]) => {
                let mut q = db.prepare("SELECT uid,versions FROM space_keys WHERE sid=?")?;
                let mut rows = q.query([sid])?;
                let mut map = json!({});
                while let Some(row) = rows.next()? {
                    let v: Value = row.get(1)?;
                    let mut held = v
                        .as_object()
                        .into_iter()
                        .flat_map(|m| m.keys())
                        .filter_map(|k| k.parse::<u32>().ok())
                        .collect::<Vec<_>>();
                    held.sort_unstable();
                    map[row.get::<_, String>(0)?] = json!(held);
                }
                return Ok(map);
            }
            ("PUT", ["keys", target]) => {
                id(target)?;
                let e = email(string(&b["email"]))?;
                let match_member = s
                    .members
                    .iter()
                    .zip(&s.member_emails)
                    .any(|(m, email)| m == target && *email == e);
                ensure!(
                    match_member
                        || s.invited.contains(&e)
                            && db.has_row(
                                "SELECT 1 FROM profiles WHERE email=? AND uid=?",
                                [e.as_str(), *target]
                            )?,
                    bad(403, "not a member or invited")
                );
                if s.roles.is_some() {
                    ensure!(
                        match_member
                            && db.has_row(
                                "SELECT 1 FROM profiles WHERE email=? AND uid=? AND verified=1",
                                [e.as_str(), *target]
                            )?,
                        bad(403, "verified member required")
                    );
                }
                let mut merged = key(db, sid, target)?.unwrap_or(json!({}));
                for (k, v) in versions(&b["versions"])? {
                    merged[k] = v.clone()
                }
                db.execute(
                    "INSERT OR REPLACE INTO space_keys VALUES(?,?,?,?)",
                    params![sid, target, e, merged],
                )?;
                self.events.send(&[target.to_string()], &[], "spaces");
                return Ok(ok);
            }
            ("DELETE", ["keys", target]) => {
                ensure!(owner || uid == target, bad(403, "not allowed"));
                db.execute(
                    "DELETE FROM space_keys WHERE sid=? AND uid=?",
                    [*sid, *target],
                )?;
                return Ok(ok);
            }
            _ => bail!(bad(404, "not found")),
        }
        store_space(db, &s)?;
        users.extend(s.members.clone());
        emails.extend(s.invited.clone());
        self.events.send(&users, &emails, "spaces");
        Ok(result.unwrap_or_else(|| json!(s)))
    }
}
