//! Making shared spaces, and who is in them. Only members hold a space's key: whoever has it wraps it for those who
//! came without (web/src/spaces.ts).
use crate::{
    Error, Result,
    account::Client,
    new_id,
    store::Write,
    sync::{Place, Space, outgoing},
};
use reminote_vault::{Cipher, Envelope, Member, generate_recovery_key, wrap_space_key};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

/// What can be shared.
pub const MODULES: [&str; 8] = [
    "notes", "fridge", "shopping", "expenses", "plans", "budgets", "meals", "docs",
];

/// A space as the server lists it, also one whose key has not come yet, or an invitation to one.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub members: Vec<String>,
    pub member_emails: Vec<String>,
    #[serde(default)]
    pub invited: Vec<String>,
    pub modules: Value,
    pub key_version: u32,
    /// Only a single shared file has these.
    pub roles: Option<HashMap<String, crate::sync::Role>>,
    /// This account holds its key.
    #[serde(skip)]
    pub ready: bool,
}
impl Listed {
    pub fn people(&self) -> impl Iterator<Item = (&str, &str)> {
        self.members
            .iter()
            .map(String::as_str)
            .zip(self.member_emails.iter().map(String::as_str))
    }
}
fn modules(on: &[&str]) -> Value {
    MODULES
        .iter()
        .map(|m| ((*m).to_owned(), on.contains(m).into()))
        .collect::<serde_json::Map<_, _>>()
        .into()
}
impl Client {
    /// The spaces of this account, and the invitations that wait for an answer.
    pub fn listed(&self) -> (Vec<Listed>, Vec<Listed>) {
        let state = self.state.borrow();
        (state.listed.clone(), state.invitations.clone())
    }
    async fn ask(&self, method: Method, path: &str, body: Value) -> Result<Value> {
        let (session, run) = self.session()?;
        // A browser sends no GET with a body.
        let body = Some(&body).filter(|b| !b.is_null());
        let answer = self.api.call(&session, method, path, body).await?;
        self.still(run)?;
        Ok(answer)
    }
    async fn space_call(&self, method: Method, id: &str, what: &str, body: Value) -> Result<()> {
        self.ask(method, &format!("/api/spaces/{id}{what}"), body)
            .await?;
        self.refresh_spaces().await
    }
    pub async fn create_space(&self, name: &str, on: &[&str]) -> Result<String> {
        let identity = self.identity().await?;
        let (id, key) = (new_id()?, generate_recovery_key()?);
        let wrap = wrap_space_key(
            &key,
            &identity.public,
            &Member {
                space: &id,
                uid: &self.uid()?,
                version: 1,
            },
        )?;
        self.ask(
            Method::POST,
            "/api/spaces",
            json!({"id": id, "name": name.trim(), "modules": modules(on), "versions": {"1": wrap}}),
        )
        .await?;
        self.refresh_spaces().await?;
        Ok(id)
    }
    pub async fn rename_space(&self, id: &str, name: &str) -> Result<()> {
        self.space_call(Method::PATCH, id, "", json!({"name": name.trim()}))
            .await
    }
    pub async fn share_modules(&self, id: &str, on: &[&str]) -> Result<()> {
        self.space_call(Method::PATCH, id, "", json!({"modules": modules(on)}))
            .await
    }
    /// A space for a copy of some files. Everyone in it may do what their role says.
    pub async fn create_file_space(&self) -> Result<String> {
        let identity = self.identity().await?;
        let (id, key, uid) = (new_id()?, generate_recovery_key()?, self.uid()?);
        let member = Member {
            space: &id,
            uid: &uid,
            version: 1,
        };
        let wrap = wrap_space_key(&key, &identity.public, &member)?;
        // The server can read a space's name: what is in it is only told by the sealed records.
        let name = format!("Files · {}", id.get(..6).unwrap_or_default());
        let made = self
            .ask(
                Method::POST,
                "/api/spaces",
                json!({"id": id, "name": name, "file_share": true, "versions": {"1": wrap}}),
            )
            .await?;
        if !made["roles"].is_object() {
            return Err(Error::Server(501, "file sharing".into()));
        }
        self.refresh_spaces().await?;
        Ok(id)
    }
    /// PDF and Office files cannot be merged: one window at a time edits them. Whether `holder` may, and who else
    /// does. The hold ends by itself when it is not renewed.
    pub async fn hold_file(
        &self,
        space: Option<&str>,
        id: &str,
        holder: &str,
        release: bool,
    ) -> Result<(bool, Option<String>)> {
        let body = json!({"space": space, "id": id, "holder": holder, "release": release});
        let answer = self.ask(Method::POST, "/api/file-lock", body).await?;
        Ok((
            answer["mine"] == true,
            answer["by"].as_str().map(str::to_owned),
        ))
    }
    /// The role counts only in a space of files.
    pub async fn invite(&self, id: &str, email: &str, role: &str) -> Result<()> {
        self.space_call(
            Method::POST,
            id,
            "/invite",
            json!({"email": email.trim().to_lowercase(), "role": role}),
        )
        .await
    }
    pub async fn withdraw(&self, id: &str, email: &str) -> Result<()> {
        self.space_call(Method::POST, id, "/withdraw", json!({"email": email}))
            .await
    }
    /// Whether the account has shown that its address is theirs. Shared files are only for those who have: the
    /// others do not even see an invitation to them.
    pub async fn is_verified(&self) -> Result<bool> {
        self.api.is_verified(&self.session()?.0).await
    }
    /// Sends a link for that to the address.
    pub async fn send_verification(&self) -> Result<()> {
        self.api.verify_email(&self.session()?.0).await
    }
    /// Looks again once the link was opened.
    pub async fn verified_now(&self) -> Result<bool> {
        self.api.forget();
        if !self.is_verified().await? {
            return Ok(false);
        }
        // The server knows it from the profile.
        self.identity.take();
        self.refresh_spaces().await?;
        Ok(true)
    }
    pub async fn answer_invitation(&self, id: &str, accept: bool) -> Result<()> {
        self.space_call(
            Method::POST,
            id,
            if accept { "/accept" } else { "/decline" },
            json!({}),
        )
        .await
    }
    pub async fn leave_space(&self, id: &str) -> Result<()> {
        self.space_call(Method::POST, id, "/leave", json!({})).await
    }
    pub async fn delete_space(&self, id: &str) -> Result<()> {
        self.space_call(Method::DELETE, id, "", json!({})).await
    }
    /// Account and public key behind an address; None when there is no such account (yet).
    async fn profile(&self, email: &str) -> Option<(String, String)> {
        let (session, _) = self.session().ok()?;
        let email: String = url::form_urlencoded::byte_serialize(email.as_bytes()).collect();
        let p = self
            .api
            .get(&session, &format!("/api/profiles/{email}"))
            .await
            .ok()?;
        Some((
            p["uid"].as_str()?.to_owned(),
            p["public_key"].as_str()?.to_owned(),
        ))
    }
    async fn give_key(
        &self,
        space: &str,
        (uid, public): (&str, &str),
        email: &str,
        version: u32,
        key: &str,
    ) -> Result<()> {
        let wrap = wrap_space_key(
            key,
            public,
            &Member {
                space,
                uid,
                version,
            },
        )?;
        self.ask(
            Method::PUT,
            &format!("/api/spaces/{space}/keys/{uid}"),
            json!({"email": email, "versions": {version.to_string(): wrap}}),
        )
        .await
        .map(drop)
    }
    /// Wraps the key of every space for members, and people invited, who do not have it.
    pub async fn hand_out_keys(&self) -> Result<()> {
        let (listed, _) = self.listed();
        let me = self.uid()?;
        for s in listed
            .into_iter()
            .filter(|s| s.ready && (s.roles.is_none() || s.owner == me))
        {
            let keys = self
                .state
                .borrow()
                .spaces
                .get(&s.id)
                .map(|x| x.keys.clone())
                .unwrap_or_default();
            // History and attachments of a shared file may still be sealed with an earlier key. One being prepared
            // for a removal must never reach who is being removed.
            let versions: Vec<u32> = if s.roles.is_some() {
                keys.keys()
                    .copied()
                    .filter(|v| *v <= s.key_version)
                    .collect()
            } else {
                vec![s.key_version]
            };
            let have = self
                .ask(
                    Method::GET,
                    &format!("/api/spaces/{}/keys", s.id),
                    Value::Null,
                )
                .await?;
            let has = |uid: &str, v: u32| {
                have[uid]
                    .as_array()
                    .is_some_and(|h| h.iter().any(|x| x == v))
            };
            let invited = s
                .invited
                .iter()
                .filter(|_| s.roles.is_none())
                .map(|e| ("", e.as_str()));
            for (uid, email) in s.people().chain(invited) {
                if email.is_empty() || (!uid.is_empty() && versions.iter().all(|v| has(uid, *v))) {
                    continue;
                }
                let Some((found, public)) = self.profile(email).await else {
                    continue;
                };
                if !uid.is_empty() && found != uid {
                    continue;
                }
                for v in versions.iter().filter(|v| !has(&found, **v)) {
                    if let Some(key) = keys.get(v) {
                        self.give_key(&s.id, (&found, &public), email, *v, key)
                            .await?;
                    }
                }
            }
        }
        Ok(())
    }
    /// Takes a member out (only its owner can) and changes the key: what is written from then on they cannot read.
    pub async fn remove_member(&self, id: &str, uid: &str) -> Result<()> {
        let listed = self
            .listed()
            .0
            .into_iter()
            .find(|s| s.id == id)
            .ok_or(Error::Locked)?;
        let old = self
            .state
            .borrow()
            .spaces
            .get(id)
            .cloned()
            .ok_or(Error::Locked)?;
        if uid == listed.owner || !listed.members.iter().any(|m| m == uid) {
            return Ok(());
        }
        let (version, key) = (listed.key_version + 1, generate_recovery_key()?);
        for (member, email) in listed.people().filter(|p| p.0 != uid) {
            if let Some((found, public)) = self.profile(email).await
                && found == member
            {
                self.give_key(id, (member, &public), email, version, &key)
                    .await?;
            }
        }
        self.ask(
            Method::POST,
            &format!("/api/spaces/{id}/remove"),
            json!({"uid": uid, "key_version": version}),
        )
        .await?;
        self.refresh_spaces().await?;
        self.reseal(&old, &Cipher::from_recovery_key(&key)?).await
    }
    /// Seals what a space holds with its new key. What a member changes meanwhile stays as they wrote it.
    async fn reseal(&self, old: &Space, fresh: &Cipher) -> Result<()> {
        let scope = format!("s:{}", old.id);
        let open = |sealed: &Value, path: &str| -> Option<Value> {
            let e: Envelope = serde_json::from_value(sealed.clone()).ok()?;
            old.ciphers
                .values()
                .rev()
                .find_map(|c| c.open(&e, path).ok())
        };
        let mut writes = vec![];
        for r in self
            .store
            .records()?
            .into_iter()
            .filter(|r| r.scope == scope)
        {
            let path = self.path(&Place::Space(old.id.clone()), &r.coll, &r.id)?;
            let Some(payload) = open(&r.sealed, &path) else {
                continue;
            };
            let w = Write {
                scope: old.id.clone(),
                coll: r.coll,
                id: r.id,
                sealed: json!(fresh.seal(&payload, &path)?),
                ..Write::default()
            };
            writes.push(outgoing(&w, Some(&r.sealed)));
        }
        for some in writes.chunks(100) {
            self.ask(Method::POST, "/api/write", json!({"writes": some}))
                .await?;
        }
        // Attachments have keys of their own; only what holds that key is sealed again.
        let root = format!("/api/spaces/{}/att", old.id);
        let have = self.ask(Method::GET, &root, Value::Null).await?;
        for id in have["ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let (at, path) = (
                format!("{root}/{id}/meta"),
                format!("spaces/{}/attachments/{id}", old.id),
            );
            let sealed = self.ask(Method::GET, &at, Value::Null).await?;
            if let Some(payload) = open(&sealed, &path) {
                self.ask(
                    Method::PUT,
                    &at,
                    json!({"sealed": fresh.seal(&payload, &path)?}),
                )
                .await?;
            }
        }
        Ok(())
    }
}
