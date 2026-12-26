use super::{Result, err};
use serde_json::{Value, json};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::WebviewWindow;
fn check(w: &WebviewWindow, route: &str) -> Result<()> {
    if w.label() == "main" && w.url().map_err(err)?.fragment() == Some(route) {
        Ok(())
    } else {
        Err("Tool is closed".into())
    }
}
#[tauri::command]
pub async fn stats(window: WebviewWindow) -> Result<Value> {
    // The monitor page, the home screen's widget and that widget on the desktop.
    if !matches!(window.label(), "main" | "widget-system") {
        return Err("Unavailable".into());
    }
    tauri::async_runtime::spawn_blocking(||{
 let mut s=sysinfo::System::new();s.refresh_cpu_usage();
 let disks=sysinfo::Disks::new_with_refreshed_list();
 let dir=std::env::current_exe().unwrap_or_default();
 let disk=disks.list().iter().filter(|d|dir.starts_with(d.mount_point())).max_by_key(|d|d.mount_point().as_os_str().len());
 std::thread::sleep(Duration::from_millis(500));s.refresh_cpu_usage();s.refresh_memory();
 json!({"cpu":s.global_cpu_usage().round(),"available":match s.available_memory() { 0 => s.total_memory().saturating_sub(s.used_memory()), n => n },"total":s.total_memory(),"diskFree":disk.map_or(0,|d|d.available_space()),"disk":disk.map_or(0,|d|d.total_space())})
 }).await.map_err(err)
}
/// A picture of the screen the window is on, taken while the window is out of the way.
#[tauri::command]
pub async fn screen(window: WebviewWindow) -> Result<String> {
    check(&window, "/tools/screen")?;
    #[cfg(any(target_os = "macos", windows))]
    {
        use base64::Engine;
        let text = if super::turkish() {
            "Bu ekranın görüntüsü alınsın mı?"
        } else {
            "Capture this screen?"
        };
        let answer = rfd::AsyncMessageDialog::new()
            .set_title("Reminote")
            .set_description(text)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            .await;
        if answer != rfd::MessageDialogResult::Yes {
            return Ok(String::new());
        }
        let at = window.outer_position().map_err(err)?;
        let size = window.outer_size().map_err(err)?;
        // xcap counts in points on macOS and in pixels on Windows.
        let scale = if cfg!(target_os = "macos") {
            window.scale_factor().map_err(err)?
        } else {
            1.
        };
        let middle = |start: i32, length: u32| ((start as f64 + length as f64 / 2.) / scale) as i32;
        let (x, y) = (middle(at.x, size.width), middle(at.y, size.height));
        window.hide().map_err(err)?;
        let shot = tauri::async_runtime::spawn_blocking(move || -> Result<String> {
            std::thread::sleep(Duration::from_millis(350));
            let image = xcap::Monitor::from_point(x, y)
                .map_err(err)?
                .capture_image()
                .map_err(err)?;
            let mut png = std::io::Cursor::new(Vec::new());
            image
                .write_to(&mut png, xcap::image::ImageFormat::Png)
                .map_err(err)?;
            let data = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
            Ok(format!("data:image/png;base64,{data}"))
        })
        .await;
        window.show().map_err(err)?;
        shot.map_err(err)?
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    Err("Unavailable".into())
}
struct Session {
    start: Instant,
    previous: String,
    entries: Vec<String>,
}
#[derive(Default)]
pub struct History(Mutex<Option<Session>>);
#[tauri::command]
pub async fn clips(
    window: WebviewWindow,
    op: String,
    state: tauri::State<'_, History>,
) -> Result<Value> {
    if window.label() != "main" {
        return Err("Main window only".into());
    }
    if op == "stop" {
        *state.0.lock().map_err(err)? = None;
        return Ok(Value::Null);
    }
    check(&window, "/tools/clips")?;
    if op == "start" {
        let allow=rfd::AsyncMessageDialog::new().set_title("Reminote").set_description("Bu sayfada 15 dakika boyunca kopyalanan metinler bellekte tutulsun mu? Parolalar da kaydedilebilir.\nKeep copied text in memory for up to 15 minutes on this page? This may include passwords.").set_buttons(rfd::MessageButtons::YesNo).show().await;
        if allow != rfd::MessageDialogResult::Yes {
            return Ok(Value::Null);
        }
        check(&window, "/tools/clips")?;
        let previous = arboard::Clipboard::new()
            .map_err(err)?
            .get_text()
            .unwrap_or_default();
        let start = Instant::now();
        *state.0.lock().map_err(err)? = Some(Session {
            start,
            previous,
            entries: vec![],
        });
        let win = window.clone();
        std::thread::spawn(move || {
            use tauri::Manager;
            loop {
                std::thread::sleep(Duration::from_millis(700));
                let active = check(&win, "/tools/clips").is_ok()
                    && start.elapsed() < Duration::from_secs(900);
                let state = win.state::<History>();
                let Ok(mut slot) = state.0.lock() else { break };
                let Some(session) = slot.as_mut() else { break };
                if session.start != start {
                    break;
                }
                if !active {
                    *slot = None;
                    break;
                }
                if let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text())
                    && text != session.previous
                {
                    session.previous = text.clone();
                    if !text.trim().is_empty() && text.len() <= 8192 {
                        session.entries.retain(|s| s != &text);
                        session.entries.insert(0, text);
                        session.entries.truncate(20);
                    }
                }
            }
        });
    }
    let slot = state.0.lock().map_err(err)?;
    Ok(json!(slot.as_ref().map(|s| &s.entries)))
}
