// Choices of the desktop shell. Window sizes are kept by the window-state plugin.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Mutex};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Starts with the computer, until it is switched off in the tray.
    pub autostart: bool,
    pub today_open: bool,
    pub today_pinned: bool,
    pub today_placed: bool,
    /// The wheel opens over files dragged outside the app too.
    pub island: bool,
    /// Copied texts and pictures are kept on the shelf; off until the user asks for it.
    pub shelf: bool,
    /// What was just copied hangs down from the top of the screen for a moment.
    pub shelf_notice: bool,
    /// Home screen widgets on the desktop, and whether they are shown.
    pub widgets: Vec<String>,
    pub widgets_on: bool,
    pub widgets_placed: Vec<String>,
    /// The ones that cannot be moved or resized.
    pub widgets_pinned: Vec<String>,
    /// They keep to the grid.
    pub widgets_grid: bool,
    pub widget_sizes: BTreeMap<String, (f64, f64)>,
    /// Where each one belongs, the screen it prefers first.
    pub widget_spots: BTreeMap<String, Vec<Spot>>,
}
/// A place on one screen, from its top left corner and without its scale.
#[derive(Clone, Serialize, Deserialize)]
pub struct Spot {
    pub screen: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            autostart: true,
            today_open: false,
            today_pinned: true,
            today_placed: false,
            island: true,
            shelf: false,
            shelf_notice: true,
            widgets: vec![],
            widgets_on: true,
            widgets_placed: vec![],
            widgets_pinned: vec![],
            widgets_grid: true,
            widget_sizes: BTreeMap::new(),
            widget_spots: BTreeMap::new(),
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
