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
    check(&window, "/tools/system")?;
    tauri::async_runtime::spawn_blocking(||{
 let mut s=sysinfo::System::new();s.refresh_cpu_usage();
 let disks=sysinfo::Disks::new_with_refreshed_list();
 let dir=std::env::current_exe().unwrap_or_default();
 let disk=disks.list().iter().filter(|d|dir.starts_with(d.mount_point())).max_by_key(|d|d.mount_point().as_os_str().len());
 std::thread::sleep(Duration::from_millis(500));s.refresh_cpu_usage();s.refresh_memory();
 json!({"cpu":s.global_cpu_usage().round(),"available":s.available_memory(),"total":s.total_memory(),"diskFree":disk.map_or(0,|d|d.available_space()),"disk":disk.map_or(0,|d|d.total_space())})
 }).await.map_err(err)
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
