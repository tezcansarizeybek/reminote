use super::*;
use std::io::Write;
pub enum Sender {
    Google {
        project: String,
        account: google::Account,
    },
    Fixture(Mutex<fs::File>),
}
impl Sender {
    pub fn load(path: String) -> Result<Self> {
        let v: Value = serde_json::from_slice(&fs::read(path)?)?;
        Ok(Self::Google {
            project: id(string(&v["project_id"]))?.into(),
            account: google::Account::new(
                &v,
                "https://www.googleapis.com/auth/firebase.messaging",
                google::TOKENS.into(),
            )?,
        })
    }
    async fn send(&self, client: &reqwest::Client, p: Value) -> Result<bool> {
        let Self::Google { project, account } = self else {
            if let Self::Fixture(file) = self {
                writeln!(file.lock().unwrap(), "{p}")?
            }
            return Ok(!string(&p["token"]).starts_with("gone"));
        };
        let token = account.token(client).await?;
        let msg = json!({"message":{"token":p["token"],"notification":{"title":p["title"],"body":p["body"]},"data":{"href":p["href"]},"android":{"priority":"high","notification":{"channel_id":p["channel"],"icon":"ic_stat_reminote","color":"#2F6B4F"}}}});
        let res = client
            .post(format!(
                "https://fcm.googleapis.com/v1/projects/{project}/messages:send"
            ))
            .bearer_auth(token)
            .json(&msg)
            .send()
            .await?;
        if res.status().is_success() {
            return Ok(true);
        }
        if res.status() == 401 {
            account.forget().await;
        }
        if res.status() == 404 || res.text().await?.contains("UNREGISTERED") {
            return Ok(false);
        }
        bail!("push delivery failed")
    }
}
pub(super) async fn deliver(api: &Arc<Api>, messages: Vec<Value>) -> Result<Response> {
    let mut sent = 0;
    let mut jobs = tokio::task::JoinSet::new();
    for p in messages {
        let state = api.clone();
        jobs.spawn(async move {
            let token = string(&p["token"]).to_owned();
            match state.push.as_ref().unwrap().send(&state.client, p).await {
                Ok(true) => true,
                Ok(false) => {
                    let _ = state
                        .db()
                        .execute("DELETE FROM push_tokens WHERE token=?", [token]);
                    false
                }
                Err(_) => false,
            }
        });
    }
    while let Some(result) = jobs.join_next().await {
        if result? {
            sent += 1
        }
    }
    Ok(Json(json!({"enabled":api.push.is_some(),"sent":sent})).into_response())
}
impl Context<'_> {
    pub fn push_token(&self, method: &str, b: &Value) -> Result<Value> {
        let uid = &self.me.uid;
        let token = string(&b["token"]);
        if method == "DELETE" {
            self.db.execute(
                "DELETE FROM push_tokens WHERE token=? AND uid=?",
                [token, uid],
            )?;
            return Ok(json!({"ok":true}));
        }
        ensure!(
            (20..=4096).contains(&token.len())
                && token
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_:.-".contains(c)),
            bad(400, "invalid token")
        );
        let locale = string(&b["locale"]);
        let locale = if (2..=10).contains(&locale.len())
            && locale.chars().all(|c| c.is_ascii_alphabetic() || c == '-')
        {
            locale
        } else {
            "en"
        };
        ensure!(
            self.db
                .query_row("SELECT COUNT(*) FROM push_tokens WHERE uid=?", [uid], |r| r
                    .get::<_, usize>(0))?
                < 20,
            bad(429, "too many devices")
        );
        self.db.execute(
            "INSERT OR REPLACE INTO push_tokens VALUES(?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            [token, uid, locale],
        )?;
        Ok(json!({"ok":true,"enabled":self.api.push.is_some()}))
    }
    pub fn notify(&mut self, b: &Value) -> Result<Output> {
        let (words, href, channel) = match string(&b["kind"]) {
            "assigned" => (include_str!("assigned.json"), "#/agenda", "assignments"),
            "mentioned" => (include_str!("mentioned.json"), "#/mentions", "mentions"),
            _ => return Err(bad(400, "unknown kind")),
        };
        let s = self.member(string(&b["space"]))?;
        let targets = b["uids"]
            .as_array()
            .filter(|l| l.len() <= 50)
            .ok_or_else(|| bad(400, "invalid list"))?
            .iter()
            .filter_map(Value::as_str)
            .filter(|u| *u != self.me.uid)
            .collect::<HashSet<_>>();
        ensure!(
            targets.iter().all(|t| s.members.iter().any(|u| u == t)),
            bad(403, "not a member")
        );
        self.events.notify(&self.me.uid, targets.len())?;
        let mut list = Vec::new();
        if self.api.push.is_some() {
            let words: Value = serde_json::from_str(words)?;
            for uid in targets {
                let mut q = self
                    .db
                    .prepare("SELECT token,locale FROM push_tokens WHERE uid=?")?;
                let mut rows = q.query([uid])?;
                while let Some(r) = rows.next()? {
                    let locale: String = r.get(1)?;
                    let text = words
                        .get(&locale)
                        .or_else(|| words.get(locale.split('-').next()?))
                        .unwrap_or(&words["en"]);
                    let body = string(&text["body"])
                        .replace("{who}", self.me.email.as_deref().unwrap_or("?"))
                        .replace("{space}", &s.name);
                    list.push(json!({"title":text["title"],"token":r.get::<_,String>(0)?,"body":body,"href":href,"channel":channel}));
                }
            }
        }
        Ok(Output::Push(list))
    }
}
