//! Records here and on the server. A record saved here shows at once and waits in the outbox; [`Client::pull`]
//! sends what waits and then fetches everything that changed since the last look.
use crate::{
    Client, Doc, Error, Result, head, merge, new_id, now,
    spaces::Listed,
    store::{Sealed, Write},
    text,
};
use reminote_vault::{
    Cipher, Envelope, Identity, Member, SpaceWrap, generate_identity, unwrap_space_key,
};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
};

const MAX_BATCH_BYTES: usize = 3_000_000;
/// Records that are not kept in the trash when they are removed.
const NOT_TRASHED: [&str; 4] = ["trash", "captures", "comments", "snoozes"];

/// Where a record lives: with this account alone, or in a shared space.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Private,
    Space(String),
}
impl From<Option<String>> for Place {
    fn from(space: Option<String>) -> Self {
        space.map_or(Self::Private, Self::Space)
    }
}
impl Place {
    fn of(scope: &str) -> Self {
        scope
            .strip_prefix("s:")
            .map_or(Self::Private, |s| Self::Space(s.into()))
    }
    fn from_value(v: &Value) -> Self {
        v.as_str()
            .filter(|s| !s.is_empty())
            .map_or(Self::Private, |s| Self::Space(s.into()))
    }
    fn value(&self) -> Value {
        match self {
            Self::Private => Value::Null,
            Self::Space(s) => json!(s),
        }
    }
    /// Its name in a write.
    fn wire(&self) -> &str {
        match self {
            Self::Private => "me",
            Self::Space(s) => s,
        }
    }
    fn from_wire(s: &str) -> Self {
        if s == "me" {
            Self::Private
        } else {
            Self::Space(s.into())
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    View,
    Comment,
    Edit,
}
/// A shared space this account can open.
#[derive(Clone)]
pub struct Space {
    pub id: String,
    pub name: String,
    /// Only for shared files; None lets every member write.
    pub role: Option<Role>,
    /// Account and address of everyone in it.
    pub members: Vec<(String, String)>,
    modules: Value,
    version: u32,
    pub(crate) ciphers: BTreeMap<u32, Rc<Cipher>>,
    /// What the ciphers are made of, to wrap it for others.
    pub(crate) keys: BTreeMap<u32, String>,
}
impl Space {
    pub fn shares(&self, coll: &str) -> bool {
        if coll == "comments" {
            return self.role.is_some()
                || self.modules["notes"] == true
                || self.modules["plans"] == true;
        }
        self.modules[coll] == true
    }
    /// Whether records of this kind can be put into it now.
    pub fn takes(&self, coll: &str) -> bool {
        self.shares(coll) && self.current().is_some()
    }
    /// The key new things are sealed with; a new member waits for it.
    pub(crate) fn current(&self) -> Option<&Rc<Cipher>> {
        self.ciphers.get(&self.version)
    }
}
type Key = (String, String, String);
#[derive(Default)]
pub(crate) struct State {
    docs: HashMap<String, BTreeMap<(String, String), Doc>>,
    /// How many writes of a record wait. The server's older copies must not replace those records.
    pending: HashMap<Key, usize>,
    /// What the server is known to have of the records being written.
    bases: HashMap<Key, Value>,
    /// Records the server refused, by their place, until one is accepted there.
    refused: HashSet<Key>,
    pub(crate) spaces: BTreeMap<String, Space>,
    pub(crate) listed: Vec<Listed>,
    pub(crate) invitations: Vec<Listed>,
    /// The files each place is known to have, and those this account cannot find.
    pub(crate) files: HashMap<Place, HashSet<String>>,
    pub(crate) lost: HashSet<(Place, String)>,
    /// This device has had everything at least once.
    pub(crate) ready: bool,
}
type Waiting = (i64, Write);

fn merges(coll: &str) -> bool {
    matches!(coll, "notes" | "docs")
}
/// Without the fields that are only for this device.
fn stored(record: &Doc) -> Doc {
    record
        .iter()
        .filter(|(k, _)| !k.starts_with('_'))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}
fn words<'a>(d: &'a Doc, key: &str) -> &'a str {
    d.get(key).and_then(Value::as_str).unwrap_or_default()
}
fn normalize(coll: &str, id: &str, place: &Place, mut d: Doc) -> Doc {
    d.insert("id".into(), id.into());
    d.insert("_space".into(), place.value());
    for key in ["created_at", "updated_at"] {
        if !d.get(key).is_some_and(Value::is_string) {
            d.insert(key.into(), "1970-01-01T00:00:00.000Z".into());
        }
    }
    if coll == "notes" {
        for key in ["title", "content"] {
            if !d.get(key).is_some_and(Value::is_string) {
                d.insert(key.into(), "".into());
            }
        }
        let kind = if d.get("kind") == Some(&json!("todo")) {
            "todo"
        } else {
            "note"
        };
        d.insert("kind".into(), kind.into());
        for key in ["is_done", "is_pinned", "has_audio"] {
            let on = d.get(key) == Some(&Value::Bool(true));
            d.insert(key.into(), on.into());
        }
        if !d.get("due_at").is_some_and(Value::is_string) {
            d.insert("due_at".into(), Value::Null);
        }
        if !d.get("tags").is_some_and(Value::is_array) {
            d.insert("tags".into(), json!([]));
        }
    }
    d
}
/// The name of a deleted record in the trash, as in web/src/backup-logic.ts.
fn trash_label(d: &Doc) -> String {
    let short = |s: &str| text::start(s, 120).to_owned();
    for key in [
        "path",
        "title",
        "name",
        "label",
        "text",
        "item",
        "description",
        "note",
    ] {
        let v = text::trim(words(d, key));
        if !v.is_empty() {
            return short(v);
        }
    }
    for key in ["content", "notes"] {
        if let Some(line) = words(d, key)
            .split('\n')
            .map(text::trim)
            .find(|l| !l.is_empty())
        {
            return short(line);
        }
    }
    d.get("amount")
        .filter(|a| a.is_number())
        .map(Value::to_string)
        .unwrap_or_default()
}
fn nonce(sealed: &Value) -> Option<&str> {
    sealed["nonce"].as_str()
}
/// What goes to the server: `base` only as the nonce that names that copy.
pub(crate) fn outgoing(w: &Write, base: Option<&Value>) -> Value {
    let mut out = json!({"scope": w.scope, "coll": w.coll, "id": w.id, "sealed": w.sealed});
    if let Some(head) = &w.head {
        out["head"] = head.clone();
        if let Some(preview) = &w.preview {
            out["preview"] = preview.clone();
        }
    }
    if let Some(base) = base.and_then(nonce) {
        out["base"] = base.into();
    }
    if w.forget {
        out["forget"] = true.into();
    }
    if w.text {
        out["text"] = true.into();
    }
    out
}
struct Busy<'a>(&'a std::cell::Cell<bool>);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

