// Access tokens of a Google service account, for push notifications and Google Play.
use super::*;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};

pub const TOKENS: &str = "https://oauth2.googleapis.com/token";

pub struct Account {
    email: String,
    key: EncodingKey,
    scope: &'static str,
    /** Where tokens are asked for. */
    url: String,
    cache: tokio::sync::Mutex<(String, u64)>,
}
impl Account {
    /** From the service account's key file, already parsed. */
    pub fn new(v: &Value, scope: &'static str, url: String) -> Result<Self> {
        Ok(Self {
            email: string(&v["client_email"]).into(),
            key: EncodingKey::from_rsa_pem(string(&v["private_key"]).as_bytes())?,
            scope,
            url,
            cache: Default::default(),
        })
    }
    pub async fn token(&self, client: &reqwest::Client) -> Result<String> {
        let mut access = self.cache.lock().await;
        let now = auth::now();
        if access.1 <= now {
            let assertion = encode(
                &Header::new(Algorithm::RS256),
                &json!({"iss":self.email,"scope":self.scope,"aud":self.url,"iat":now,"exp":now+3600}),
                &self.key,
            )?;
            let res: Value = client
                .post(&self.url)
                .form(&[
                    ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
                    ("assertion", &assertion),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            *access = (
                res["access_token"]
                    .as_str()
                    .ok_or_else(|| anyhow!("access token missing"))?
                    .into(),
                now + res["expires_in"].as_u64().unwrap_or(0).min(3300),
            );
        }
        Ok(access.0.clone())
    }
    /** After a 401: the next call asks for a new one. */
    pub async fn forget(&self) {
        self.cache.lock().await.1 = 0;
    }
}
