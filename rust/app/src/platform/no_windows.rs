/// The programs of the desktop app are not here.
pub const HAS_WINDOWS: bool = false;
pub fn open_window(_kind: &str) -> Result<(), String> {
    Err(String::new())
}
pub fn open_aimece(_client: &reminote_client::Client) -> Result<(), String> {
    Err(String::new())
}
pub fn forget_aimece() {}
pub struct Copy;
impl Copy {
    pub fn open(_name: &str, _bytes: &[u8]) -> Result<Self, String> {
        Err(String::new())
    }
    pub fn changed(&mut self) -> Option<Vec<u8>> {
        None
    }
}
