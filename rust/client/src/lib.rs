//! Account, sync and offline records of Reminote's clients in Rust. It knows nothing of windows: an
//! application makes a [`Client`], signs in, opens the encryption and then reads and saves records, which are
//! on this device at once and reach the server when it can be reached.
//!
//! Everything runs on one thread. The rules are those of web/src/sync.ts, whose clients share the server.
pub mod account;
pub mod ai;
mod api;
pub mod events;
pub mod files;
mod head;
pub mod me;
pub mod merge;
pub mod spaces;
pub mod store;
pub mod sync;
mod text;

pub use account::{Client, Protection, SignIn};
pub use api::Config;
pub use sync::Place;

/// A record as its collection keeps it. Keys that begin with `_` stay on this device.
pub type Doc = serde_json::Map<String, serde_json::Value>;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The server cannot be reached; what is on this device goes on working.
    Offline,
    /// The server's answer to a request it did not accept.
    Server(u16, String),
    /// Firebase's name for what was wrong with a sign-in, such as `EMAIL_EXISTS`.
    SignIn(String),
    SignedOut,
    /// The encryption is not open.
    Locked,
    /// A shared space this account may only read.
    ReadOnly,
    Vault(reminote_vault::Error),
    Store(String),
}
pub type Result<T> = std::result::Result<T, Error>;
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Offline => f.write_str("The server cannot be reached"),
            Self::Server(code, text) => write!(f, "{text} ({code})"),
            Self::SignIn(name) => f.write_str(name),
            Self::SignedOut => f.write_str("Signed out"),
            Self::Locked => f.write_str("The encryption is not open"),
            Self::ReadOnly => f.write_str("This space can only be read"),
            Self::Vault(e) => e.fmt(f),
            Self::Store(e) => write!(f, "Local records: {e}"),
        }
    }
}
impl std::error::Error for Error {}
impl Error {
    /// Trying again later can help.
    pub fn passes(&self) -> bool {
        match self {
            Self::Offline => true,
            Self::Server(code, _) => *code >= 500 || matches!(code, 401 | 408 | 429),
            _ => false,
        }
    }
}
impl From<reminote_vault::Error> for Error {
    fn from(e: reminote_vault::Error) -> Self {
        Self::Vault(e)
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Store(e.to_string())
    }
}
/// 24 hexadecimal digits, like the ids of the other clients.
pub use reminote_vault::pin_hash;
pub fn new_id() -> Result<String> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|_| reminote_vault::Error::Random)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
/// The moment as JavaScript's toISOString writes it; these are compared as texts.
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
