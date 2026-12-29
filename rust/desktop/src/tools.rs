use super::{Result, err};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{Manager, WebviewWindow};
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

/// The user's desktop, and on Windows the one all users share.
fn desktops(app: &tauri::AppHandle) -> Vec<PathBuf> {
    let mut all: Vec<_> = app.path().desktop_dir().into_iter().collect();
    if cfg!(windows)
        && let Some(public) = std::env::var_os("PUBLIC")
    {
        all.push(PathBuf::from(public).join("Desktop"));
    }
    all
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
fn listed(folder: &Path) -> std::io::Result<Vec<(bool, String, PathBuf)>> {
    Ok(folder
        .read_dir()?
        .flatten()
        .filter(|i| !hidden(i))
        .map(|i| {
            let p = i.path();
            (!p.is_dir(), i.file_name().to_string_lossy().into_owned(), p)
        })
        .collect())
}
/// Something that lies right on one of the desktops, and nothing further in or out.
fn lies_on(folders: &[PathBuf], path: &Path) -> bool {
    path.file_name().is_some()
        && path
            .parent()
            .is_some_and(|p| folders.iter().any(|f| f.as_os_str() == p.as_os_str()))
        && path.symlink_metadata().is_ok()
}
/// Without a path: what lies on the desktop. With one: opens it, from the widget's own window;
/// the main window, which shows much else, only points at it in its folder.
#[tauri::command]
pub async fn desktop_files(window: WebviewWindow, path: Option<PathBuf>) -> Result<Value> {
    let opens = window.label() == "widget-desktopfiles";
    if !opens && window.label() != "main" {
        return Err("Unavailable".into());
    }
    let folders = desktops(window.app_handle());
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(path) = path {
            if !lies_on(&folders, &path) {
                return Err("Not on the desktop".into());
            }
            if !opens {
                tauri_plugin_opener::reveal_item_in_dir(&path).map_err(err)?;
            } else if cfg!(target_os = "linux") && path.extension().is_some_and(|e| e == "desktop")
            {
                std::process::Command::new("gio")
                    .arg("launch")
                    .arg(&path)
                    .spawn()
                    .map_err(err)?;
            } else {
                tauri_plugin_opener::open_path(&path, None::<&str>).map_err(err)?;
            }
            return Ok(Value::Null);
        }
        let own = folders.first().ok_or("No desktop")?;
        let mut all = listed(own).map_err(err)?;
        for shared in &folders[1..] {
            all.extend(listed(shared).unwrap_or_default());
        }
        all.sort_by_cached_key(|(file, name, _)| (*file, name.to_lowercase()));
        all.truncate(300);
        Ok(json!(
            all.iter()
                .map(|(file, name, path)| json!({"name":name,"dir":!file,"path":path}))
                .collect::<Vec<_>>()
        ))
    })
    .await
    .map_err(err)?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_lies_on_the_desktop() {
        let dir = tempfile::tempdir().unwrap();
        let desk = dir.path().join("Desktop");
        std::fs::create_dir_all(desk.join("folder")).unwrap();
        std::fs::write(desk.join("a.txt"), "").unwrap();
        std::fs::write(desk.join("folder").join("b.txt"), "").unwrap();
        std::fs::write(dir.path().join("out.txt"), "").unwrap();
        let on = |p: PathBuf| lies_on(std::slice::from_ref(&desk), &p);
        assert!(on(desk.join("a.txt")) && on(desk.join("folder")));
        assert!(!on(desk.join("folder").join("b.txt")) && !on(desk.join("missing")));
        assert!(!on(desk.join("..")) && !on(desk.join("../out.txt")) && !on(desk.clone()));
        let mut names: Vec<_> = listed(&desk).unwrap().into_iter().map(|x| x.1).collect();
        names.sort();
        assert_eq!(names, ["a.txt", "folder"]);
    }
}
