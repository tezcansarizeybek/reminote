use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use x509_parser::prelude::*;

#[derive(Clone, Debug)]
pub struct User {
    pub uid: String,
    pub email: Option<String>,
    pub verified: bool,
}
impl User {
    pub fn admin(&self) -> bool {
        self.verified
            && self.email.as_ref().is_some_and(|s| {
                !s.is_empty()
                    && env::var("ADMIN_EMAILS")
                        .unwrap_or_default()
                        .split(',')
                        .any(|email| email.trim().to_lowercase() == *s)
            })
    }
    pub fn scope(&self) -> String {
        format!("u:{}", self.uid)
    }
}
pub struct Verifier {
    pub project: String,
    pub emulator: bool,
    keys: tokio::sync::Mutex<(Instant, HashMap<String, DecodingKey>)>,
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
impl Verifier {
    pub fn new(project: String, emulator: bool) -> Self {
        Self {
            project,
            emulator,
            keys: tokio::sync::Mutex::new((Instant::now(), HashMap::new())),
        }
    }
    pub fn fixture(project: String, key: DecodingKey) -> Self {
        Self {
            project,
            emulator: false,
            keys: tokio::sync::Mutex::new((
                Instant::now() + Duration::from_secs(3600),
                HashMap::from([("k1".into(), key)]),
            )),
        }
    }
    async fn key(&self, kid: &str, client: &reqwest::Client) -> Result<DecodingKey> {
        let mut cache = self.keys.lock().await;
        if cache.0 <= Instant::now() {
            let response=client.get("https://www.googleapis.com/robot/v1/metadata/x509/securetoken@system.gserviceaccount.com").timeout(Duration::from_secs(10)).send().await?.error_for_status()?;
            let ttl = response
                .headers()
                .get("cache-control")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| {
                    s.split(',')
                        .find_map(|x| x.trim().strip_prefix("max-age=")?.parse::<u64>().ok())
                })
                .unwrap_or(3600);
            let mut keys = HashMap::new();
            for (id, pem) in response.json::<HashMap<String, String>>().await? {
                let (_, pem) =
                    parse_x509_pem(pem.as_bytes()).map_err(|_| anyhow!("invalid certificate"))?;
                let cert = pem.parse_x509()?;
                keys.insert(
                    id,
                    DecodingKey::from_rsa_der(&cert.public_key().subject_public_key.data),
                );
            }
            *cache = (
                Instant::now() + Duration::from_secs(ttl.saturating_sub(60).clamp(1, 86400)),
                keys,
            );
        }
        cache
            .1
            .get(kid)
            .cloned()
            .ok_or_else(|| bad(401, "unknown key"))
    }
    pub async fn verify(&self, token: &str, client: &reqwest::Client) -> Result<User> {
        let invalid = || bad(401, "invalid token");
        let iss = format!("https://securetoken.google.com/{}", self.project);
        let claims: Value = if self.emulator {
            let pieces = token.split('.').collect::<Vec<_>>();
            ensure!(pieces.len() == 3 && pieces[2].is_empty(), invalid());
            let part = |s: &str| {
                serde_json::from_slice::<Value>(&URL_SAFE_NO_PAD.decode(s).unwrap_or_default())
                    .map_err(|_| invalid())
            };
            ensure!(part(pieces[0])?["alg"] == "none", invalid());
            part(pieces[1])?
        } else {
            let header = decode_header(token).map_err(|_| invalid())?;
            ensure!(header.alg == Algorithm::RS256, invalid());
            let key = self.key(&header.kid.ok_or_else(invalid)?, client).await?;
            let mut validation = Validation::new(Algorithm::RS256);
            validation.leeway = 0;
            validation.set_issuer(&[&iss]);
            validation.set_audience(&[&self.project]);
            decode::<Value>(token, &key, &validation)
                .map_err(|_| invalid())?
                .claims
        };
        let now = now();
        ensure!(
            claims["iss"] == iss
                && claims["aud"] == self.project
                && claims["exp"].as_u64().is_some_and(|e| e > now)
                && claims["iat"].as_u64().is_some_and(|i| i <= now + 300),
            invalid()
        );
        let uid = claims["sub"]
            .as_str()
            .filter(|s| valid_id(s))
            .ok_or_else(invalid)?
            .to_owned();
        Ok(User {
            uid,
            email: claims["email"].as_str().map(|e| e.trim().to_lowercase()),
            verified: claims["email_verified"] == true,
        })
    }
}
