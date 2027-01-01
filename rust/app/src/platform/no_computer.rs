//! A browser tells none of this but its battery (senses_web.rs).
pub struct Stats {
    pub processor: f64,
    pub memory: (u64, u64),
    pub disk: (u64, u64),
}
pub async fn stats() -> Option<Stats> {
    None
}
#[derive(Clone, PartialEq)]
pub struct OnDesktop {
    pub name: String,
    pub is_folder: bool,
}
pub fn on_desktop() -> Option<Vec<OnDesktop>> {
    None
}
pub fn open_on_desktop(_item: &OnDesktop) -> Result<(), String> {
    Err(String::new())
}
/// Only a computer makes one.
#[allow(dead_code)]
#[derive(Clone, PartialEq)]
pub enum Copied {
    Text(String),
    Picture(Vec<u8>),
}
pub struct Copies;
impl Copies {
    pub fn new() -> Option<Self> {
        None
    }
    pub fn next(&mut self) -> Option<Copied> {
        None
    }
}
pub fn copy_again(_what: &Copied) -> bool {
    false
}
