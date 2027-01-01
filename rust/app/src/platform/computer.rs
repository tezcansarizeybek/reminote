//! What this computer can tell: how busy it is, its battery, what lies on its desktop, and what was copied on it.
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Share of the processor, and used and whole memory and disk in bytes.
pub struct Stats {
    pub processor: f64,
    pub memory: (u64, u64),
    pub disk: (u64, u64),
}
pub async fn stats() -> Option<Stats> {
    let ask = || {
        let mut s = sysinfo::System::new();
        s.refresh_cpu_usage();
        std::thread::sleep(Duration::from_millis(500));
        s.refresh_cpu_usage();
        s.refresh_memory();
        let disks = sysinfo::Disks::new_with_refreshed_list();
        let dir = super::data_dir();
        let disk = disks
            .list()
            .iter()
            .filter(|d| dir.starts_with(d.mount_point()))
            .max_by_key(|d| d.mount_point().as_os_str().len());
        Stats {
            processor: f64::from(s.global_cpu_usage()),
            memory: (
                s.total_memory().saturating_sub(s.available_memory()),
                s.total_memory(),
            ),
            disk: disk.map_or((0, 0), |d| {
                (d.total_space() - d.available_space(), d.total_space())
            }),
        }
    };
    tokio::task::spawn_blocking(ask).await.ok()
}
/// How full it is from 0 to 1, whether it is charging, and the seconds left until it is full or empty.
pub async fn battery() -> Option<(f64, bool, Option<u64>)> {
    use battery::{State, units::time::second};
    let ask = || {
        let b = battery::Manager::new()
            .ok()?
            .batteries()
            .ok()?
            .next()?
            .ok()?;
        let charging = matches!(b.state(), State::Charging | State::Full);
        let left = if charging {
            b.time_to_full()
        } else {
            b.time_to_empty()
        };
        Some((
            f64::from(b.state_of_charge().value),
            charging,
            left.map(|t| t.get::<second>() as u64),
        ))
    };
    tokio::task::spawn_blocking(ask).await.ok().flatten()
}

#[derive(Clone, PartialEq)]
pub struct OnDesktop {
    pub name: String,
    pub is_folder: bool,
    path: PathBuf,
}
#[cfg(windows)]
fn hidden(item: &std::fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    item.metadata()
        .is_ok_and(|m| m.file_attributes() & (0x2 | 0x4) != 0)
}
#[cfg(not(windows))]
fn hidden(item: &std::fs::DirEntry) -> bool {
    item.file_name().to_string_lossy().starts_with('.')
}
/// The user's desktop, and on Windows the one all users share. None when it cannot be read.
pub fn on_desktop() -> Option<Vec<OnDesktop>> {
    let list = |folder: &Path| -> Option<Vec<OnDesktop>> {
        Some(
            folder
                .read_dir()
                .ok()?
                .flatten()
                .filter(|i| !hidden(i))
                .map(|i| {
                    let (name, path) = (i.file_name().to_string_lossy().into_owned(), i.path());
                    let shown = ["lnk", "url", "desktop"]
                        .iter()
                        .find_map(|e| name.strip_suffix(&format!(".{e}")))
                        .unwrap_or(&name);
                    OnDesktop {
                        name: shown.to_owned(),
                        is_folder: path.is_dir(),
                        path,
                    }
                })
                .collect(),
        )
    };
    let own = dirs::desktop_dir().or_else(|| Some(dirs::home_dir()?.join("Desktop")));
    let mut all = list(&own?)?;
    if cfg!(windows)
        && let Some(public) = std::env::var_os("PUBLIC")
    {
        all.extend(list(&PathBuf::from(public).join("Desktop")).unwrap_or_default());
    }
    all.sort_by_cached_key(|i| (!i.is_folder, i.name.to_lowercase()));
    all.truncate(300);
    Some(all)
}
pub fn open_on_desktop(item: &OnDesktop) -> Result<(), String> {
    if cfg!(target_os = "linux") && item.path.extension().is_some_and(|e| e == "desktop") {
        return std::process::Command::new("gio")
            .arg("launch")
            .arg(&item.path)
            .spawn()
            .map(drop)
            .map_err(|e| e.to_string());
    }
    open::that_detached(&item.path).map_err(|e| e.to_string())
}

#[derive(Clone, PartialEq)]
pub enum Copied {
    Text(String),
    /// A PNG file
    Picture(Vec<u8>),
}
const LONGEST: usize = 200_000;
const LARGEST: usize = 60_000_000;
/// Notices what is copied for as long as it is kept.
pub struct Copies {
    watch: reminote_copies::Watch,
    seen: u64,
    /// When something new was noticed: the program that copies may still hold the clipboard.
    since: Option<Instant>,
}
impl Copies {
    pub fn new() -> Option<Self> {
        let mut watch = reminote_copies::Watch::new()?;
        Some(Self {
            seen: watch.count(),
            watch,
            since: None,
        })
    }
    /// Something copied since the last time; what a password manager marked never comes.
    pub fn next(&mut self) -> Option<Copied> {
        let now = self.watch.count();
        if now != self.seen {
            (self.seen, self.since) = (now, Some(Instant::now()));
            return None;
        }
        let since = self.since?;
        let found = (!self.watch.secret()).then(copied).flatten();
        if found.is_some() || self.watch.secret() || since.elapsed() > Duration::from_secs(2) {
            self.since = None;
        }
        found
    }
}
fn copied() -> Option<Copied> {
    let mut c = arboard::Clipboard::new().ok()?;
    if let Ok(text) = c.get_text()
        && !text.trim().is_empty()
    {
        return (text.len() <= LONGEST).then_some(Copied::Text(text));
    }
    let p = c.get_image().ok().filter(|p| p.bytes.len() <= LARGEST)?;
    let (w, h) = (p.width as u32, p.height as u32);
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbaImage::from_raw(w, h, p.bytes.into_owned())?
        .write_to(&mut png, image::ImageFormat::Png)
        .ok()?;
    Some(Copied::Picture(png.into_inner()))
}
pub fn copy_again(what: &Copied) -> bool {
    match what {
        Copied::Text(text) => super::copy(text),
        Copied::Picture(png) => {
            let Ok(p) = image::load_from_memory(png) else {
                return false;
            };
            let p = p.into_rgba8();
            let (width, height) = (p.width() as usize, p.height() as usize);
            super::copy_picture(arboard::ImageData {
                width,
                height,
                bytes: p.into_raw().into(),
            })
        }
    }
}
