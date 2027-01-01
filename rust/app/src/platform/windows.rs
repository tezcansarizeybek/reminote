//! The programs that come with the desktop app: windows that need no web view (rust/native) and AImece.
use super::data_dir;
use crate::language::either;
use reminote_client::Client;
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

pub const HAS_WINDOWS: bool = true;

/// Next to this program.
fn find(names: &[&str]) -> Option<PathBuf> {
    let dir = env::current_exe().ok()?.parent()?.to_owned();
    names
        .iter()
        .map(|n| dir.join(format!("{n}{}", env::consts::EXE_SUFFIX)))
        .find(|p| p.is_file())
}
/// Where the desktop app keeps its FFmpeg.
fn ffmpeg() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(env::temp_dir)
        .join("dev.reminote.desktop")
        .join("ffmpeg-9.0")
}
/// Asked for by the user in the window, which shows how far it is.
fn fetch_ffmpeg(to: &mut impl Write) {
    let said = if reminote_ffmpeg::download_size().is_none() {
        Err(either(
            "FFmpeg bulunamadı. Onu sisteminizin paket yöneticisiyle kurun.",
            "FFmpeg was not found. Install it with your system’s package manager.",
        ))
    } else {
        let shown = Cell::new(-1.);
        let to = RefCell::new(&mut *to);
        let progress = |share: f64| {
            if share - shown.get() >= 0.01 {
                shown.set(share);
                let _ = writeln!(to.borrow_mut(), "ffmpeg {share:.3}");
            }
        };
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
            .and_then(|run| {
                run.block_on(reminote_ffmpeg::install(
                    &ffmpeg(),
                    &AtomicBool::new(false),
                    progress,
                ))
            })
    };
    let _ = match said {
        Ok(()) => writeln!(to, "ffmpeg ready"),
        Err(e) => writeln!(to, "ffmpeg error {}", e.replace('\n', " ")),
    };
}
pub fn open_window(kind: &str) -> Result<(), String> {
    let program = find(&["reminote-native"]).ok_or_else(|| {
        either(
            "Bu pencere bu kurulumda yok.",
            "This window is not part of this installation.",
        )
    })?;
    let mut child = Command::new(program)
        .arg(kind)
        .env("REMINOTE_ORDERS", "1")
        .env("REMINOTE_FFMPEG_DIR", ffmpeg())
        .env("REMINOTE_DATA_DIR", data_dir())
        .env("REMINOTE_LANG", either("tr", "en"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (mut to, from) = (child.stdin.take(), child.stdout.take());
    std::thread::spawn(move || {
        for line in from
            .into_iter()
            .flat_map(|f| BufReader::new(f).lines())
            .map_while(Result::ok)
        {
            // The other orders are for the shelf and the quick window, which this app does not have.
            if line.trim() == "ffmpeg install"
                && let Some(to) = &mut to
            {
                fetch_ffmpeg(to);
            }
        }
        // Waited for, so that it does not stay behind.
        let _ = child.wait();
    });
    Ok(())
}
fn session_file() -> PathBuf {
    data_dir().join("aimece-session.json")
}
/// Only this user may read it: it opens the account.
fn write_secret(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}
pub fn open_aimece(client: &Client) -> Result<(), String> {
    let program = find(&["reminote-aimece", "aimece"]).ok_or_else(|| {
        either(
            "AImece bu kurulumda yok.",
            "AImece is not part of this installation.",
        )
    })?;
    let mut command = Command::new(program);
    // As web/src/aimece-session.ts writes it. Accounts of the test server are of no use there.
    if let (Some(project), Ok((uid, email, refresh))) = (
        option_env!("VITE_FIREBASE_PROJECT_ID")
            .filter(|p| !p.is_empty() && !p.starts_with("demo-")),
        client.hand_over(),
    ) {
        let session = json!({"v": 1, "uid": uid, "email": email, "refreshToken": refresh, "apiKey": super::config().api_key, "projectId": project});
        write_secret(&session_file(), &session.to_string()).map_err(|e| e.to_string())?;
        command.env("REMINOTE_SESSION_FILE", session_file());
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
pub fn forget_aimece() {
    let _ = fs::remove_file(session_file());
}
/// False when the clipboard cannot be reached.
pub fn copy(text: &str) -> bool {
    with_clipboard(|c| c.set_text(text))
}
pub(super) fn copy_picture(picture: arboard::ImageData) -> bool {
    with_clipboard(|c| c.set_image(picture))
}
fn with_clipboard(put: impl FnOnce(&mut arboard::Clipboard) -> Result<(), arboard::Error>) -> bool {
    // What was copied is gone with the clipboard's owner on Linux: it is kept for as long as the app runs.
    thread_local!(static CLIPBOARD: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) });
    CLIPBOARD.with_borrow_mut(|c| {
        if c.is_none() {
            *c = arboard::Clipboard::new().ok();
        }
        c.as_mut().is_some_and(|c| put(c).is_ok())
    })
}
/// A copy of a file, opened in whatever the computer has for it.
pub struct Copy {
    path: PathBuf,
    seen: Option<SystemTime>,
    last: Vec<u8>,
}
impl Copy {
    pub fn open(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let all = data_dir().join("open");
        // Programs keep a file to themselves for as long as it is open, so the copies of earlier days go now. Not
        // those of this week: something in them may not have been brought back.
        for old in fs::read_dir(&all).into_iter().flatten().flatten() {
            let age = old.metadata().and_then(|m| m.modified()).ok();
            if age
                .and_then(|a| a.elapsed().ok())
                .is_some_and(|a| a > Duration::from_secs(7 * 24 * 3600))
            {
                let _ = fs::remove_dir_all(old.path());
            }
        }
        let fail = |e: std::io::Error| e.to_string();
        let dir = all.join(reminote_client::new_id().map_err(|e| format!("{e:?}"))?);
        fs::create_dir_all(&dir).map_err(fail)?;
        #[cfg(unix)]
        fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .map_err(fail)?;
        let name: String = name
            .chars()
            .map(|c| {
                if "<>:\"/\\|?*".contains(c) || c.is_control() {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let path = dir.join(name);
        fs::write(&path, bytes).map_err(fail)?;
        open::that_detached(&path).map_err(fail)?;
        Ok(Self {
            seen: modified(&path),
            path,
            last: bytes.to_vec(),
        })
    }
    /// What the program has saved since the last time; None when nothing, or while it is still writing.
    pub fn changed(&mut self) -> Option<Vec<u8>> {
        let at = modified(&self.path)?;
        if self.seen == Some(at) || at.elapsed().is_ok_and(|e| e < Duration::from_secs(1)) {
            return None;
        }
        let now = fs::read(&self.path).ok().filter(|b| !b.is_empty())?;
        self.seen = Some(at);
        if now == self.last {
            return None;
        }
        self.last.clone_from(&now);
        Some(now)
    }
}
fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}
