use anyhow::{Result, anyhow, bail, ensure};
use axum::{
    Json, Router,
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
pub mod auth;
mod google;
mod live;
mod migrate;
mod play;
mod purchase;
pub mod push;
mod reclaim;
mod records;
mod spaces;
use auth::User;
use live::Live;
use records::*;
use spaces::*;

const PRIVATE: &[&str] = &[
    "notes",
    "shopping",
    "fridge",
    "expenses",
    "recipes",
    "captures",
    "plans",
    "counters",
    "habits",
    "budgets",
    "meals",
    "templates",
    "docs",
    "trash",
    "focus",
    "comments",
    "snoozes",
    "products",
    "layouts",
];
const SHARED: &[&str] = &[
    "notes", "shopping", "fridge", "expenses", "plans", "budgets", "meals", "docs",
];

/** Whether a space with these modules takes records of `coll`. Comments belong to its notes and plans. */
fn shares(modules: &Value, coll: &str) -> bool {
    if coll == "comments" {
        return modules["notes"] == true || modules["plans"] == true;
    }
    SHARED.contains(&coll) && modules[coll] == true
}

#[derive(Debug)]
struct Failure(u16, &'static str);
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.1)
    }
}
impl std::error::Error for Failure {}
fn bad(code: u16, msg: &'static str) -> anyhow::Error {
    Failure(code, msg).into()
}
fn valid_id(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
fn id(s: &str) -> Result<&str> {
    ensure!(valid_id(s), bad(400, "invalid id"));
    Ok(s)
}
fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn email(s: &str) -> Result<String> {
    let e = s.trim().to_lowercase();
    let (local, domain) = e.split_once('@').ok_or_else(|| bad(400, "invalid email"))?;
    ensure!(
        !local.is_empty()
            && !domain.contains('@')
            && !e.contains(char::is_whitespace)
            && e.len() <= 254
            && domain
                .split_once('.')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty()),
        bad(400, "invalid email")
    );
    Ok(e)
}

