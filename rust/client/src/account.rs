//! Signing in and opening the encryption, by the rules of web/src/sync.ts.
use crate::{
    Config, Error, Result,
    api::{Api, Session},
    store::Store,
    sync::State,
    text::trim,
};
use reminote_vault::{
    Cipher, Envelope, Identity, PasswordWrap, generate_recovery_key, unwrap_with_password,
    wrap_with_password,
};
use reqwest::Method;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use tokio::sync::watch;

pub enum SignIn<'a> {
    Password {
        email: &'a str,
        password: &'a str,
    },
    Register {
        email: &'a str,
        password: &'a str,
    },
    /// The ID token that Google gave this app.
    Google {
        id_token: &'a str,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    Unlocked,
    /// Only the recovery key opens this account here.
    KeyRequired,
}
/// Records that the first version kept in Firestore move to the server once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Migration {
    Done,
    Running(u32),
    Failed,
}
pub struct Client {
    pub(crate) api: Api,
    pub(crate) store: Box<dyn Store>,
    session: RefCell<Option<Session>>,
    /// Counts sign-ins and sign-outs: an answer that comes later belongs to nobody.
    run: Cell<u64>,
    /// Kept from the sign-in until the account's key has been wrapped with them.
    password: RefCell<Option<(String, String)>>,
    cipher: RefCell<Option<(Rc<Cipher>, String)>>,
    pub(crate) identity: RefCell<Option<Identity>>,
    pub(crate) state: RefCell<State>,
    pub(crate) pulling: Cell<bool>,
    pub(crate) again: Cell<bool>,
    news: watch::Sender<u64>,
}
fn config_path(uid: &str) -> String {
    format!("users/{uid}/encryption/config")
}
impl Client {
    /// Opens with whoever was signed in on this device last.
    pub fn new(config: Config, store: Box<dyn Store>) -> Result<Self> {
        let session = store
            .setting("session")?
            .and_then(|s| serde_json::from_str(&s).ok());
        Ok(Self {
            api: Api::new(config)?,
            store,
            session: RefCell::new(session),
            run: Cell::new(0),
            password: RefCell::default(),
            cipher: RefCell::default(),
            identity: RefCell::default(),
            state: RefCell::default(),
            pulling: Cell::new(false),
            again: Cell::new(false),
            news: watch::channel(0).0,
        })
    }
    /// Tells when records, spaces or the account changed.
    pub fn news(&self) -> watch::Receiver<u64> {
        self.news.subscribe()
    }
    pub(crate) fn changed(&self) {
        self.news.send_modify(|n| *n += 1);
    }
    pub fn email(&self) -> Option<String> {
        self.session.borrow().as_ref()?.email.clone()
    }
    /// What lets a program that comes with the app (AImece) open the same account: who it is, and the token a new
    /// session is got with. It is as secret as a password.
    pub fn hand_over(&self) -> Result<(String, Option<String>, String)> {
        let session = self.session()?.0;
        Ok((session.uid, session.email, session.refresh))
    }
    pub fn signed_in(&self) -> bool {
        self.session.borrow().is_some()
    }
    pub fn uid(&self) -> Result<String> {
        Ok(self.session()?.0.uid)
    }
    pub(crate) fn session(&self) -> Result<(Session, u64)> {
        Ok((
            self.session.borrow().clone().ok_or(Error::SignedOut)?,
            self.run.get(),
        ))
    }
    /// After waiting for an answer: nobody else has signed in meanwhile.
    pub(crate) fn still(&self, run: u64) -> Result<()> {
        if self.run.get() == run {
            Ok(())
        } else {
            Err(Error::SignedOut)
        }
    }
    pub(crate) fn cipher(&self) -> Result<Rc<Cipher>> {
        self.cipher
            .borrow()
            .as_ref()
            .map(|c| c.0.clone())
            .ok_or(Error::Locked)
    }
    pub fn recovery_key(&self) -> Option<String> {
        self.cipher.borrow().as_ref().map(|c| c.1.clone())
    }

