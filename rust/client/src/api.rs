//! Firebase signs in, Reminote's own server keeps the sealed records.
use crate::{Error, Result};
use reqwest::{Method, RequestBuilder, Response};
use serde_json::{Value, json};
use std::{cell::RefCell, time::Duration};

#[derive(Clone, Debug)]
pub struct Config {
    /// Where the site is; the API stands under /api there.
    pub site: String,
    pub api_key: String,
    /// Firebase's Auth emulator, such as `http://127.0.0.1:9099`, for tests.
    pub emulator: Option<String>,
}
/// Who is signed in on this device. Kept on it, so that the app opens without asking again.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Session {
    pub uid: String,
    pub email: Option<String>,
    pub google: bool,
    pub refresh: String,
}
struct Token {
    text: String,
    until: i64,
}
pub struct Api {
    http: reqwest::Client,
    config: Config,
    token: RefCell<Option<Token>>,
}
fn offline(e: reqwest::Error) -> Error {
    if e.is_decode() {
        Error::Server(502, "Unreadable answer".into())
    } else {
        Error::Offline
    }
}
fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}
impl Api {
    pub fn new(config: Config) -> Result<Self> {
        let builder = reqwest::Client::builder();
        // A browser sees to that itself.
        #[cfg(not(target_arch = "wasm32"))]
        let builder = builder.connect_timeout(Duration::from_secs(15));
        let http = builder.build().map_err(|_| Error::Offline)?;
        Ok(Self {
            http,
            config,
            token: RefCell::new(None),
        })
    }

    // Firebase

