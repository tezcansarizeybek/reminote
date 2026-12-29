use super::{Result, err};
use serde_json::{Value, json};
use std::time::Duration;
use tauri::WebviewWindow;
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