// Reading and saving

impl Client {
    fn scope(&self, place: &Place) -> Result<String> {
        Ok(match place {
            Place::Private => format!("u:{}", self.uid()?),
            Place::Space(s) => format!("s:{s}"),
        })
    }
    pub(crate) fn path(&self, place: &Place, coll: &str, id: &str) -> Result<String> {
        Ok(match place {
            Place::Private => format!("users/{}/{coll}/{id}", self.uid()?),
            Place::Space(s) => format!("spaces/{s}/{coll}/{id}"),
        })
    }
    /// The opened document; None when it is deleted or cannot be opened (yet).
    pub(crate) fn open(&self, place: &Place, coll: &str, id: &str, sealed: &Value) -> Option<Doc> {
        let path = self.path(place, coll, id).ok()?;
        let e: Envelope = serde_json::from_value(sealed.clone()).ok()?;
        let mut payload: Value = match place {
            Place::Private => self.cipher().ok()?.open(&e, &path).ok()?,
            // Newest key first: records not yet sealed again after a change of keys open with an older one.
            Place::Space(s) => {
                let ciphers = self.state.borrow().spaces.get(s)?.ciphers.clone();
                ciphers
                    .values()
                    .rev()
                    .find_map(|c| c.open(&e, &path).ok())?
            }
        };
        if payload["deleted"] == true {
            return None;
        }
        match payload["document"].take() {
            Value::Object(d) => Some(normalize(coll, id, place, d)),
            _ => None,
        }
    }
    fn show(&self, r: &Sealed) {
        let doc = self.open(&Place::of(&r.scope), &r.coll, &r.id, &r.sealed);
        self.place_doc(&r.coll, (r.scope.clone(), r.id.clone()), doc);
    }
    fn place_doc(&self, coll: &str, at: (String, String), doc: Option<Doc>) {
        let mut state = self.state.borrow_mut();
        let docs = state.docs.entry(coll.into()).or_default();
        match doc {
            Some(d) => docs.insert(at, d),
            None => docs.remove(&at),
        };
    }
    /// Reads this device's copy; the encryption has to be open.
    pub(crate) fn load(&self) -> Result<()> {
        let waiting = self.store.waiting()?;
        {
            let mut state = self.state.borrow_mut();
            (state.docs, state.pending, state.bases) = Default::default();
            for (_, w) in waiting {
                let key = (
                    if w.scope == "me" {
                        format!("u:{}", self.uid()?)
                    } else {
                        format!("s:{}", w.scope)
                    },
                    w.coll,
                    w.id,
                );
                *state.pending.entry(key.clone()).or_default() += 1;
                if let Some(base) = w.base {
                    state.bases.insert(key, base);
                }
            }
        }
        for r in self.store.records()? {
            self.show(&r);
        }
        let own = self.scope(&Place::Private)?;
        let ready = self
            .store
            .cursors()?
            .iter()
            .any(|(s, seq)| *s == own && *seq > 0);
        self.state.borrow_mut().ready = ready;
        self.changed();
        Ok(())
    }
    /// True once this device has (or had) everything; before that, an empty list says nothing.
    pub fn is_ready(&self) -> bool {
        self.state.borrow().ready
    }
    /// The records of a collection, private ones and those of every space that shares it.
    pub fn records(&self, coll: &str) -> Vec<Doc> {
        let state = self.state.borrow();
        // A record moving between spaces can briefly exist in both: the newest copy counts.
        let mut by_id: BTreeMap<&str, &Doc> = BTreeMap::new();
        for ((scope, id), d) in state.docs.get(coll).into_iter().flatten() {
            if let Place::Space(s) = Place::of(scope)
                && !state.spaces.get(&s).is_some_and(|s| s.shares(coll))
            {
                continue;
            }
            let seen = by_id.entry(id).or_insert(d);
            if words(d, "updated_at") > words(seen, "updated_at") {
                *seen = d;
            }
        }
        by_id.into_values().cloned().collect()
    }
    pub fn record(&self, coll: &str, id: &str) -> Option<Doc> {
        self.records(coll)
            .into_iter()
            .find(|d| words(d, "id") == id)
    }
    pub fn spaces(&self) -> Vec<Space> {
        self.state.borrow().spaces.values().cloned().collect()
    }
    /// How many changes are only on this device.
    pub fn unsent(&self) -> Result<usize> {
        Ok(self.store.waiting()?.len())
    }
    /// Saves a record at `to`. One that was read elsewhere is moved there. It is on this device when this
    /// returns; `pull` sends it.
    pub fn save(&self, coll: &str, mut record: Doc, to: &Place) -> Result<String> {
        let time = now();
        let from = record.get("_space").map(Place::from_value);
        let id = match words(&record, "id") {
            "" => new_id()?,
            id => id.to_owned(),
        };
        record.insert("id".into(), id.clone().into());
        if words(&record, "created_at").is_empty() {
            record.insert("created_at".into(), time.clone().into());
        }
        record.insert("updated_at".into(), time.into());
        self.write(coll, &id, Some(&stored(&record)), to, Extra::default())?;
        if let Some(from) = from.filter(|f| f != to) {
            self.write(
                coll,
                &id,
                None,
                &from,
                Extra {
                    after: Some(to.wire().into()),
                    forget: false,
                },
            )?;
            // Its comments go where it goes.
            if matches!(coll, "notes" | "plans") {
                for c in self.records("comments") {
                    if words(&c, "on") == coll
                        && words(&c, "record_id") == id
                        && c.get("_space").map(Place::from_value).as_ref() != Some(to)
                    {
                        self.save("comments", c, to)?;
                    }
                }
            }
        }
        // Saved again (an undo, a restore): its trash copy would only restore a duplicate.
        let copy = format!("{coll}-{id}");
        if !NOT_TRASHED.contains(&coll)
            && self
                .state
                .borrow()
                .docs
                .get("trash")
                .is_some_and(|t| t.keys().any(|k| k.1 == copy))
        {
            self.write("trash", &copy, None, &Place::Private, Extra::default())?;
        }
        Ok(id)
    }
    /// Removes a record from where it was read and keeps a copy in the trash.
    pub fn remove(&self, coll: &str, id: &str) -> Result<()> {
        let Some(found) = self.record(coll, id) else {
            return Ok(());
        };
        let from = found
            .get("_space")
            .map_or(Place::Private, Place::from_value);
        if !NOT_TRASHED.contains(&coll) {
            let (time, document) = (now(), stored(&found));
            let copy = format!("{coll}-{id}");
            let entry = json!({
                "id": copy, "created_at": time, "updated_at": time, "deleted_at": time, "coll": coll, "record_id": id,
                "space": from.value(), "title": trash_label(&document), "document": document,
            });
            self.write(
                "trash",
                &copy,
                entry.as_object(),
                &Place::Private,
                Extra::default(),
            )?;
        }
        self.write(coll, id, None, &from, Extra::default())
    }
    /// Shows a record here at once, seals it and puts it into the outbox; None deletes it.
    fn write(
        &self,
        coll: &str,
        id: &str,
        document: Option<&Doc>,
        place: &Place,
        extra: Extra,
    ) -> Result<()> {
        let cipher = match place {
            Place::Private => self.cipher()?,
            Place::Space(s) => {
                let state = self.state.borrow();
                let space = state.spaces.get(s).ok_or(Error::Locked)?;
                let may = match space.role {
                    Some(Role::View) => false,
                    Some(Role::Comment) => coll == "comments" && document.is_some(),
                    _ => true,
                };
                if !may {
                    return Err(Error::ReadOnly);
                }
                space.current().ok_or(Error::Locked)?.clone()
            }
        };
        let (scope, path) = (self.scope(place)?, self.path(place, coll, id)?);
        let key: Key = (scope.clone(), coll.into(), id.into());
        let replaces = document.is_none() && !extra.forget;
        let base = if merges(coll)
            && !self.state.borrow().pending.contains_key(&key)
            && !self.state.borrow().bases.contains_key(&key)
        {
            self.store.record(&scope, coll, id)?
        } else {
            self.state.borrow().bases.get(&key).cloned()
        };
        let payload = match document {
            Some(d) => json!({"deleted": false, "document": d}),
            None => json!({"deleted": true}),
        };
        let sealed = json!(cipher.seal(&payload, &path)?);
        let (head, preview) = match document {
            Some(d) if coll == "notes" => head::seal(
                &normalize(coll, id, place, d.clone()),
                &cipher,
                &path,
                nonce(&sealed).unwrap_or_default(),
            )?,
            _ => (None, None),
        };
        let record = Sealed {
            scope: scope.clone(),
            coll: coll.into(),
            id: id.into(),
            sealed: sealed.clone(),
        };
        let w = Write {
            scope: place.wire().into(),
            coll: coll.into(),
            id: id.into(),
            sealed,
            head,
            preview,
            after: extra.after,
            base: if replaces { None } else { base.clone() },
            replaces,
            forget: extra.forget,
            text: coll == "docs" && document.is_some_and(|d| !d.contains_key("attachment")),
        };
        self.store.queue(&record, &w)?;
        {
            let mut state = self.state.borrow_mut();
            *state.pending.entry(key.clone()).or_default() += 1;
            if let Some(base) = base {
                state.bases.entry(key).or_insert(base);
            }
        }
        self.place_doc(
            coll,
            (scope, id.into()),
            document.map(|d| normalize(coll, id, place, d.clone())),
        );
        self.changed();
        Ok(())
    }
}
#[derive(Default)]
struct Extra {
    after: Option<String>,
    forget: bool,
}

