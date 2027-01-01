//! The windows that need no web view (rust/native). Each is a process of its own, next to this program, and
//! takes memory only while it is open.
use crate::{Result, err, island, media, settings, shelf, turkish};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Manager};

pub const KINDS: [&str; 9] = [
    "aquarium", "baby", "color", "cut", "launcher", "picture", "player", "record", "snip",
];
/// These listen while they are open.
const LISTENING: [&str; 4] = ["cut", "picture", "player", "record"];
type Ear = Arc<Mutex<ChildStdin>>;

#[derive(Default)]
pub struct Windows {
    open: Mutex<HashMap<&'static str, (Child, Option<Ear>)>>,
    notice: Mutex<Option<Notice>>,
}
/// The shelf's notice while it hangs on the screen, and the pictures it already has.
struct Notice(Child, ChildStdin, HashSet<u64>);

fn start(app: &AppHandle, kind: &str, stdin: Stdio) -> Result<Child> {
    let program = std::env::current_exe()
        .map_err(err)?
        .with_file_name(format!("reminote-native{}", std::env::consts::EXE_SUFFIX));
    if !program.is_file() {
        return Err(if turkish() {
            "Bu pencere bu kurulumda yok."
        } else {
            "This window is not part of this installation."
        }
        .into());
    }
    let mut command = Command::new(program);
    if LISTENING.contains(&kind) {
        command.env("REMINOTE_ORDERS", "1");
    }
    let child = command
        .arg(kind)
        .env("REMINOTE_FFMPEG_DIR", island::tools_dir(app)?)
        .env("REMINOTE_DATA_DIR", app.path().app_data_dir().map_err(err)?)
        .env("REMINOTE_LANG", if turkish() { "tr" } else { "en" })
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    // Only the program that was asked by the user may let another come to the front.
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(child.id())
    };
    Ok(child)
}

/// Opens a window. Asked for the search a second time, it closes that again.
pub fn open(app: &AppHandle, kind: &str) -> Result<()> {
    let kind = KINDS
        .into_iter()
        .find(|k| *k == kind)
        .ok_or("Unknown window")?;
    let windows = app.state::<Windows>();
    let mut open = windows.open.lock().map_err(err)?;
    if let Some((child, _)) = open.get_mut(kind)
        && matches!(child.try_wait(), Ok(None))
        && kind == "launcher"
    {
        let _ = child.kill();
        let _ = child.wait();
        open.remove(kind);
        return Ok(());
    }
    // The player may be open more than once; the others that listen come to the front themselves.
    if LISTENING.contains(&kind) && kind != "player" && tell(&mut open, kind, "front") {
        return Ok(());
    }
    let listens = LISTENING.contains(&kind);
    let stdin = if listens {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut child = start(app, kind, stdin)?;
    let orders = child.stdout.take();
    let ear = child.stdin.take().map(|e| Arc::new(Mutex::new(e)));
    let own = ear.clone();
    // Another one of the same kind brings the first to the front and ends; the first stays known.
    match open.get_mut(kind).map(|(c, _)| c.try_wait()) {
        Some(Ok(None)) => drop(std::thread::spawn(move || child.wait())),
        _ => drop(open.insert(kind, (child, ear))),
    }
    drop(open);
    let app = app.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(orders.into_iter().next()?)
            .lines()
            .map_while(std::result::Result::ok)
        {
            match (&own, line.trim()) {
                (Some(ear), "ffmpeg install") => fetch_ffmpeg(&app, ear.clone()),
                _ => obey(&app, &line),
            }
        }
        // Waited for, so that it does not stay behind as a zombie.
        if let Ok(mut open) = app.state::<Windows>().open.lock()
            && let Some((child, _)) = open.get_mut(kind)
        {
            let _ = child.try_wait();
        }
        Some(())
    });
    Ok(())
}
/// Sends a line to an open window; false when there is none.
fn tell(open: &mut HashMap<&'static str, (Child, Option<Ear>)>, kind: &str, line: &str) -> bool {
    open.get_mut(kind).is_some_and(|(child, ear)| {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(child.id())
        };
        matches!(child.try_wait(), Ok(None))
            && ear
                .as_ref()
                .and_then(|e| writeln!(e.lock().ok()?, "{line}").ok())
                .is_some()
    })
}
/// The recorder's keys: open it, then start and stop.
pub fn record(app: &AppHandle) -> Result<()> {
    let windows = app.state::<Windows>();
    let told = tell(&mut *windows.open.lock().map_err(err)?, "record", "toggle");
    if told { Ok(()) } else { open(app, "record") }
}
/// Fetches FFmpeg for a window that needs it and tells it how far that is.
fn fetch_ffmpeg(app: &AppHandle, ear: Ear) {
    let app = app.clone();
    let say = move |line: String| {
        if let Ok(mut e) = ear.lock() {
            let _ = writeln!(e, "ffmpeg {line}");
        }
    };
    tauri::async_runtime::spawn(async move {
        let last = Mutex::new(-1);
        let work = media::Work::default();
        let done = match island::tools_dir(&app) {
            Ok(dir) => {
                media::install(&dir, &work, |part| {
                    let step = (part * 100.) as i32;
                    if let Ok(mut last) = last.lock()
                        && *last != step
                    {
                        *last = step;
                        say(part.to_string());
                    }
                })
                .await
            }
            Err(e) => Err(e),
        };
        say(match done {
            Ok(()) => "ready".into(),
            Err(e) => format!("error {}", e.replace('\n', " ")),
        });
    });
}
/// What the search and the snip ask of this program.
fn obey(app: &AppHandle, line: &str) {
    let (order, what) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
    let done = match (order, what) {
        ("show", hash) if hash.starts_with("#/") => crate::show(app, "show", &json!(hash)),
        (
            "run",
            "aquarium" | "baby" | "color" | "cut" | "picture" | "player" | "record" | "snip"
            | "shelf" | "quick",
        ) => crate::show(app, what, &json!(null)),
        ("ocr", _) => crate::show(app, "snip", &json!("ocr")),
        _ => return,
    };
    if let Err(e) = done {
        eprintln!("{line}: {e}");
    }
}

