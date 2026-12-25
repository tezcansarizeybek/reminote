// Choices of the desktop shell. Window sizes are kept by the window-state plugin.
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, sync::Mutex};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub autostart_set: bool,
    pub today_open: bool,
    pub today_pinned: bool,
    pub today_placed: bool,
    /// The wheel opens over files dragged outside the app too.
    pub island: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            autostart_set: false,
            today_open: false,
            today_pinned: true,
            today_placed: false,
            island: true,
        }
    }
}
pub struct Store(PathBuf, Mutex<Settings>);
impl Store {
    pub fn load(path: PathBuf) -> Self {
        let saved = fs::read(&path)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok());
        Self(path, Mutex::new(saved.unwrap_or_default()))
    }
    pub fn get(&self) -> Settings {
        self.1.lock().map(|s| s.clone()).unwrap_or_default()
    }
    pub fn set(&self, change: impl FnOnce(&mut Settings)) {
        if let Ok(mut s) = self.1.lock() {
            change(&mut s);
            let _ = fs::write(&self.0, serde_json::to_vec(&*s).unwrap_or_default());
        }
    }
}