    fn firebase(&self, host: &str, path: &str) -> String {
        let root = match &self.config.emulator {
            Some(emulator) => format!("{emulator}/{host}"),
            None => format!("https://{host}"),
        };
        format!("{root}/v1/{path}?key={}", self.config.api_key)
    }
    async fn answer(&self, request: RequestBuilder) -> Result<Value> {
        let res = request
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(offline)?;
        let status = res.status();
        let body: Value = res.json().await.map_err(offline)?;
        if status.is_success() {
            return Ok(body);
        }
        // "WEAK_PASSWORD : Password should be …"
        let name = body["error"]["message"].as_str().unwrap_or("UNKNOWN");
        let name = name.split([' ', ':']).next().unwrap_or(name);
        Err(if status.is_server_error() {
            Error::Server(status.as_u16(), name.into())
        } else {
            Error::SignIn(name.into())
        })
    }
    async fn identity(&self, method: &str, body: Value) -> Result<Value> {
        let url = self.firebase(
            "identitytoolkit.googleapis.com",
            &format!("accounts:{method}"),
        );
        self.answer(self.http.post(url).json(&body)).await
    }
    fn keep(&self, token: Option<String>, seconds: &Value) {
        let lasts = seconds
            .as_str()
            .and_then(|s| s.parse().ok())
            .unwrap_or(3600);
        // Renewed five minutes early: clocks differ.
        *self.token.borrow_mut() = token.map(|text| Token {
            text,
            until: chrono::Utc::now().timestamp() + lasts - 300,
        });
    }
    async fn enter(&self, method: &str, mut body: Value) -> Result<Session> {
        body["returnSecureToken"] = true.into();
        let a = self.identity(method, body).await?;
        let (Some(uid), Some(refresh)) = (text(&a["localId"]), text(&a["refreshToken"])) else {
            return Err(Error::SignIn("UNKNOWN".into()));
        };
        let token = text(&a["idToken"]);
        let known = self.identity("lookup", json!({"idToken": token})).await?;
        let google = known["users"][0]["providerUserInfo"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|p| p["providerId"] == "google.com");
        self.keep(token, &a["expiresIn"]);
        Ok(Session {
            uid,
            email: text(&a["email"]).or(text(&known["users"][0]["email"])),
            google,
            refresh,
        })
    }
    pub async fn sign_in(&self, email: &str, password: &str) -> Result<Session> {
        self.enter(
            "signInWithPassword",
            json!({"email": email, "password": password}),
        )
        .await
    }
    pub async fn register(&self, email: &str, password: &str) -> Result<Session> {
        self.enter("signUp", json!({"email": email, "password": password}))
            .await
    }
    /// With the ID token Google gave this app.
    pub async fn sign_in_google(&self, id_token: &str) -> Result<Session> {
        let fields = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("id_token", id_token)
            .append_pair("providerId", "google.com")
            .finish();
        self.enter("signInWithIdp", json!({"postBody": fields, "requestUri": "http://localhost", "returnIdpCredential": false})).await
    }
    pub async fn reset_password(&self, email: &str) -> Result<()> {
        self.identity(
            "sendOobCode",
            json!({"requestType": "PASSWORD_RESET", "email": email}),
        )
        .await
        .map(drop)
    }
    pub async fn is_verified(&self, session: &Session) -> Result<bool> {
        let token = self.token(session, false).await?;
        let known = self.identity("lookup", json!({"idToken": token})).await?;
        Ok(known["users"][0]["emailVerified"] == true)
    }
    /// Sends a link that shows the address is theirs.
    pub async fn verify_email(&self, session: &Session) -> Result<()> {
        let token = self.token(session, false).await?;
        self.identity(
            "sendOobCode",
            json!({"requestType": "VERIFY_EMAIL", "idToken": token}),
        )
        .await
        .map(drop)
    }
    pub fn forget(&self) {
        *self.token.borrow_mut() = None;
    }
    async fn token(&self, session: &Session, fresh: bool) -> Result<String> {
        if !fresh
            && let Some(t) = &*self.token.borrow()
            && t.until > chrono::Utc::now().timestamp()
        {
            return Ok(t.text.clone());
        }
        let url = self.firebase("securetoken.googleapis.com", "token");
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", session.refresh.as_str()),
        ];
        let a = self
            .answer(self.http.post(url).form(&form))
            .await
            .map_err(|e| match e {
                // The password was changed, or the account is gone.
                Error::SignIn(name)
                    if name != "TOO_MANY_ATTEMPTS_TRY_LATER" && name != "QUOTA_EXCEEDED" =>
                {
                    Error::SignedOut
                }
                Error::SignIn(name) => Error::Server(429, name),
                e => e,
            })?;
        let token = text(&a["id_token"]).ok_or(Error::SignedOut)?;
        self.keep(Some(token.clone()), &a["expires_in"]);
        Ok(token)
    }

    // The server

    async fn send(
        &self,
        session: &Session,
        method: &Method,
        path: &str,
        body: Option<&Value>,
        fresh: bool,
    ) -> Result<Response> {
        // A language model thinks for a while.
        let wait = if path.starts_with("/api/nvidia/") {
            90
        } else {
            30
        };
        let token = self.token(session, fresh).await?;
        let mut r = self
            .http
            .request(method.clone(), format!("{}{path}", self.config.site))
            .bearer_auth(token)
            .timeout(Duration::from_secs(wait));
        if let Some(body) = body {
            r = r.json(body);
        }
        r.send().await.map_err(offline)
    }
    pub async fn call(
        &self,
        session: &Session,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value> {
        let mut res = self.send(session, &method, path, body, false).await?;
        if res.status() == 401 {
            res = self.send(session, &method, path, body, true).await?;
        }
        let status = res.status();
        let text = res.text().await.map_err(offline)?;
        // Not JSON: an error page from a proxy.
        let value = serde_json::from_str::<Value>(&text).unwrap_or_default();
        if status.is_success() {
            Ok(value)
        } else {
            Err(Error::Server(
                status.as_u16(),
                value["error"]
                    .as_str()
                    .map_or_else(|| format!("HTTP {status}"), str::to_owned),
            ))
        }
    }
    pub async fn get(&self, session: &Session, path: &str) -> Result<Value> {
        self.call(session, Method::GET, path, None).await
    }
    /// Something everyone may read.
    pub async fn text(&self, path: &str) -> Result<String> {
        self.page(&format!("{}{path}", self.config.site)).await
    }
    pub async fn page(&self, url: &str) -> Result<String> {
        let request = self.http.get(url).timeout(Duration::from_secs(20));
        let answer = request.send().await.map_err(offline)?;
        match answer.status() {
            s if s.is_success() => answer.text().await.map_err(offline),
            s => Err(Error::Server(s.as_u16(), format!("HTTP {s}"))),
        }
    }
    /// Google takes only what it is asked for with the user's leave.
    pub async fn at_google(&self, url: &str, token: &str) -> Result<Value> {
        let request = self.http.get(url).bearer_auth(token);
        let answer = request.timeout(Duration::from_secs(30)).send();
        let answer = answer.await.map_err(offline)?;
        match answer.status() {
            s if s.is_success() => answer.json().await.map_err(offline),
            s => Err(Error::Server(s.as_u16(), format!("HTTP {s}"))),
        }
    }
    /// A question to a model on this computer, which may be slow.
    pub async fn post(&self, url: &str, body: &Value) -> Result<Value> {
        let request = self.http.post(url).json(body);
        let answer = request.timeout(Duration::from_secs(600)).send();
        let answer = answer.await.map_err(offline)?;
        match answer.status() {
            s if s.is_success() => answer.json().await.map_err(offline),
            s => Err(Error::Server(s.as_u16(), format!("HTTP {s}"))),
        }
    }
    pub async fn events(&self, ticket: &str) -> Result<Response> {
        let request = self
            .http
            .get(format!("{}/api/events", self.config.site))
            .query(&[("t", ticket)]);
        let answer = request.send().await.map_err(offline)?;
        match answer.status() {
            s if s.is_success() => Ok(answer),
            s => Err(Error::Server(s.as_u16(), format!("HTTP {s}"))),
        }
    }
}
