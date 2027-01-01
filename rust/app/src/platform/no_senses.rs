//! A phone has all of these, but the app in Rust cannot reach them there yet.
use crate::language::either;
use image::GrayImage;

fn not_yet() -> String {
    either("Telefonda henüz yok.", "Not on a phone yet.")
}
pub fn missing(_speech: bool) -> u64 {
    0
}
pub async fn read_picture(_bytes: Vec<u8>, _progress: impl Fn(f64)) -> Result<String, String> {
    Err(not_yet())
}
pub async fn sound_of(_bytes: Vec<u8>, _ending: String) -> Result<Vec<f32>, String> {
    Err(not_yet())
}
pub async fn write_down(
    _sound: Vec<f32>,
    _language: String,
    _progress: impl Fn(f64),
) -> Result<String, String> {
    Err(not_yet())
}
pub fn forget_listener() {}
pub struct Microphone;
impl Microphone {
    pub async fn start() -> Result<Self, String> {
        Err(not_yet())
    }
    pub fn take(&mut self) -> Vec<f32> {
        vec![]
    }
}
pub type Seen = (GrayImage, String);
pub struct Camera;
impl Camera {
    pub async fn start() -> Result<Self, String> {
        Err(not_yet())
    }
    pub fn look(&mut self) -> Option<Seen> {
        None
    }
}
