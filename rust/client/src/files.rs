//! Pictures, sound and files: cut into sealed pieces of half a megabyte (web/src/attachments.ts), and the earlier
//! versions of notes and files.
use crate::{Doc, Error, Result, account::Client, merge::attachment_ids, new_id, sync::Place};
use futures_util::{StreamExt, TryStreamExt, stream};
use reminote_vault::{Cipher, Envelope, generate_recovery_key};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

const PIECE: usize = 512 * 1024;
pub const LARGEST: usize = 50 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Meta {
    pub id: String,
    pub mime: String,
    pub size: usize,
    #[serde(default)]
    pub name: String,
    pub chunks: usize,
    #[serde(default)]
    pub duration_ms: Option<f64>,
    pub created_at: String,
    /// In a shared space each one has a key of its own, and its pieces a name of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parts: Option<String>,
}
impl Meta {
    /// What a backup holds: the key and the names of the pieces only count on the server.
    pub fn open(&self) -> Self {
        Self {
            key: None,
            parts: None,
            ..self.clone()
        }
    }
}
#[derive(Clone, Debug)]
pub struct File {
    pub meta: Meta,
    pub bytes: Vec<u8>,
}
/// An earlier state of a record: who wrote it, and where it stood.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub number: i64,
    /// Milliseconds since 1970.
    pub at: i64,
    pub by: String,
    pub space: Option<String>,
    pub doc: Doc,
}
impl Client {
    /// Where the server has the attachments of a place, and the path they are sealed for.
    fn attachments(&self, place: &Place) -> Result<(String, String)> {
        Ok(match place {
            Place::Private => (
                "/api/att".into(),
                format!("users/{}/attachments", self.uid()?),
            ),
            Place::Space(s) => (
                format!("/api/spaces/{s}/att"),
                format!("spaces/{s}/attachments"),
            ),
        })
    }
    fn sealer(&self, place: &Place) -> Result<Rc<Cipher>> {
        match place {
            Place::Private => self.cipher(),
            Place::Space(s) => self
                .state
                .borrow()
                .spaces
                .get(s)
                .and_then(|s| s.current().cloned())
                .ok_or(Error::Locked),
        }
    }
    /// Stores a file; its id goes into a note as `att:<id>`. Needs a connection.
    pub async fn upload(
        &self,
        name: &str,
        mime: &str,
        bytes: &[u8],
        place: &Place,
    ) -> Result<String> {
        let id = new_id()?;
        let meta = Meta {
            id: id.clone(),
            mime: mime.into(),
            size: 0,
            name: name.into(),
            chunks: 0,
            duration_ms: None,
            created_at: crate::now(),
            key: None,
            parts: None,
        };
        self.store_file(meta, bytes, place).await?;
        Ok(id)
    }
    /// Stores a file under the id it has: one brought along from another place or from a backup.
    pub async fn store_file(&self, mut meta: Meta, bytes: &[u8], place: &Place) -> Result<()> {
        if bytes.is_empty() || bytes.len() > LARGEST {
            return Err(Error::Server(413, "size".into()));
        }
        let (session, run) = self.session()?;
        let (id, (at, path)) = (meta.id.clone(), self.attachments(place)?);
        let shared = matches!(place, Place::Space(_));
        let key = shared.then(generate_recovery_key).transpose()?;
        let parts = if shared { new_id()? } else { id.clone() };
        let cipher = match &key {
            Some(key) => Rc::new(Cipher::from_recovery_key(key)?),
            None => self.cipher()?,
        };
        let put = |to: String, sealed: Envelope| {
            let session = &session;
            async move {
                self.api
                    .call(session, Method::PUT, &to, Some(&json!({"sealed": sealed})))
                    .await
            }
        };
        // The pieces first, a few at a time, and last what it is: nobody finds one whose pieces are missing.
        let pieces = bytes.chunks(PIECE).enumerate().map(|(n, piece)| {
            let (to, path, cipher, put) = (
                format!("{at}/{parts}/{n}"),
                format!("{path}/{parts}/chunks/{n}"),
                &cipher,
                &put,
            );
            async move { put(to, cipher.seal_bytes(piece, &path)?).await.map(drop) }
        });
        stream::iter(pieces)
            .buffer_unordered(4)
            .try_collect::<()>()
            .await?;
        self.still(run)?;
        (meta.size, meta.chunks) = (bytes.len(), bytes.len().div_ceil(PIECE));
        (meta.key, meta.parts) = (key, shared.then_some(parts));
        let sealed = self.sealer(place)?.seal(
            &json!({"deleted": false, "document": meta}),
            &format!("{path}/{id}"),
        )?;
        put(format!("{at}/{id}/meta"), sealed).await?;
        self.state.borrow_mut().files.remove(place);
        Ok(())
    }
    /// The files a place has.
    pub async fn files_in(&self, place: &Place) -> Result<HashSet<String>> {
        if let Some(ids) = self.state.borrow().files.get(place) {
            return Ok(ids.clone());
        }
        let (session, run) = self.session()?;
        let answer = self.api.get(&session, &self.attachments(place)?.0).await?;
        self.still(run)?;
        let ids: HashSet<String> = serde_json::from_value(answer["ids"].clone())?;
        self.state
            .borrow_mut()
            .files
            .insert(place.clone(), ids.clone());
        Ok(ids)
    }
    /// Brings what shared notes and plans show to their space: the other members cannot read this account's own files.
    pub async fn share_attachments(&self) -> Result<()> {
        let mut wanted: HashMap<Place, HashSet<String>> = HashMap::new();
        for s in self.spaces() {
            for coll in ["notes", "plans"].into_iter().filter(|c| s.takes(c)) {
                for r in self
                    .records(coll)
                    .iter()
                    .filter(|r| r["_space"] == s.id.as_str())
                {
                    let text = r.get("content").and_then(Value::as_str).unwrap_or_default();
                    wanted
                        .entry(Place::Space(s.id.clone()))
                        .or_default()
                        .extend(attachment_ids(text).into_iter().map(str::to_owned));
                }
            }
        }
        for (place, ids) in wanted.into_iter().filter(|w| !w.1.is_empty()) {
            let lost = |id: &String| {
                self.state
                    .borrow()
                    .lost
                    .contains(&(place.clone(), id.clone()))
            };
            if ids.iter().all(&lost) {
                continue;
            }
            let there = self.files_in(&place).await?;
            for id in ids.difference(&there).filter(|id| !lost(id)) {
                match self.download(id, &Place::Private).await? {
                    Some(file) => self.store_file(file.meta, &file.bytes, &place).await?,
                    // Another member may still bring it.
                    None => drop(
                        self.state
                            .borrow_mut()
                            .lost
                            .insert((place.clone(), id.clone())),
                    ),
                }
            }
        }
        Ok(())
    }
    /// A file from one place; None when it is not there.
    async fn download_from(&self, id: &str, place: &Place) -> Result<Option<File>> {
        let (session, _) = self.session()?;
        let (at, path) = self.attachments(place)?;
        let get = |from: String| {
            let session = &session;
            async move {
                match self.api.get(session, &from).await {
                    Ok(v) => Ok(Some(serde_json::from_value::<Envelope>(v)?)),
                    Err(Error::Server(403 | 404, _)) => Ok(None),
                    Err(e) => Err(e),
                }
            }
        };
        let Some(sealed) = get(format!("{at}/{id}/meta")).await? else {
            return Ok(None);
        };
        let path_of = format!("{path}/{id}");
        let ciphers: Vec<Rc<Cipher>> = match place {
            Place::Private => vec![self.cipher()?],
            Place::Space(s) => self
                .state
                .borrow()
                .spaces
                .get(s)
                .map(|s| s.ciphers.values().rev().cloned().collect())
                .unwrap_or_default(),
        };
        let mut payload = ciphers
            .iter()
            .find_map(|c| c.open::<Value>(&sealed, &path_of).ok())
            .ok_or(Error::Locked)?;
        if payload["deleted"] == true {
            return Ok(None);
        }
        let meta: Meta = serde_json::from_value(payload["document"].take())?;
        let parts = meta.parts.clone().unwrap_or_else(|| id.to_owned());
        let cipher = match &meta.key {
            Some(key) => Rc::new(Cipher::from_recovery_key(key)?),
            None => self.cipher()?,
        };
        let pieces = (0..meta.chunks).map(|n| {
            let (from, path, cipher, get) = (
                format!("{at}/{parts}/{n}"),
                format!("{path}/{parts}/chunks/{n}"),
                &cipher,
                &get,
            );
            async move {
                let Some(sealed) = get(from).await? else {
                    return Ok::<_, Error>(None);
                };
                Ok(Some(cipher.open_bytes(&sealed, &path)?))
            }
        });
        let all: Vec<_> = stream::iter(pieces).buffered(6).try_collect().await?;
        let mut bytes = Vec::with_capacity(meta.size);
        for piece in all {
            let Some(piece) = piece else { return Ok(None) };
            bytes.extend_from_slice(&piece);
        }
        Ok(Some(File { meta, bytes }))
    }
    /// A file from where the record that shows it is, or from wherever else this account can find it.
    pub async fn download(&self, id: &str, place: &Place) -> Result<Option<File>> {
        if id.is_empty()
            || id.len() > 128
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Ok(None);
        }
        let mut places = vec![place.clone(), Place::Private];
        places.extend(self.spaces().into_iter().map(|s| Place::Space(s.id)));
        let (mut tried, mut failed) = (vec![], None);
        for place in places {
            if tried.contains(&place) {
                continue;
            }
            match self.download_from(id, &place).await {
                Ok(Some(file)) => return Ok(Some(file)),
                Ok(None) => {}
                Err(e) => failed = Some(e),
            }
            tried.push(place);
        }
        failed.map_or(Ok(None), Err)
    }
    /// A page of earlier versions of a note or a file, the newest first, and where the next page begins.
    pub async fn versions(
        &self,
        coll: &str,
        id: &str,
        space: Option<&str>,
        before: Option<i64>,
    ) -> Result<(Vec<Version>, Option<i64>)> {
        let (session, run) = self.session()?;
        let part = if coll == "docs" { "docs/" } else { "" };
        let from = before.map(|b| format!("?c={b}")).unwrap_or_default();
        let answer = self
            .api
            .get(
                &session,
                &format!("/api/history/{part}{}/{id}{from}", space.unwrap_or("me")),
            )
            .await?;
        self.still(run)?;
        let place = Place::from(space.map(str::to_owned));
        let list: &[Value] = answer["versions"].as_array().map_or(&[], Vec::as_slice);
        // Deletions, and versions from before this account had the space's key, are left out.
        let found = list.iter().filter_map(|v| {
            Some(Version {
                number: v["ver"].as_i64()?,
                at: v["at"].as_i64()?,
                by: v["uid"].as_str().unwrap_or_default().into(),
                space: space.map(str::to_owned),
                doc: self.open(&place, coll, id, &v["sealed"])?,
            })
        });
        let next = list
            .last()
            .and_then(|v| v["ver"].as_i64())
            .filter(|_| answer["more"] == true);
        Ok((found.collect(), next))
    }
    /// A public page of another site. Nothing of the account goes along.
    pub async fn page(&self, url: &str) -> Result<String> {
        self.api.page(url).await
    }
    /// A public text of the site, such as the list of recipe pages.
    pub async fn site_text(&self, path: &str) -> Result<String> {
        self.api.text(path).await
    }
}