// The server

impl Client {
    /// Sends waiting writes, then fetches everything changed since the last look. Returns how many changes the
    /// server refused for good. While one runs, another call makes it look once more and returns.
    pub async fn pull(&self) -> Result<usize> {
        if self.pulling.replace(true) {
            self.again.set(true);
            return Ok(0);
        }
        let _busy = Busy(&self.pulling);
        let mut lost = 0;
        loop {
            self.again.set(false);
            lost += self.flush().await?;
            self.fetch().await?;
            if !self.again.get() {
                return Ok(lost);
            }
        }
    }
    async fn fetch(&self) -> Result<()> {
        let (session, run) = self.session()?;
        loop {
            let cursors: BTreeMap<String, i64> = self.store.cursors()?.into_iter().collect();
            let list: Vec<String> = cursors.iter().map(|(s, n)| format!("{s}:{n}")).collect();
            let query = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("c", &list.join(","))
                .finish();
            let answer = self
                .api
                .get(&session, &format!("/api/sync?{query}"))
                .await?;
            self.still(run)?;
            let Some(scopes) = answer["scopes"].as_object() else {
                return Err(Error::Server(502, "Unreadable answer".into()));
            };
            // Spaces this account left are forgotten.
            let gone: BTreeSet<String> = {
                let state = self.state.borrow();
                let shown = state.docs.values().flat_map(|d| d.keys().map(|k| &k.0));
                shown
                    .chain(cursors.keys())
                    .filter(|s| !scopes.contains_key(*s))
                    .cloned()
                    .collect()
            };
            for scope in gone {
                self.store.drop_scope(&scope)?;
                self.state
                    .borrow_mut()
                    .docs
                    .values_mut()
                    .for_each(|d| d.retain(|k, _| k.0 != scope));
            }
            let mut more = false;
            for (scope, page) in scopes {
                let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
                let records: Vec<Sealed> = page["records"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| Sealed {
                        scope: scope.clone(),
                        coll: text(&r["coll"]),
                        id: text(&r["id"]),
                        sealed: r["sealed"].clone(),
                    })
                    .filter(|r| {
                        !self.state.borrow().pending.contains_key(&(
                            scope.clone(),
                            r.coll.clone(),
                            r.id.clone(),
                        ))
                    })
                    .collect();
                let seq = page["seq"].as_i64().unwrap_or_default();
                if seq != cursors.get(scope).copied().unwrap_or_default() || !records.is_empty() {
                    self.store.apply(scope, &records, seq)?;
                }
                records.iter().for_each(|r| self.show(r));
                more |= page["more"] == true;
            }
            self.changed();
            if !more {
                self.state.borrow_mut().ready = true;
                self.changed();
                return Ok(());
            }
        }
    }
    fn key_of(&self, w: &Write) -> Result<Key> {
        Ok((
            self.scope(&Place::from_wire(&w.scope))?,
            w.coll.clone(),
            w.id.clone(),
        ))
    }
    /// What the server is expected to have: known better here once an earlier copy has gone out.
    fn base_of(&self, w: &Write) -> Result<Option<Value>> {
        if w.replaces {
            return Ok(None);
        }
        let key = self.key_of(w)?;
        Ok(self
            .state
            .borrow()
            .bases
            .get(&key)
            .cloned()
            .or_else(|| w.base.clone()))
    }
    async fn flush(&self) -> Result<usize> {
        let waiting = self.latest_only()?;
        let (mut i, mut lost) = (0, 0);
        while i < waiting.len() {
            let from = i;
            let mut bytes = 0;
            while i < waiting.len() && i - from < 200 {
                let size = outgoing(&waiting[i].1, None).to_string().len();
                if i > from && bytes + size > MAX_BATCH_BYTES {
                    break;
                }
                bytes += size;
                i += 1;
            }
            let batch = &waiting[from..i];
            if !batch.iter().any(|b| self.move_failed(&b.1)) && self.deliver(batch).await? {
                continue;
            }
            // The server takes a batch whole or not at all: one at a time, so one refusal costs only itself.
            for b in batch {
                let moved = !self.move_failed(&b.1);
                if moved && self.deliver(std::slice::from_ref(b)).await? {
                    continue;
                }
                if moved {
                    let w = &b.1;
                    self.state.borrow_mut().refused.insert((
                        w.scope.clone(),
                        w.coll.clone(),
                        w.id.clone(),
                    ));
                    lost += 1;
                }
                // What this device shows no longer matches the server: that place is read again.
                self.store.rewind(&self.key_of(&b.1)?.0)?;
                self.settle(std::slice::from_ref(b))?;
            }
        }
        Ok(lost)
    }
    /// The copy a move wrote at the new place was refused, so the old one has to stay.
    fn move_failed(&self, w: &Write) -> bool {
        w.after.as_ref().is_some_and(|to| {
            self.state
                .borrow()
                .refused
                .contains(&(to.clone(), w.coll.clone(), w.id.clone()))
        })
    }
    /// Drops the writes a later one replaces (a note saved while typing leaves one every second when offline).
    fn latest_only(&self) -> Result<Vec<Waiting>> {
        let waiting = self.store.waiting()?;
        let mut newer: HashSet<(&str, &str, &str)> = HashSet::new();
        let mut old: HashSet<i64> = HashSet::new();
        for (key, w) in waiting.iter().rev() {
            let own = (w.scope.as_str(), w.coll.as_str(), w.id.as_str());
            match &w.after {
                _ if newer.contains(&own) => drop(old.insert(*key)),
                None => drop(newer.insert(own)),
                // The old place is only cleared once the copy written before this has arrived: that one stays.
                Some(_) => {}
            }
            if let Some(to) = &w.after {
                newer.remove(&(to.as_str(), own.1, own.2));
            }
        }
        let (gone, left): (Vec<_>, Vec<_>) =
            waiting.iter().cloned().partition(|(k, _)| old.contains(k));
        self.settle(&gone)?;
        Ok(left)
    }
    /// Sends a batch and deals with what the server answered; false when it refused the batch for good.
    async fn deliver(&self, batch: &[Waiting]) -> Result<bool> {
        let (session, run) = self.session()?;
        let writes = batch
            .iter()
            .map(|(_, w)| Ok(outgoing(w, self.base_of(w)?.as_ref())))
            .collect::<Result<Vec<_>>>()?;
        let answer = self
            .api
            .call(
                &session,
                Method::POST,
                "/api/write",
                Some(&json!({"writes": writes})),
            )
            .await;
        self.still(run)?;
        let answer = match answer {
            Err(Error::Server(..)) if !answer.as_ref().is_err_and(Error::passes) => {
                return Ok(false);
            }
            other => other?,
        };
        let mut clashed: BTreeMap<usize, Value> = BTreeMap::new();
        for c in answer["conflicts"].as_array().into_iter().flatten() {
            if let Some(i) = c["index"].as_u64() {
                clashed.insert(i as usize, c["sealed"].clone());
            }
        }
        let taken: Vec<Waiting> = batch
            .iter()
            .enumerate()
            .filter(|(i, _)| !clashed.contains_key(i))
            .map(|(_, b)| b.clone())
            .collect();
        for (_, w) in &taken {
            let key = self.key_of(w)?;
            let mut state = self.state.borrow_mut();
            state
                .refused
                .remove(&(w.scope.clone(), w.coll.clone(), w.id.clone()));
            // What is written on top of these from now on was made from them.
            if merges(&w.coll) {
                state.bases.insert(key, w.sealed.clone());
            }
        }
        self.settle(&taken)?;
        for (i, theirs) in clashed {
            if let Some(b) = batch.get(i) {
                self.reconcile(b, theirs)?;
            }
        }
        Ok(true)
    }
    /// Somebody else changed it before this copy reached the server: both changes go into a new copy.
    fn reconcile(&self, b: &Waiting, theirs: Value) -> Result<()> {
        let w = &b.1;
        let place = Place::from_wire(&w.scope);
        // A space's key can come later than this: the copy waits for it in the outbox.
        if let Place::Space(s) = &place
            && !self
                .state
                .borrow()
                .spaces
                .get(s)
                .is_some_and(|s| s.current().is_some())
        {
            return Ok(());
        }
        let key = self.key_of(w)?;
        // Edited again since: that newer copy meets the same conflict and is merged instead.
        if self
            .store
            .waiting()?
            .iter()
            .any(|(k, q)| *k != b.0 && self.key_of(q).is_ok_and(|q| q == key))
        {
            return self.settle(std::slice::from_ref(b));
        }
        let base = self.base_of(w)?;
        self.state
            .borrow_mut()
            .bases
            .insert(key.clone(), theirs.clone());
        let open = |v: &Value| self.open(&place, &w.coll, &w.id, v);
        let (mine, other, base) = (open(&w.sealed), open(&theirs), base.as_ref().and_then(open));
        let new_file = |d: &Option<Doc>| d.as_ref().and_then(|d| d.get("attachment").cloned());
        let (fm, fo, fb) = (new_file(&mine), new_file(&other), new_file(&base));
        if let (true, Some(mine), Some(_)) = (
            w.coll == "docs" && fm != fo && fm != fb && fo != fb,
            &mine,
            &other,
        ) {
            // Two new versions of a PDF or Office file cannot be merged: theirs stays, mine goes beside it.
            let (time, path) = (now(), words(mine, "path"));
            let stamp = time[..16].replace('T', " ").replace(':', ".");
            let split = path
                .rfind('.')
                .filter(|i| !path[*i..].contains('/'))
                .unwrap_or(path.len());
            let mut copy = stored(mine);
            copy.insert(
                "path".into(),
                format!("{} ({stamp}){}", &path[..split], &path[split..]).into(),
            );
            copy.insert("id".into(), new_id()?.into());
            copy.insert("created_at".into(), time.into());
            self.settle(std::slice::from_ref(b))?;
            self.save("docs", copy, &place)?;
            // Theirs may have been passed over while this copy was waiting.
            self.store.rewind(&key.0)?;
        } else if let Some(mine) = mine {
            // Deleted there, or not to be opened: this copy is written again as it is.
            let mut merged = match &other {
                Some(other) => merge::merge_record(base.as_ref().unwrap_or(other), &mine, other),
                None => mine,
            };
            if w.coll == "docs" {
                merged.remove("attachments");
            }
            merged.insert("updated_at".into(), now().into());
            self.write(
                &w.coll,
                &w.id,
                Some(&stored(&merged)),
                &place,
                Extra::default(),
            )?;
            self.settle(std::slice::from_ref(b))?;
        } else {
            self.settle(std::slice::from_ref(b))?;
        }
        self.again.set(true);
        Ok(())
    }
    /// Takes writes that are dealt with off the outbox.
    fn settle(&self, batch: &[Waiting]) -> Result<()> {
        if batch.is_empty() {
            return Ok(());
        }
        self.store
            .unqueue(&batch.iter().map(|b| b.0).collect::<Vec<_>>())?;
        for (_, w) in batch {
            let key = self.key_of(w)?;
            let mut state = self.state.borrow_mut();
            let left = state.pending.get(&key).copied().unwrap_or(1) - 1;
            if left > 0 {
                state.pending.insert(key, left);
            } else {
                state.pending.remove(&key);
                state.bases.remove(&key);
            }
        }
        Ok(())
    }
}

