//! Encryption of the records, for every client written in Rust. The format is the one of web/src/crypto.ts and
//! of the earlier Flutter app: AES-256-GCM with a 12-byte nonce, the 16-byte tag apart from the ciphertext, and
//! the document's path as associated data. Files in tests/ made by either side are opened by the other.
use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, Payload},
};
use base64::{
    Engine,
    prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD},
};
use hmac::Hmac;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

const PURPOSE: &str = "reminote.firestore.v1";
const WRAP_PURPOSE: &str = "reminote.key-wrap.v1";
const SPACE_PURPOSE: &str = "reminote.space-key.v1";
const WRAP_ITERATIONS: u32 = 120_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    RecoveryKey,
    Version,
    /// A field is missing, not base64 or of the wrong length.
    Record,
    /// The key or the path does not match, or the record was changed.
    Mismatch,
    Random,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Self::RecoveryKey => "Invalid recovery key",
            Self::Version => "Unknown encrypted record version",
            Self::Record => "Invalid encrypted record",
            Self::Mismatch => "The record cannot be opened with this key",
            Self::Random => "No random numbers",
        })
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;
type Key = Zeroizing<[u8; 32]>;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Envelope {
    pub v: u32,
    pub nonce: String,
    pub ciphertext: String,
    pub tag: String,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PasswordWrap {
    #[serde(flatten)]
    pub envelope: Envelope,
    pub iterations: u32,
    pub salt: String,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SpaceWrap {
    #[serde(flatten)]
    pub envelope: Envelope,
    pub epk: String,
}
/// An account's key pair for shared spaces.
#[derive(Serialize, Deserialize, Clone)]
pub struct Identity {
    pub private: String,
    pub public: String,
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| Error::Random)?;
    Ok(bytes)
}
fn bytes<const N: usize>(text: &str) -> Result<[u8; N]> {
    BASE64_STANDARD
        .decode(text)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(Error::Record)
}
/// What JavaScript's trim() takes away.
fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c == '\u{feff}' || c.is_whitespace() && c != '\u{85}')
}
fn recovery_bytes(key: &str) -> Result<Key> {
    let raw = Zeroizing::new(
        BASE64_URL_SAFE_NO_PAD
            .decode(trim(key))
            .map_err(|_| Error::RecoveryKey)?,
    );
    raw.as_slice()
        .try_into()
        .map(Zeroizing::new)
        .map_err(|_| Error::RecoveryKey)
}
pub fn generate_recovery_key() -> Result<String> {
    Ok(BASE64_URL_SAFE_NO_PAD.encode(random::<32>()?))
}

fn seal(key: &Key, plain: &[u8], aad: &[u8]) -> Result<Envelope> {
    let nonce = random::<12>()?;
    let cipher = Aes256Gcm::new(key.as_slice().into());
    let mut out = cipher
        .encrypt(&nonce.into(), Payload { msg: plain, aad })
        .map_err(|_| Error::Record)?;
    let tag = out.split_off(out.len() - 16);
    Ok(Envelope {
        v: 1,
        nonce: BASE64_STANDARD.encode(nonce),
        ciphertext: BASE64_STANDARD.encode(out),
        tag: BASE64_STANDARD.encode(tag),
    })
}
fn open(key: &Key, e: &Envelope, aad: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if e.v != 1 {
        return Err(Error::Version);
    }
    let (nonce, tag) = (bytes::<12>(&e.nonce)?, bytes::<16>(&e.tag)?);
    let mut joined = BASE64_STANDARD
        .decode(&e.ciphertext)
        .map_err(|_| Error::Record)?;
    if joined.is_empty() {
        return Err(Error::Record);
    }
    joined.extend(tag);
    Aes256Gcm::new(key.as_slice().into())
        .decrypt(&nonce.into(), Payload { msg: &joined, aad })
        .map(Zeroizing::new)
        .map_err(|_| Error::Mismatch)
}

/// Opens and seals the records of an account or of a shared space.
pub struct Cipher(Key);
impl Cipher {
    pub fn from_recovery_key(key: &str) -> Result<Self> {
        recovery_bytes(key).map(Self)
    }
    fn aad(path: &str) -> Vec<u8> {
        serde_json::json!([PURPOSE, path]).to_string().into_bytes()
    }
    pub fn seal_bytes(&self, plain: &[u8], path: &str) -> Result<Envelope> {
        seal(&self.0, plain, &Self::aad(path))
    }
    pub fn open_bytes(&self, e: &Envelope, path: &str) -> Result<Zeroizing<Vec<u8>>> {
        open(&self.0, e, &Self::aad(path))
    }
    pub fn seal<T: Serialize>(&self, record: &T, path: &str) -> Result<Envelope> {
        let plain = Zeroizing::new(serde_json::to_vec(record).map_err(|_| Error::Record)?);
        self.seal_bytes(&plain, path)
    }
    pub fn open<T: DeserializeOwned>(&self, e: &Envelope, path: &str) -> Result<T> {
        serde_json::from_slice(&self.open_bytes(e, path)?).map_err(|_| Error::Record)
    }
    /// A record that only tells whether a key is the right one.
    pub fn verifier(&self, path: &str) -> Result<Envelope> {
        self.seal(&serde_json::json!({"valid": true}), path)
    }
    pub fn verify(&self, e: &Envelope, path: &str) -> bool {
        self.open::<serde_json::Value>(e, path)
            .is_ok_and(|v| v["valid"] == true)
    }
}