pub struct Api {
    db: Mutex<Connection>,
    live: Mutex<Live>,
    att: PathBuf,
    auth: auth::Verifier,
    client: reqwest::Client,
    push: Option<push::Sender>,
    play: Option<play::Shop>,
}
impl Api {
    /// A request that panicked rolled its transaction back, so the connection stays usable.
    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn events(&self) -> std::sync::MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn router(data: &Path, auth: auth::Verifier, push: Option<push::Sender>) -> Result<Router> {
        let att = data.join("attachments");
        fs::create_dir_all(&att)?;
        let db = Connection::open(data.join("reminote.db"))?;
        db.execute_batch(include_str!("schema.sql"))?;
        if !db.has_row(
            "SELECT 1 FROM pragma_table_info('attachments') WHERE name='payload'",
            [],
        )? {
            db.execute_batch("ALTER TABLE attachments ADD COLUMN payload INTEGER")?;
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let api = Arc::new(Self {
            db: Mutex::new(db),
            att,
            auth,
            client,
            push,
            play: play::Shop::load(),
            live: Mutex::default(),
        });
        play::watch(&api);
        let weak = Arc::downgrade(&api);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(25)).await;
                let Some(state) = weak.upgrade() else { break };
                state.events().clean();
            }
        });
        Ok(Router::new().fallback(handle).with_state(api))
    }
}
async fn handle(State(api): State<Arc<Api>>, r: Request) -> Response {
    let mut res = match request(api, r).await {
        Ok(response) => response,
        Err(e) => {
            let (code, msg) = if let Some(Failure(code, msg)) = e.downcast_ref() {
                (*code, *msg)
            } else {
                eprintln!("API error: {e}");
                (500, "server error")
            };
            (
                StatusCode::from_u16(code).unwrap(),
                Json(json!({"error":msg})),
            )
                .into_response()
        }
    };
    res.headers_mut()
        .entry("cache-control")
        .or_insert("no-store".parse().unwrap());
    res
}
async fn request(api: Arc<Api>, r: Request) -> Result<Response> {
    let method = r.method().to_string();
    let path = r.uri().path().to_owned();
    let query: HashMap<String, String> =
        url::form_urlencoded::parse(r.uri().query().unwrap_or_default().as_bytes())
            .into_owned()
            .collect();
    if path == "/api/health" {
        return Ok(Json(json!({"ok":true})).into_response());
    }
    if path == "/api/events" && method == "GET" {
        return api
            .events()
            .subscribe(query.get("t").map_or("", String::as_str));
    }
    if path == "/api/payments/events" && method == "POST" {
        return Ok(Json(purchase::receive(api, r).await?).into_response());
    }
    let token = r
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| bad(401, "sign in"))?
        .to_owned();
    let origin = r
        .headers()
        .get("origin")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let user = api.auth.verify(&token, &api.client).await?;
    ensure!(api.events().charge(&user.uid, 1.), bad(429, "slow down"));
    let data = axum::body::to_bytes(r.into_body(), 6 * 1024 * 1024)
        .await
        .map_err(|_| bad(413, "body too large"))?;
    let body: Value = if data.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&data).map_err(|_| bad(400, "invalid json"))?
    };
    let state = api.clone();
    let me = user.clone();
    let import = body["appCheck"].as_str().map(str::to_owned);
    let out=tokio::task::spawn_blocking(move||->Result<_>{
 let parts=path.strip_prefix("/api/").ok_or_else(||bad(404,"not found"))?.split('/').map(|s|percent_encoding::percent_decode_str(s).decode_utf8().map_err(|_|bad(400,"invalid path"))).collect::<Result<Vec<_>>>()?;
 let route=parts.iter().map(|p|p.as_ref()).collect::<Vec<_>>();
 let mut conn=state.db();
 let db=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
 db.execute("INSERT INTO users(uid,email,created) VALUES(?,?,strftime('%Y-%m-%dT%H:%M:%fZ','now')) ON CONFLICT(uid) DO UPDATE SET email=excluded.email WHERE email IS NOT excluded.email",params![me.uid,me.email])?;
 let mut live=state.events();
 let mut ctx=Context{db:&db,me:&me,api:&state,events:&mut live};
 let result=ctx.run(&method,&route,&body,query.get("c").map_or("",String::as_str))?;
 db.commit()?;
 Ok(result)
 }).await??;
    match out {
        Output::Json(v) => Ok(Json(v).into_response()),
        Output::Response(res) => Ok(res),
        Output::Import => {
            tokio::spawn(migrate::run(api, user, token, import));
            Ok(Json(json!({"started":true})).into_response())
        }
        // The reference is saved by now, so no payment can arrive for an unknown account.
        Output::Checkout(reference) => {
            Ok(Json(purchase::open(&api, &reference, origin).await?).into_response())
        }
        Output::Play(token) => Ok(Json(play::claim(&api, &user, &token).await?).into_response()),
        Output::Push(messages) => push::deliver(&api, messages).await,
    }
}
enum Output {
    Json(Value),
    Response(Response),
    Import,
    Checkout(String),
    Play(String),
    Push(Vec<Value>),
}
struct Context<'a> {
    db: &'a Connection,
    me: &'a User,
    events: &'a mut Live,
    api: &'a Api,
}
impl Context<'_> {
    fn run(&mut self, method: &str, path: &[&str], b: &Value, cursors: &str) -> Result<Output> {
        let db = self.db;
        let me = self.me;
        let uid = &me.uid;
        let scope = me.scope();
        let migrated = || {
            db.query_row("SELECT migrated FROM users WHERE uid=?", [uid], |r| {
                r.get::<_, i64>(0)
            })
        };
        let ai = || -> Result<bool> {
            Ok(me.verified
                && me.email.is_some()
                && doc(db, "app", "ai_access")?["emails"]
                    .as_array()
                    .is_some_and(|list| list.contains(&json!(me.email))))
        };
        let result = match (method, path) {
            ("GET", ["me"]) => {
                let ads = purchase::ads(db, uid, ai()?)?;
                json!({"uid":uid,"email":me.email,"migrated":migrated()?,"progress":self.events.imports.get(uid),"admin":me.admin(),"ai":ai()?,"offer":purchase::offer(me,&ads),"play":play::offer(self.api.play.as_ref(),me,&ads),"ads":ads})
            }
            ("POST", ["payments", "checkout"]) => {
                ensure!(self.events.charge(uid, 30.), bad(429, "slow down"));
                return Ok(Output::Checkout(purchase::begin(db, me, ai()?)?));
            }
            ("POST", ["payments", "play", "start"]) => {
                ensure!(self.events.charge(uid, 30.), bad(429, "slow down"));
                play::begin(self.api.play.as_ref(), db, me, ai()?)?
            }
            ("POST", ["payments", "play"]) => {
                ensure!(self.events.charge(uid, 10.), bad(429, "slow down"));
                return Ok(Output::Play(string(&b["token"]).into()));
            }
            ("POST", ["me", "migrate"]) => {
                if migrated()? == 1 || self.events.imports.contains_key(uid) {
                    json!({"started":false})
                } else {
                    db.execute("UPDATE users SET migrated=2 WHERE uid=?", [uid])?;
                    self.events.imports.insert(uid.clone(), 0);
                    return Ok(Output::Import);
                }
            }
            ("GET", ["me", "docs"]) => {
                json!({"config":doc(db,&scope,"config")?,"keys":doc(db,&scope,"keys")?,"identity":doc(db,&scope,"identity")?})
            }
            ("PUT", ["me", "docs", name]) => put_account(db, &scope, name, b)?,
            ("GET", ["sync"]) => sync(db, me, cursors)?,
            ("GET", ["note-preview", owner, item]) => self.note_preview(owner, item)?,
            ("GET", ["note-body", owner, item]) => self.note_body(owner, item)?,
            ("POST", ["note-heads"]) => self.note_heads(b)?,
            ("POST", ["write"]) => self.write(b)?,
            ("POST", ["file-lock"]) => {
                let (item, holder) = (id(string(&b["id"]))?, id(string(&b["holder"]))?);
                let scope = if b["space"].is_null() {
                    scope
                } else {
                    let s = self.member(string(&b["space"]))?;
                    ensure!(shares(&s.modules, "docs"), bad(403, "module not shared"));
                    s.authorize_write(db, uid, "docs", item)?;
                    format!("s:{}", s.id)
                };
                // Only files that exist: names made up by a client would fill the memory.
                ensure!(
                    db.has_row(
                        "SELECT 1 FROM records WHERE scope=? AND coll='docs' AND id=?",
                        [scope.as_str(), item]
                    )?,
                    bad(404, "no such file")
                );
                self.events
                    .lock(format!("{scope}|{item}"), me, holder, b["release"] == true)
            }
            ("GET", ["att"]) => attachments(db, uid)?,
            ("GET", ["attachment-scan"]) => reclaim::scan(db, &scope, uid)?,
            ("POST", ["attachment-credit"]) => reclaim::apply(db, &scope, uid, b)?,
            ("GET" | "PUT", ["att", item, part]) => {
                return self.attachment(method, uid, item, part, b);
            }
            ("GET", ["spaces", sid, "att"]) => {
                attachments(db, &format!("s:{}", self.member(sid)?.id))?
            }
            ("GET" | "PUT", ["spaces", sid, "att", item, part]) => {
                let s = self.member(sid)?;
                if method == "PUT" {
                    s.authorize_write(db, uid, "docs", item)?;
                }
                ensure!(
                    method == "GET"
                        || shares(&s.modules, "notes")
                        || shares(&s.modules, "plans")
                        || shares(&s.modules, "docs"),
                    bad(403, "module not shared")
                );
                return self.attachment(method, &format!("s:{}", s.id), item, part, b);
            }
            ("GET", ["history", place, item]) => self.history(place, id(item)?, cursors)?,
            ("GET", ["history", "docs", place, item]) => {
                self.history(place, &format!("docs:{}", id(item)?), cursors)?
            }
            ("GET", ["state"]) => self.space_state()?,
            (_, ["spaces", ..]) => self.spaces(method, &path[1..], b)?,
            ("PUT", ["profile"]) => profile(db, me, b)?,
            ("GET", ["profiles", e]) => {
                ensure!(self.events.charge(uid, 5.), bad(429, "slow down"));
                db.query_row(
                    "SELECT uid,public_key FROM profiles WHERE email=?",
                    [email(e)?],
                    |r| Ok(json!({"uid":r.get::<_,String>(0)?,"public_key":r.get::<_,String>(1)?})),
                )
                .optional()?
                .ok_or_else(|| bad(404, "no profile"))?
            }
            ("GET" | "PUT", ["admin", "ai-access"]) => {
                ensure!(me.admin(), bad(403, "admin only"));
                if method == "PUT" {
                    let mut list = b["emails"]
                        .as_array()
                        .filter(|v| v.len() <= 200)
                        .ok_or_else(|| bad(400, "invalid list"))?
                        .iter()
                        .map(|v| email(string(v)))
                        .collect::<Result<Vec<_>>>()?;
                    list.sort();
                    list.dedup();
                    put_doc(db, "app", "ai_access", &json!({"emails":list}), false)?;
                }
                let d = doc(db, "app", "ai_access")?;
                if d.is_null() { json!({"emails":[]}) } else { d }
            }
            ("GET", ["auth", "ai"]) => {
                ensure!(
                    ai()? && self.events.charge(uid, 10.),
                    bad(403, "not allowed")
                );
                return Ok(Output::Response(StatusCode::NO_CONTENT.into_response()));
            }
            ("PUT" | "DELETE", ["push", "token"]) => self.push_token(method, b)?,
            ("POST", ["notify"]) => return self.notify(b),
            ("POST", ["events", "ticket"]) => json!({"ticket":self.events.ticket(me)}),
            _ => bail!(bad(404, "not found")),
        };
        Ok(Output::Json(result))
    }
}

trait HasRow {
    fn has_row(&self, sql: &str, params: impl rusqlite::Params) -> rusqlite::Result<bool>;
}
impl HasRow for Connection {
    fn has_row(&self, sql: &str, params: impl rusqlite::Params) -> rusqlite::Result<bool> {
        self.prepare_cached(sql)?.exists(params)
    }
}
