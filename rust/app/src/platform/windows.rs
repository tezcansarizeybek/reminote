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
    use std::cell::RefCell;
    // What was copied is gone with the clipboard's owner on Linux: it is kept for as long as the app runs.
    thread_local!(static CLIPBOARD: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) });
    CLIPBOARD.with_borrow_mut(|c| {
        if c.is_none() {
            *c = arboard::Clipboard::new().ok();
        }
        c.as_mut().is_some_and(|c| c.set_text(text).is_ok())
    })
}
