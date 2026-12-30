//! AImece (rust/aimece) comes with the app as a program of its own: it draws its window without a web view.
//! On Windows that window lives inside the main one, where web/src/aimece.ts keeps room for it. Other
//! systems do not let a program take in another's window, so there it opens next to Reminote.
use crate::{Result, err, turkish};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
use tauri::{AppHandle, Manager};

/// The account bundle the web hands over; the sidecar reads it through `REMINOTE_SESSION_FILE`.
pub fn session_file(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(err)?
        .join("aimece-session.json"))
}

/// Stores the Firebase session for AImece, or removes it when the web signs out (null).
pub fn save_session(app: &AppHandle, session: &Value) -> Result<()> {
    let path = session_file(app)?;
    if session.is_null() {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    std::fs::write(&path, serde_json::to_vec_pretty(session).map_err(err)?).map_err(err)?;
    Ok(())
}

/// Next to this program: under its installed name, or as cargo builds it in the workspace.
fn find(dir: &Path) -> Option<PathBuf> {
    ["reminote-aimece", "aimece"]
        .map(|name| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
        .into_iter()
        .find(|path| path.is_file())
}

fn start(args: &[String], session: Option<&Path>) -> Result<Child> {
    let own = std::env::current_exe().map_err(err)?;
    let program = own.parent().and_then(find).ok_or(if turkish() {
        "AImece bu kurulumda yok."
    } else {
        "AImece is not part of this installation."
    })?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // The path is not a secret itself; the file holds the refresh token and lives in the user's
    // own app-data directory. Env keeps it out of the process list.
    if let Some(path) = session {
        command.env("REMINOTE_SESSION_FILE", path);
    }
    command.spawn().map_err(err)
}

/// Opens it in a window of its own.
#[cfg(not(windows))]
pub fn open(app: &AppHandle) -> Result<()> {
    let session = session_file(app).ok();
    let mut child = start(&[], session.as_deref())?;
    // Waited for, so that it does not stay behind as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(windows)]
pub use inside::{Inside, close, place, returned};

#[cfg(windows)]
mod inside {
    use super::start;
    use crate::{Result, err};
    use serde::Deserialize;
    use serde_json::{Value, json};
    use std::{
        process::Child,
        ptr::{null, null_mut},
        sync::Mutex,
        time::{Duration, Instant},
    };
    use tauri::{AppHandle, Manager, WebviewWindow};
    use windows_sys::{
        Win32::{
            Foundation::HWND,
            System::SystemInformation::GetTickCount,
            UI::{
                Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
                WindowsAndMessaging::{
                    FindWindowExW, GUITHREADINFO, GetGUIThreadInfo, GetPropW,
                    GetWindowThreadProcessId, HWND_TOP, PostMessageW, SWP_ASYNCWINDOWPOS,
                    SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
                    SWP_SHOWWINDOW, SetWindowPos, WM_APP, WM_CLOSE,
                },
            },
        },
        w,
    };

    // Both as in rust/aimece/src/embed.rs.
    const BUSY: i32 = 3;
    const RETURNED: u32 = WM_APP + 0x52;

    #[derive(Default)]
    pub struct Inside(Mutex<Option<Child>>);

    #[derive(Deserialize)]
    struct Wish {
        /// Left, top, width and height in the main window, in its own pixels; hidden without them.
        rect: Option<[i32; 4]>,
        #[serde(default)]
        start: bool,
    }

    fn main_window(app: &AppHandle) -> Option<HWND> {
        Some(app.get_webview_window("main")?.hwnd().ok()?.0.cast())
    }

    /// Its window, once it has moved into the main one.
    fn window_of(main: HWND, process: u32) -> Option<HWND> {
        let mut found = null_mut();
        loop {
            // The class is winit's.
            found = unsafe { FindWindowExW(main, found, w!("Window Class"), null()) };
            if found.is_null() {
                return None;
            }
            let mut owner = 0;
            unsafe { GetWindowThreadProcessId(found, &mut owner) };
            if owner == process && !unsafe { GetPropW(found, w!("Reminote")) }.is_null() {
                return Some(found);
            }
        }
    }

    /// Whether the user was busy in it in the last seconds; the page does not see that by itself.
    fn used(main: HWND, window: HWND) -> bool {
        unsafe {
            let mut focus = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            let mut input = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            GetGUIThreadInfo(GetWindowThreadProcessId(main, null_mut()), &mut focus) != 0
                && focus.hwndFocus == window
                && GetLastInputInfo(&mut input) != 0
                && GetTickCount().wrapping_sub(input.dwTime) < 5000
        }
    }

    pub fn place(view: &WebviewWindow, wish: &Value) -> Result<Value> {
        let wish = Wish::deserialize(wish).map_err(err)?;
        let main: HWND = view.hwnd().map_err(err)?.0.cast();
        let inside = view.state::<Inside>();
        let mut child = inside.0.lock().map_err(err)?;
        let ended = match child.as_mut() {
            Some(child) => child.try_wait().map_err(err)?,
            None => None,
        };
        let state = |name: &str| Ok(json!({"state": name, "used": false}));
        if ended.is_some() {
            *child = None;
        }
        if child.is_none() {
            if wish.start {
                let session = super::session_file(view.app_handle()).ok();
                *child = Some(start(
                    &["--reminote".into(), (main as isize).to_string()],
                    session.as_deref(),
                )?);
                return state("starting");
            }
            return state(if ended.and_then(|s| s.code()) == Some(BUSY) {
                "busy"
            } else {
                "closed"
            });
        }
        let Some(window) = child.as_ref().and_then(|c| window_of(main, c.id())) else {
            return state("starting");
        };
        let quiet = SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        let ([x, y, width, height], how) = match wish.rect {
            Some(rect) => (rect, SWP_SHOWWINDOW),
            None => (
                [0; 4],
                SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
            ),
        };
        // Above the web view, which is its sibling.
        unsafe { SetWindowPos(window, HWND_TOP, x, y, width, height, quiet | how) };
        Ok(json!({"state": "open", "used": used(main, window)}))
    }

    /// The main window is in front again: the typing goes on where it was.
    pub fn returned(app: &AppHandle) {
        // A command that holds the lock may wait for this very thread.
        if let Ok(child) = app.state::<Inside>().0.try_lock()
            && let (Some(child), Some(main)) = (child.as_ref(), main_window(app))
            && let Some(window) = window_of(main, child.id())
        {
            unsafe { PostMessageW(window, RETURNED, 0, 0) };
        }
    }

    /// Lets it finish before the app quits. Not for the main thread: closing its window needs that one.
    pub fn close(app: &AppHandle) {
        let Some(mut child) = app
            .state::<Inside>()
            .0
            .lock()
            .ok()
            .and_then(|mut c| c.take())
        else {
            return;
        };
        if let Some(window) = main_window(app).and_then(|main| window_of(main, child.id())) {
            unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
        }
        let limit = Instant::now() + Duration::from_secs(4);
        while Instant::now() < limit {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn installed_name_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            dir.path()
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
        };
        assert_eq!(find(dir.path()), None);
        std::fs::write(file("aimece"), "").unwrap();
        assert_eq!(find(dir.path()), Some(file("aimece")));
        std::fs::write(file("reminote-aimece"), "").unwrap();
        assert_eq!(find(dir.path()), Some(file("reminote-aimece")));
    }
}