// Shared spaces

impl Client {
    /// Tells people on their phones that they were given something in this space (`assigned`), or that a comment
    /// is for them (`mentioned`).
    pub async fn tell(&self, kind: &str, space: &str, people: &[String]) -> Result<()> {
        let (session, _) = self.session()?;
        let body = json!({"space": space, "uids": people, "kind": kind});
        self.api
            .call(&session, Method::POST, "/api/notify", Some(&body))
            .await
            .map(drop)
    }
    /// The server's last answer is kept, so that shared records open offline too.
    async fn remembered(&self, name: &str, path: &str) -> Result<Value> {
        let (session, run) = self.session()?;
        match self.api.get(&session, path).await {
            Ok(v) => {
                self.still(run)?;
                self.store.set(name, Some(&v.to_string()))?;
                Ok(v)
            }
            Err(e) if e.passes() => match self.store.setting(name)? {
                Some(text) => Ok(serde_json::from_str(&text)?),
                None => Err(e),
            },
            Err(e) => Err(e),
        }
    }
    pub(crate) async fn identity(&self) -> Result<Identity> {
        if let Some(i) = &*self.identity.borrow() {
            return Ok(i.clone());
        }
        let (session, run) = self.session()?;
        let (cipher, path) = (
            self.cipher()?,
            format!("users/{}/encryption/identity", session.uid),
        );
        let open = |docs: &Value| -> Result<Identity> {
            let e: Envelope = serde_json::from_value(docs["identity"]["sealed"].clone())?;
            Ok(cipher.open(&e, &path)?)
        };
        let docs = self.remembered("docs", "/api/me/docs").await?;
        let identity = if docs["identity"].is_object() {
            open(&docs)?
        } else {
            let fresh = generate_identity()?;
            let body = json!({"data": {"sealed": cipher.seal(&fresh, &path)?}, "create": true});
            match self
                .api
                .call(&session, Method::PUT, "/api/me/docs/identity", Some(&body))
                .await
            {
                Ok(_) => fresh,
                // Another device made one at the same moment: the first one wins.
                Err(Error::Server(409, _)) => {
                    open(&self.remembered("docs", "/api/me/docs").await?)?
                }
                Err(e) => return Err(e),
            }
        };
        self.still(run)?;
        *self.identity.borrow_mut() = Some(identity.clone());
        // Others find this account's public key by its address.
        let _ = self
            .api
            .call(
                &session,
                Method::PUT,
                "/api/profile",
                Some(&json!({"public_key": identity.public})),
            )
            .await;
        Ok(identity)
    }
    /// Fetches the spaces and this account's keys to them, and opens their records.
    pub async fn refresh_spaces(&self) -> Result<()> {
        let (session, run) = self.session()?;
        // An account without an address cannot be invited.
        if session.email.is_none() {
            return Ok(());
        }
        let identity = self.identity().await?;
        let mut answer = self.remembered("spaces", "/api/state").await?;
        self.still(run)?;
        let mut list: Vec<Listed> = serde_json::from_value(answer["spaces"].take())?;
        let invitations: Vec<Listed> =
            serde_json::from_value(answer["invitations"].take()).unwrap_or_default();
        let mut spaces = BTreeMap::new();
        for s in &mut list {
            let (mut ciphers, mut keys) = (BTreeMap::new(), BTreeMap::new());
            for (version, wrap) in answer["keys"][&s.id].as_object().into_iter().flatten() {
                let (Ok(version), Ok(wrap)) = (
                    version.parse(),
                    serde_json::from_value::<SpaceWrap>(wrap.clone()),
                ) else {
                    continue;
                };
                let member = Member {
                    space: &s.id,
                    uid: &session.uid,
                    version,
                };
                if let Some(key) = unwrap_space_key(&wrap, &identity, &member) {
                    ciphers.insert(version, Rc::new(Cipher::from_recovery_key(&key)?));
                    keys.insert(version, key);
                }
            }
            s.ready = ciphers.contains_key(&s.key_version);
            if ciphers.is_empty() {
                continue;
            }
            let role = s.roles.as_ref().map(|roles| {
                let email = s
                    .members
                    .iter()
                    .position(|m| *m == session.uid)
                    .and_then(|i| s.member_emails.get(i));
                if s.owner == session.uid {
                    Role::Edit
                } else {
                    email
                        .and_then(|e| roles.get(e))
                        .copied()
                        .unwrap_or(Role::View)
                }
            });
            let members = s
                .members
                .iter()
                .cloned()
                .zip(s.member_emails.iter().cloned())
                .collect();
            spaces.insert(
                s.id.clone(),
                Space {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    role,
                    members,
                    modules: s.modules.clone(),
                    version: s.key_version,
                    ciphers,
                    keys,
                },
            );
        }
        list.sort_by_key(|s| s.name.to_lowercase());
        {
            let mut state = self.state.borrow_mut();
            (state.spaces, state.listed, state.invitations) = (spaces, list, invitations);
        }
        // Keys may have come for records that are here already.
        for r in self
            .store
            .records()?
            .iter()
            .filter(|r| r.scope.starts_with("s:"))
        {
            self.show(r);
        }
        self.changed();
        Ok(())
    }
}
use std::collections::BTreeSet;