    pub async fn sign_in(&self, how: SignIn<'_>) -> Result<()> {
        let (session, password) = match how {
            SignIn::Password { email, password } => (
                self.api.sign_in(trim(email), password).await?,
                Some((trim(email).to_owned(), password.to_owned())),
            ),
            SignIn::Register { email, password } => (
                self.api.register(trim(email), password).await?,
                Some((trim(email).to_owned(), password.to_owned())),
            ),
            SignIn::Google { id_token } => (self.api.sign_in_google(id_token).await?, None),
        };
        self.leave();
        // What another account left here (one that was thrown out, say) is not this one's.
        if self.store.setting("uid")?.is_some_and(|u| u != session.uid) {
            self.store.clear()?;
        }
        self.store.set("uid", Some(&session.uid))?;
        self.store
            .set("session", Some(&serde_json::to_string(&session)?))?;
        *self.password.borrow_mut() = password;
        *self.session.borrow_mut() = Some(session);
        self.changed();
        Ok(())
    }
    pub async fn reset_password(&self, email: &str) -> Result<()> {
        self.api.reset_password(trim(email)).await
    }
    fn leave(&self) {
        self.run.set(self.run.get() + 1);
        *self.session.borrow_mut() = None;
        *self.cipher.borrow_mut() = None;
        *self.identity.borrow_mut() = None;
        *self.password.borrow_mut() = None;
        *self.state.borrow_mut() = State::default();
    }
    /// This device keeps nothing of the account after signing out, not even changes that were never sent: ask
    /// [`Client::unsent`] first.
    pub fn sign_out(&self) -> Result<()> {
        self.leave();
        self.api.forget();
        self.store.clear()?;
        self.changed();
        Ok(())
    }

    /// Whether the account's records are on the server; starts moving them when they are not.
    pub async fn migration(&self) -> Result<Migration> {
        let (session, run) = self.session()?;
        let me = match self.api.get(&session, "/api/me").await {
            Ok(me) => me,
            Err(e) if e.passes() && self.store.setting("migrated")?.is_some() => {
                return Ok(Migration::Done);
            }
            Err(e) => return Err(e),
        };
        self.still(run)?;
        match me["migrated"].as_i64() {
            Some(1) => {
                self.store.set("migrated", Some("1"))?;
                Ok(Migration::Done)
            }
            Some(2) => Ok(Migration::Running(
                me["progress"].as_u64().unwrap_or_default() as u32,
            )),
            // It has just failed; signing in again tries anew.
            Some(-1) if self.store.setting("migrating")?.is_some() => {
                self.store.set("migrating", None)?;
                Ok(Migration::Failed)
            }
            _ => {
                self.api
                    .call(
                        &session,
                        Method::POST,
                        "/api/me/migrate",
                        Some(&json!({"appCheck": null})),
                    )
                    .await?;
                self.still(run)?;
                self.store.set("migrating", Some("1"))?;
                Ok(Migration::Running(0))
            }
        }
    }