/// A film, a game or a presentation fills the screen: nothing may hang into it.
fn undisturbed() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{
            QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
            SHQueryUserNotificationState,
        };
        let mut state = 0;
        unsafe { SHQueryUserNotificationState(&mut state) };
        matches!(
            state,
            QUNS_BUSY | QUNS_PRESENTATION_MODE | QUNS_RUNNING_D3D_FULL_SCREEN
        )
    }
    #[cfg(not(windows))]
    false
}
/// Lets the notice hang down with what is on the shelf now.
pub fn notice(app: &AppHandle) {
    let settings = app.state::<settings::Store>().get();
    if !settings.shelf || !settings.shelf_notice || undisturbed() {
        return;
    }
    let app = app.clone();
    // Pictures can be large, and the clipboard must not wait for them.
    std::thread::spawn(move || {
        let windows = app.state::<Windows>();
        let Ok(mut notice) = windows.notice.lock() else {
            return;
        };
        if let Some(Notice(child, to, sent)) = notice.as_mut()
            && matches!(child.try_wait(), Ok(None))
            && to.write_all(&shelf::parcel(&app, sent)).is_ok()
        {
            return;
        }
        *notice = None;
        match hang(&app) {
            Ok(fresh) => *notice = Some(fresh),
            Err(e) => eprintln!("notice: {e}"),
        }
    });
}
fn hang(app: &AppHandle) -> Result<Notice> {
    let mut child = start(app, "clip", Stdio::piped())?;
    let mut to = child.stdin.take().ok_or("No pipe")?;
    let orders = child.stdout.take().ok_or("No pipe")?;
    let own = app.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(orders)
            .lines()
            .map_while(std::result::Result::ok)
        {
            shelf::obey(&own, line.trim());
        }
    });
    let mut sent = HashSet::new();
    to.write_all(&shelf::parcel(app, &mut sent)).map_err(err)?;
    Ok(Notice(child, to, sent))
}
