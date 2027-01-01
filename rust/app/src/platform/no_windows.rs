/// The programs of the desktop app are not here.
pub const HAS_WINDOWS: bool = false;
pub fn open_window(_kind: &str) -> Result<(), String> {
    Err(String::new())
}
pub fn open_aimece(_client: &reminote_client::Client) -> Result<(), String> {
    Err(String::new())
}
pub fn forget_aimece() {}