// The account's key under a password

fn password_key(email: &str, password: &str, salt: &[u8], iterations: u32) -> Key {
    let mut long = salt.to_vec();
    long.extend(trim(email).to_lowercase().as_bytes());
    let mut key = Zeroizing::new([0; 32]);
    // Only a key of no length at all is refused, and HMAC takes that too.
    let _ =
        pbkdf2::pbkdf2::<Hmac<Sha256>>(password.as_bytes(), &long, iterations, key.as_mut_slice());
    key
}
/// What is kept of the PIN that opens the app on this device, as web/src/lock.ts makes it.
pub fn pin_hash(pin: &str, salt: &str) -> String {
    let mut hash = [0; 32];
    let _ = pbkdf2::pbkdf2::<Hmac<Sha256>>(pin.as_bytes(), salt.as_bytes(), 400_000, &mut hash);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}
fn wrap_aad(uid: &str) -> String {
    format!("{WRAP_PURPOSE}:{uid}")
}
pub fn wrap_with_password(
    recovery: &str,
    email: &str,
    password: &str,
    uid: &str,
) -> Result<PasswordWrap> {
    recovery_bytes(recovery)?;
    let salt = random::<16>()?;
    let key = password_key(email, password, &salt, WRAP_ITERATIONS);
    Ok(PasswordWrap {
        envelope: seal(&key, trim(recovery).as_bytes(), wrap_aad(uid).as_bytes())?,
        iterations: WRAP_ITERATIONS,
        salt: BASE64_STANDARD.encode(salt),
    })
}
/// The account's key, or None when the e-mail or the password no longer matches.
pub fn unwrap_with_password(
    w: &PasswordWrap,
    email: &str,
    password: &str,
    uid: &str,
) -> Result<Option<String>> {
    if w.envelope.v != 1 || !(10_000..=2_000_000).contains(&w.iterations) {
        return Err(Error::Version);
    }
    let Ok(salt) = BASE64_STANDARD.decode(&w.salt) else {
        return Ok(None);
    };
    let key = password_key(email, password, &salt, w.iterations);
    Ok(recovery_from(open(
        &key,
        &w.envelope,
        wrap_aad(uid).as_bytes(),
    )))
}
fn recovery_from(plain: Result<Zeroizing<Vec<u8>>>) -> Option<String> {
    let key = String::from_utf8(plain.ok()?.to_vec()).ok()?;
    recovery_bytes(&key).ok()?;
    Some(key)
}

// A space's key for each of its members: a fresh X25519 exchange with the member's public key, then HKDF

pub fn generate_identity() -> Result<Identity> {
    let private = StaticSecret::from(random::<32>()?);
    Ok(Identity {
        public: BASE64_STANDARD.encode(PublicKey::from(&private)),
        private: BASE64_STANDARD.encode(private.to_bytes()),
    })
}
/// Which space, member and version of the key a wrap is for.
pub struct Member<'a> {
    pub space: &'a str,
    pub uid: &'a str,
    pub version: u32,
}
impl Member<'_> {
    fn context(&self) -> String {
        format!("{}:{}:{}", self.space, self.uid, self.version)
    }
    fn aad(&self) -> String {
        format!("{SPACE_PURPOSE}:{}", self.context())
    }
    fn key(&self, private: &StaticSecret, public: [u8; 32]) -> Result<Key> {
        let shared = private.diffie_hellman(&PublicKey::from(public));
        // A public key of low order would make a secret everybody knows; browsers refuse it as well.
        if !shared.was_contributory() {
            return Err(Error::Mismatch);
        }
        let mut key = Zeroizing::new([0; 32]);
        hkdf::Hkdf::<Sha256>::new(Some(SPACE_PURPOSE.as_bytes()), shared.as_bytes())
            .expand(self.context().as_bytes(), key.as_mut_slice())
            .map_err(|_| Error::Record)?;
        Ok(key)
    }
}
pub fn wrap_space_key(space_key: &str, public: &str, member: &Member) -> Result<SpaceWrap> {
    recovery_bytes(space_key)?;
    let once = StaticSecret::from(random::<32>()?);
    let key = member.key(&once, bytes(public)?)?;
    Ok(SpaceWrap {
        envelope: seal(&key, space_key.as_bytes(), member.aad().as_bytes())?,
        epk: BASE64_STANDARD.encode(PublicKey::from(&once)),
    })
}
/// The space's key, or None when the wrap was not made for this identity.
pub fn unwrap_space_key(w: &SpaceWrap, identity: &Identity, member: &Member) -> Option<String> {
    let private = StaticSecret::from(bytes::<32>(&identity.private).ok()?);
    let key = member.key(&private, bytes(&w.epk).ok()?).ok()?;
    recovery_from(open(&key, &w.envelope, member.aad().as_bytes()))
}
