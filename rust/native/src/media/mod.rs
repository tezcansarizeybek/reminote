//! Sound and video for the recorder, the player and the video editor: FFmpeg decodes and encodes, this
//! side draws and plays. FFmpeg is the copy the desktop app fetches for the File Island, or the system's.
pub mod playback;
pub mod sound;
pub mod tools;

use crate::common::tr;
use eframe::egui;
use std::path::PathBuf;
pub use tools::{Info, Tools, command, probe};

pub const VIDEO: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "m4v", "mpg", "mpeg", "ts", "m2ts", "mts", "wmv", "flv",
    "3gp", "ogv", "vob", "gif",
];
pub const AUDIO: &[&str] = &[
    "mp3", "m4a", "aac", "flac", "wav", "ogg", "opus", "oga", "wma", "aiff", "aif", "mka", "ac3",
];
pub const PICTURE: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];

pub fn is(path: &std::path::Path, kinds: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| kinds.contains(&e.to_lowercase().as_str()))
}
/// 75.3 becomes 1:15 and 3675 becomes 1:01:15.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
/// A number as FFmpeg's filters want it.
pub fn num(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').into()
}
/// A new file in a folder of the user: `name`, or `name (2)` when that is taken.
pub fn free(dir: &std::path::Path, name: &str, ext: &str) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{name}.{ext}")),
            _ => dir.join(format!("{name} ({n}).{ext}")),
        })
        .find(|p| !p.exists())
        .unwrap_or_default()
}
pub fn videos_dir() -> PathBuf {
    let dir = dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}
/// Stands in for a window's content until FFmpeg is there.
pub struct Gate {
    tools: Option<Tools>,
    progress: Option<f32>,
    error: Option<String>,
}
impl Default for Gate {
    fn default() -> Self {
        Self {
            tools: Tools::find(),
            progress: None,
            error: None,
        }
    }
}
impl Gate {
    pub fn tools(&self) -> Option<Tools> {
        self.tools.clone()
    }
    /// What the desktop app tells about the download.
    pub fn hear(&mut self, line: &str) {
        let Some(news) = line.strip_prefix("ffmpeg ") else {
            return;
        };
        if news == "ready" {
            self.tools = Tools::find();
            self.progress = None;
        } else if let Ok(done) = news.parse() {
            self.progress = Some(done);
        } else {
            self.progress = None;
            self.error = Some(news.trim_start_matches("error ").into());
        }
    }
    pub fn ask(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            ui.heading(tr("FFmpeg gerekiyor", "FFmpeg is needed"));
            ui.label(tr(
                "Ses ve görüntü FFmpeg ile bu bilgisayarda işlenir.",
                "Sound and video are handled by FFmpeg on this computer.",
            ));
            if let Some(done) = self.progress {
                ui.add(
                    egui::ProgressBar::new(done)
                        .desired_width(260.)
                        .show_percentage(),
                );
            } else if cfg!(any(
                windows,
                all(target_os = "macos", target_arch = "aarch64")
            )) && std::env::var_os("REMINOTE_ORDERS").is_some()
            {
                if ui
                    .button(tr(
                        "İndir (bir kez, 40–115 MB)",
                        "Download (once, 40–115 MB)",
                    ))
                    .clicked()
                {
                    self.error = None;
                    self.progress = Some(0.);
                    println!("ffmpeg install");
                }
            } else {
                ui.label(tr(
                    "Paket yöneticinden “ffmpeg” paketini kur, sonra Yeniden dene’ye bas.",
                    "Install the “ffmpeg” package, then press Try again.",
                ));
            }
            if self.progress.is_none() && ui.button(tr("Yeniden dene", "Try again")).clicked() {
                self.tools = Tools::find();
            }
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times_and_numbers() {
        assert_eq!(clock(75.3), "1:15");
        assert_eq!(clock(3675.), "1:01:15");
        assert_eq!(
            (num(2.), num(0.25), num(100.)),
            ("2".into(), "0.25".into(), "100".into())
        );
    }
    #[test]
    fn kinds() {
        assert!(is("a/B.MP4".as_ref(), VIDEO) && !is("a.txt".as_ref(), VIDEO));
    }
}