    /// Opens the account's encryption and this device's records; asks for the recovery key only as a last resort.
    pub async fn open_encryption(&self) -> Result<Protection> {
        let (session, run) = self.session()?;
        let docs = match self.api.get(&session, "/api/me/docs").await {
            Ok(docs) => {
                self.still(run)?;
                if docs["config"].is_object() {
                    self.store
                        .set("config", Some(&docs["config"].to_string()))?;
                }
                docs
            }
            Err(e) if e.passes() => match self.store.setting("config")? {
                Some(config) => json!({"config": serde_json::from_str::<Value>(&config)?}),
                None => return Err(e),
            },
            Err(e) => return Err(e),
        };
        let config = &docs["config"];
        if !config.is_object() {
            let can_keep = session.google || self.password.borrow().is_some();
            if !can_keep {
                return Ok(Protection::KeyRequired);
            }
            self.set_up(&session, run).await?;
            return Ok(Protection::Unlocked);
        }
        let mut keys = vec![];
        keys.extend(self.store.setting("key")?);
        keys.extend(self.account_key(&session, &docs["keys"]));
        for key in keys {
            if self.try_key(&session, &key, config)? {
                self.share_key(&session, run).await;
                return Ok(Protection::Unlocked);
            }
        }
        Ok(Protection::KeyRequired)
    }
    /// With a recovery key typed by the user; false when it is not this account's.
    pub async fn unlock(&self, key: &str) -> Result<bool> {
        let (session, run) = self.session()?;
        let config = match self.api.get(&session, "/api/me/docs").await {
            Ok(docs) => docs["config"].clone(),
            Err(e) if e.passes() => serde_json::from_str(&self.store.setting("config")?.ok_or(e)?)?,
            Err(e) => return Err(e),
        };
        self.still(run)?;
        let fits = self.try_key(&session, key, &config)?;
        if fits {
            self.share_key(&session, run).await;
        }
        Ok(fits)
    }
    fn account_key(&self, session: &Session, keys: &Value) -> Option<String> {
        if let Some(key) = keys["account"].as_str() {
            return Some(key.into());
        }
        let (email, password) = self.password.borrow().clone()?;
        let wrap: PasswordWrap = serde_json::from_value(keys["password"].clone()).ok()?;
        unwrap_with_password(&wrap, &email, &password, &session.uid).ok()?
    }
    fn try_key(&self, session: &Session, key: &str, config: &Value) -> Result<bool> {
        let Ok(cipher) = Cipher::from_recovery_key(key) else {
            return Ok(false);
        };
        let Ok(verifier) = serde_json::from_value::<Envelope>(config["verifier"].clone()) else {
            return Ok(false);
        };
        if !cipher.verify(&verifier, &config_path(&session.uid)) {
            return Ok(false);
        }
        self.open_with(cipher, trim(key))?;
        Ok(true)
    }
    fn open_with(&self, cipher: Cipher, key: &str) -> Result<()> {
        self.store.set("key", Some(key))?;
        *self.cipher.borrow_mut() = Some((Rc::new(cipher), key.into()));
        self.load()
    }
    /// A new account's first key.
    async fn set_up(&self, session: &Session, run: u64) -> Result<()> {
        let key = generate_recovery_key()?;
        let cipher = Cipher::from_recovery_key(&key)?;
        let config = json!({"verifier": cipher.verifier(&config_path(&session.uid))?});
        self.api
            .call(
                session,
                Method::PUT,
                "/api/me/docs/config",
                Some(&json!({"data": config})),
            )
            .await?;
        self.still(run)?;
        self.store.set("config", Some(&config.to_string()))?;
        self.open_with(cipher, &key)?;
        self.share_key(session, run).await;
        Ok(())
    }
    /// Keeps the key with the account, so that the next device opens it with the same sign-in.
    async fn share_key(&self, session: &Session, run: u64) {
        let Some(key) = self.recovery_key() else {
            return;
        };
        let password = self.password.borrow().clone();
        let mut keys = json!({});
        if let Some((email, password)) = &password {
            match wrap_with_password(&key, email, password, &session.uid) {
                Ok(wrap) => keys["password"] = json!(wrap),
                Err(_) => return,
            }
        }
        if session.google {
            keys["account"] = json!(key);
        }
        if password.is_none() {
            if !session.google {
                return;
            }
            match self.api.get(session, "/api/me/docs").await {
                Ok(docs) if docs["keys"]["account"] != json!(key) => {}
                _ => return,
            }
        }
        // Without an answer it is tried again at the next sign-in.
        let sent = self
            .api
            .call(
                session,
                Method::PUT,
                "/api/me/docs/keys",
                Some(&json!({"data": keys})),
            )
            .await;
        if sent.is_ok() && self.still(run).is_ok() {
            *self.password.borrow_mut() = None;
        }
    }
}
