// Firestore imports run under the user's ID token. Never replace an existing row.
use super::*;
use reqwest::header::{AUTHORIZATION, HeaderMap};
fn fields(v: &Value) -> Value {
    Value::Object(
        v.as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), decode(v)))
            .collect(),
    )
}
fn decode(v: &Value) -> Value {
    if let Some(m) = v.get("mapValue") {
        return fields(&m["fields"]);
    }
    if let Some(a) = v.get("arrayValue") {
        return Value::Array(
            a["values"]
                .as_array()
                .into_iter()
                .flatten()
                .map(decode)
                .collect(),
        );
    }
    if let Some(n) = v.get("integerValue") {
        return json!(string(n).parse::<i64>().ok());
    }
    for k in [
        "booleanValue",
        "stringValue",
        "bytesValue",
        "doubleValue",
        "timestampValue",
    ] {
        if let Some(x) = v.get(k) {
            return x.clone();
        }
    }
    Value::Null
}
fn parse(doc: &Value) -> Option<(String, Value)> {
    let key = doc["name"].as_str()?.rsplit('/').next()?;
    valid_id(key).then(|| (key.to_string(), fields(&doc["fields"])))
}
struct Import<'a> {
    api: &'a Api,
    me: &'a User,
    root: String,
    headers: HeaderMap,
}
impl Import<'_> {
    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.api.db()
    }
    fn progress(&self, p: u32) {
        self.api.events().imports.insert(self.me.uid.clone(), p);
    }
    async fn get(&self, path: &str) -> Result<Value> {
        let r = self
            .api
            .client
            .get(format!("{}/{path}", self.root))
            .headers(self.headers.clone())
            .send()
            .await?;
        if matches!(r.status().as_u16(), 403 | 404) {
            return Ok(Value::Null);
        }
        Ok(fields(
            &r.error_for_status()?.json::<Value>().await?["fields"],
        ))
    }
    async fn page(&self, path: &str, page: &str) -> Result<(Vec<(String, Value)>, String)> {
        let mut req = self
            .api
            .client
            .get(format!("{}/{path}", self.root))
            .headers(self.headers.clone())
            .query(&[("pageSize", "300")]);
        if !page.is_empty() {
            req = req.query(&[("pageToken", page)])
        }
        let r = req.send().await?;
        if matches!(r.status().as_u16(), 403 | 404) {
            return Ok(Default::default());
        }
        let body = r.error_for_status()?.json::<Value>().await?;
        Ok((
            body["documents"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(parse)
                .collect(),
            string(&body["nextPageToken"]).into(),
        ))
    }
    async fn query(&self, field: &str, v: &str) -> Result<Vec<(String, Value)>> {
        let filter =
            json!({"field":{"fieldPath":field},"op":"ARRAY_CONTAINS","value":{"stringValue":v}});
        let res=self.api.client.post(format!("{}:runQuery",self.root)).headers(self.headers.clone()).json(&json!({"structuredQuery":{"from":[{"collectionId":"spaces"}],"where":{"fieldFilter":filter}}})).send().await?;
        if matches!(res.status().as_u16(), 403 | 404) {
            return Ok(vec![]);
        }
        let result = res.error_for_status()?.json::<Vec<Value>>().await?;
        Ok(result
            .iter()
            .filter_map(|r| parse(&r["document"]))
            .collect())
    }
    async fn records(&self, path: &str, scope: &str, coll: &str) -> Result<()> {
        let mut page = String::new();
        loop {
            let (rows, next) = self.page(&format!("{path}/{coll}"), &page).await?;
            let mut db = self.db();
            let tx = db.transaction()?;
            if let Some(sid) = scope.strip_prefix("s:")
                && !space(&tx, sid)?
                    .is_some_and(|s| s.roles.is_none() && s.members.contains(&self.me.uid))
            {
                return Ok(());
            }
            let mut seq = next_seq(&tx)?;
            for (id, data) in rows {
                if !envelope(&data["sealed"]) {
                    continue;
                }
                seq += 1;
                tx.execute(
                    "INSERT OR IGNORE INTO records VALUES(?,?,?,?,?)",
                    params![scope, coll, id, data["sealed"], seq],
                )?;
            }
            tx.commit()?;
            if next.is_empty() {
                break;
            }
            page = next;
        }
        Ok(())
    }
    fn part(&self, item: &str, part: &str, v: &Value) -> Result<()> {
        let db = self.db();
        if envelope(v)
            && !db.has_row(
                "SELECT 1 FROM attachments WHERE uid=? AND id=? AND part=?",
                [self.me.uid.as_str(), item, part],
            )?
        {
            save_part(
                &db,
                &self.api.att,
                &self.me.uid,
                item,
                part,
                &v.to_string(),
                None,
            )?;
        }
        Ok(())
    }
    async fn attachments(&self) -> Result<()> {
        let path = format!("users/{}/attachments", self.me.uid);
        let mut page = String::new();
        loop {
            let (items, next) = self.page(&path, &page).await?;
            for (item, meta) in items {
                if !envelope(&meta["sealed"])
                    || self.db().has_row(
                        "SELECT 1 FROM attachments WHERE uid=? AND id=? AND part='meta'",
                        [&self.me.uid, &item],
                    )?
                {
                    continue;
                }
                let mut chunk = String::new();
                loop {
                    let (parts, next) = self.page(&format!("{path}/{item}/chunks"), &chunk).await?;
                    for (part, data) in parts {
                        if digits(&part, 4) {
                            self.part(&item, &part, &data["sealed"])?
                        }
                    }
                    if next.is_empty() {
                        break;
                    }
                    chunk = next;
                }
                self.part(&item, "meta", &meta["sealed"])?;
            }
            if next.is_empty() {
                break;
            }
            page = next;
        }
        Ok(())
    }
    async fn profile(&self, e: &str, mine: bool) -> Result<()> {
        if self
            .db()
            .has_row("SELECT 1 FROM profiles WHERE email=?", [e])?
        {
            return Ok(());
        }
        let encoded = percent_encoding::utf8_percent_encode(e, percent_encoding::NON_ALPHANUMERIC);
        let p = self.get(&format!("profiles/{encoded}")).await?;
        if valid_id(string(&p["uid"]))
            && (!mine || p["uid"] == self.me.uid)
            && string(&p["public_key"]).len() == 44
        {
            self.db().execute(
                "INSERT OR IGNORE INTO profiles VALUES(?,?,?,?)",
                params![
                    e,
                    string(&p["uid"]),
                    string(&p["public_key"]),
                    mine && self.me.verified
                ],
            )?;
        }
        Ok(())
    }
    async fn shared(&self, sid: String, data: Value) -> Result<()> {
        let s = {
            let mut db = self.db();
            let tx = db.transaction()?;
            let s = if let Some(s) = space(&tx, &sid)? {
                if s.roles.is_some() {
                    return Ok(());
                }
                s
            } else {
                let list = |key: &str| {
                    data[key]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .take(20)
                        .map(|s| {
                            if key == "members" {
                                s.to_string()
                            } else {
                                s.to_lowercase()
                            }
                        })
                        .collect::<Vec<String>>()
                };
                let mut modules = json!({});
                for k in &SHARED[..5] {
                    modules[k] = json!(data["modules"][k] == true);
                }
                let s = Space {
                    roles: None,
                    id: sid.clone(),
                    members: list("members"),
                    member_emails: list("member_emails"),
                    invited: list("invited"),
                    modules,
                    owner: string(&data["owner"]).into(),
                    name: data["name"]
                        .as_str()
                        .unwrap_or("Ortak alan")
                        .chars()
                        .take(80)
                        .collect(),
                    key_version: data["key_version"].as_i64().unwrap_or(1),
                };
                if s.members.len() != s.member_emails.len() {
                    return Ok(());
                }
                store_space(&tx, &s)?;
                s
            };
            tx.commit()?;
            s
        };
        let mut page = String::new();
        loop {
            let (keys, next) = self.page(&format!("spaces/{sid}/keys"), &page).await?;
            let db = self.db();
            let Some(current) = space(&db, &sid)? else {
                return Ok(());
            };
            if current.roles.is_some() {
                return Ok(());
            }
            for (uid, k) in keys {
                let e = string(&k["email"]).to_lowercase();
                if k["versions"].is_object()
                    && (current.members.contains(&uid)
                        || (uid == self.me.uid && current.invited.contains(&e)))
                {
                    db.execute(
                        "INSERT OR IGNORE INTO space_keys VALUES(?,?,?,?)",
                        params![sid, uid, e, k["versions"]],
                    )?;
                }
            }
            if next.is_empty() {
                break;
            }
            page = next;
        }
        if s.members.contains(&self.me.uid) {
            for c in &SHARED[..5] {
                self.records(&format!("spaces/{sid}"), &format!("s:{sid}"), c)
                    .await?;
            }
        }
        for e in s.member_emails.iter().chain(&s.invited) {
            self.profile(e, false).await?;
        }
        Ok(())
    }
    async fn copy(&self) -> Result<()> {
        let u = self.me;
        let scope = u.scope();
        let path = format!("users/{}", u.uid);
        self.progress(1);
        let cfg = self.get(&format!("{path}/encryption/config")).await?;
        if envelope(&cfg["verifier"]) {
            put_doc(
                &self.db(),
                &scope,
                "config",
                &json!({"verifier":cfg["verifier"]}),
                true,
            )?;
            let keys = self.get(&format!("{path}/encryption/keys")).await?;
            let mut clean = json!({});
            if keys["account"].is_string() {
                clean["account"] = keys["account"].clone()
            }
            if keys["password"].is_object() {
                clean["password"] = keys["password"].clone()
            }
            if clean != json!({}) {
                put_doc(&self.db(), &scope, "keys", &clean, true)?;
            }
            let identity = self.get(&format!("{path}/encryption/identity")).await?;
            if envelope(&identity["sealed"]) {
                put_doc(
                    &self.db(),
                    &scope,
                    "identity",
                    &json!({"sealed":identity["sealed"]}),
                    true,
                )?;
            }
            self.progress(5);
            for (i, c) in PRIVATE[..7].iter().enumerate() {
                self.records(&path, &scope, c).await?;
                self.progress(5 + (i as u32 + 1) * 45 / 7);
            }
            self.attachments().await?;
        }
        self.progress(70);
        if let Some(e) = &u.email {
            self.profile(e, true).await?
        }
        let mut spaces = self.query("members", &u.uid).await?;
        if let Some(e) = &u.email {
            spaces.extend(self.query("invited", e).await?)
        }
        for (sid, data) in spaces {
            self.shared(sid, data).await?;
        }
        self.progress(95);
        if u.admin()
            && let Some(list) = self.get("app_config/ai_access").await?["emails"].as_array()
        {
            put_doc(
                &self.db(),
                "app",
                "ai_access",
                &json!({"emails":list.iter().map(|e|string(e).to_lowercase()).collect::<Vec<_>>()}),
                true,
            )?;
        }
        Ok(())
    }
}
pub async fn run(api: Arc<Api>, me: User, token: String, app_check: Option<String>) {
    let result: Result<()> = async {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, format!("Bearer {token}").parse()?);
        if let Some(check) = app_check {
            headers.insert("X-Firebase-AppCheck", check.parse()?);
        }
        let host = env::var("FIRESTORE_URL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "https://firestore.googleapis.com".into());
        let root = format!(
            "{host}/v1/projects/{}/databases/(default)/documents",
            api.auth.project
        );
        Import {
            api: &api,
            me: &me,
            root,
            headers,
        }
        .copy()
        .await
    }
    .await;
    let ok = result.is_ok();
    if !ok {
        eprintln!("Firestore migration failed")
    }
    let _ = api.db().execute(
        "UPDATE users SET migrated=? WHERE uid=?",
        params![if ok { 1 } else { -1 }, me.uid],
    );
    let mut events = api.events();
    events.imports.remove(&me.uid);
    if ok {
        for kind in ["spaces", "records"] {
            events.send(std::slice::from_ref(&me.uid), &[], kind)
        }
    }
}
