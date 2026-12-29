// Paths come only from native dialogs, the OS or a previously granted directory.
use super::{Result, err};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, ipc};

#[derive(Serialize, Deserialize, Default)]
struct Access {
    roots: Vec<PathBuf>,
    singles: Vec<PathBuf>,
    #[serde(skip)]
    pending: Vec<PathBuf>,
    /// The file a save dialog gave last, still being written.
    #[serde(skip)]
    saving: Option<PathBuf>,
    #[serde(skip)]
    watchers: HashMap<PathBuf, notify::RecommendedWatcher>,
}
pub struct Grants {
    store: PathBuf,
    access: Mutex<Access>,
}
impl Grants {
    pub fn load(store: PathBuf) -> Self {
        let mut access: Access = fs::read(&store)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        // A missing one may be on a drive that is away for now; `allowed` checks the real path anyway.
        access
            .roots
            .retain(|p| !p.exists() || p.is_dir() && canonical(p));
        access
            .singles
            .retain(|p| !p.exists() || p.is_file() && canonical(p));
        Self {
            store,
            access: Mutex::new(access),
        }
    }
    /// Takes over the folders another version of the app had open.
    #[cfg_attr(feature = "smoke-test", allow(dead_code))]
    pub fn import(&self, file: &Path) {
        let old: Option<Access> = fs::read(file)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok());
        if let (Some(old), Ok(mut a)) = (old, self.access.lock()) {
            for p in old.roots.iter().chain(&old.singles) {
                let _ = a.grant(p);
            }
            let _ = self.save(&a);
        }
    }
    fn save(&self, a: &Access) -> Result<()> {
        fs::write(&self.store, serde_json::to_vec(a).map_err(err)?).map_err(err)
    }
}
fn canonical(p: &Path) -> bool {
    dunce::canonicalize(p).is_ok_and(|real| real == p)
}
pub fn checked_name(name: &str) -> Result<&str> {
    if name.trim().is_empty()
        || matches!(name, "." | "..")
        || name.contains(['<', '>', ':', '"', '|', '?', '*', '/', '\\', '\0'])
    {
        return Err("Bad name".into());
    }
    Ok(name)
}
impl Access {
    fn grant(&mut self, path: &Path) -> Result<PathBuf> {
        let p = dunce::canonicalize(path).map_err(err)?;
        let list = if p.is_dir() {
            &mut self.roots
        } else if p.is_file() {
            &mut self.singles
        } else {
            return Err("Not a file".into());
        };
        if !list.contains(&p) {
            list.push(p.clone())
        }
        // Single files pile up over time; the oldest are forgotten.
        let extra = self.singles.len().saturating_sub(50);
        self.singles.drain(..extra);
        Ok(p)
    }
    fn allowed(&self, path: &Path) -> Result<PathBuf> {
        let real = dunce::canonicalize(path).map_err(err)?;
        if self.roots.iter().any(|r| real.starts_with(r))
            || self.singles.contains(&real) && real.is_file()
        {
            Ok(real)
        } else {
            Err("Outside the selected folders".into())
        }
    }
    /// Like `allowed`, and also takes a file deleted meanwhile, so an open tab can save it back.
    fn writable(&self, path: &Path) -> Result<PathBuf> {
        if path.symlink_metadata().is_ok() {
            return self.allowed(path);
        }
        let parent = dunce::canonicalize(path.parent().ok_or("Bad path")?).map_err(err)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Bad path")?;
        let real = parent.join(checked_name(name)?);
        if self.roots.iter().any(|r| real.starts_with(r)) || self.singles.contains(&real) {
            Ok(real)
        } else {
            Err("Outside the selected folders".into())
        }
    }
}
pub fn opened(app: &AppHandle, cwd: &Path, paths: Vec<PathBuf>) {
    let Some(grants) = app.try_state::<Grants>() else {
        return;
    };
    let Ok(mut a) = grants.access.lock() else {
        return;
    };
    let paths: Vec<_> = paths
        .iter()
        .filter(|p| !p.to_string_lossy().starts_with('-') && p.as_os_str() != ".")
        .filter_map(|p| a.grant(&cwd.join(p)).ok())
        .collect();
    if paths.is_empty() {
        return;
    }
    let _ = grants.save(&a);
    let files: Vec<_> = paths.into_iter().filter(|p| p.is_file()).collect();
    if let Some(main) = app.get_webview_window("main") {
        if main.url().is_ok_and(|url| url.fragment() == Some("/files")) {
            let _ = main.emit("open-files", files);
        } else {
            a.pending.extend(files);
            super::navigate(app, "#/files");
        }
        let _ = main.show();
        let _ = main.set_focus();
    }
}
fn entry(p: &Path) -> Value {
    json!({"name":p.file_name().unwrap_or(p.as_os_str()).to_string_lossy(),"path":p,"dir":p.is_dir()})
}
fn skip(p: &Path) -> bool {
    p.file_name().is_some_and(|n| {
        matches!(
            n.to_str(),
            Some(
                "node_modules"
                    | ".git"
                    | ".svn"
                    | ".hg"
                    | "dist"
                    | "build"
                    | ".next"
                    | ".cache"
                    | "__pycache__"
                    | ".venv"
                    | "venv"
                    | "bin"
                    | "obj"
                    | "target"
            )
        )
    })
}
/// Inside a folder that is left out, looking only below the opened one.
fn ignored(root: &Path, p: &Path) -> bool {
    p.strip_prefix(root).unwrap_or(p).ancestors().any(skip)
}
fn walk(root: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 12 || !canonical(root) {
        return;
    }
    if let Ok(dir) = root.read_dir() {
        for item in dir.flatten() {
            if out.len() >= 20000 {
                break;
            }
            let Ok(t) = item.file_type() else { continue };
            let p = item.path();
            if t.is_dir() && !skip(&p) && !item.file_name().to_string_lossy().starts_with('.') {
                walk(&p, depth + 1, out)
            } else if t.is_file() {
                out.push(p)
            }
        }
    }
}
fn mtime(m: &fs::Metadata) -> u128 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .unwrap_or_default()
        .as_millis()
}
/// The largest file opened whole in the PDF and Office editors.
const MOST: u64 = 200 * 1024 * 1024;
const UTF16: &str = "UTF-16 LE";
const TURKISH: &str = "Windows-1254";
fn read(p: &Path) -> Result<Value> {
    let m = p.metadata().map_err(err)?;
    if !m.is_file() {
        return Err("Not a file".into());
    }
    if m.len() > 8 * 1024 * 1024 {
        return Ok(json!({"tooBig":true,"mtime":mtime(&m),"size":m.len()}));
    }
    let bytes = fs::read(p).map_err(err)?;
    let bom = bytes.starts_with(&[239, 187, 191]);
    let mut encoding = None;
    let text = if let Some(raw) = bytes.strip_prefix(&[255, 254]) {
        let (pairs, rest) = raw.as_chunks::<2>();
        let units: Vec<_> = pairs.iter().map(|b| u16::from_le_bytes(*b)).collect();
        match String::from_utf16(&units) {
            Ok(text) if rest.is_empty() => {
                encoding = Some(UTF16);
                text
            }
            _ => return Ok(json!({"binary":true,"size":m.len()})),
        }
    } else {
        let sample = &bytes[..bytes.len().min(8192)];
        if sample.contains(&0)
            || sample
                .iter()
                .filter(|&&b| b < 7 || (14..32).contains(&b))
                .count()
                * 10
                > sample.len()
        {
            return Ok(json!({"binary":true,"mtime":mtime(&m),"size":m.len()}));
        }
        match std::str::from_utf8(if bom { &bytes[3..] } else { &bytes }) {
            Ok(text) => text.to_owned(),
            Err(_) if bom => return Ok(json!({"binary":true,"size":m.len()})),
            // Older Turkish files. Every byte has a character there, so saving gives the same bytes back.
            Err(_) => {
                encoding = Some(TURKISH);
                encoding_rs::WINDOWS_1254
                    .decode_without_bom_handling(&bytes)
                    .0
                    .into_owned()
            }
        }
    };
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    Ok(
        json!({"text":text.replace("\r\n","\n"),"bom":bom,"eol":eol,"encoding":encoding,"mtime":mtime(&m),"size":m.len()}),
    )
}
fn write(p: &Path, text: &str, opt: &Value) -> Result<Value> {
    let text = if opt["eol"] == "\r\n" {
        text.replace('\n', "\r\n")
    } else {
        text.to_owned()
    };
    let mut bytes = Vec::new();
    if opt["encoding"] == UTF16 {
        bytes.extend([255, 254]);
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    } else if opt["encoding"] == TURKISH {
        let (encoded, _, unmappable) = encoding_rs::WINDOWS_1254.encode(&text);
        if unmappable {
            return Err(
                "Some characters do not exist in Windows-1254; use Save As for UTF-8".into(),
            );
        }
        bytes.extend_from_slice(&encoded);
    } else {
        if opt["bom"] == true {
            bytes.extend([239, 187, 191]);
        }
        bytes.extend_from_slice(text.as_bytes());
    }
    replace(p, &bytes)
}
/// Puts the new contents in place in one step, so a failed save leaves the old file.
fn replace(p: &Path, bytes: &[u8]) -> Result<Value> {
    let mut f = tempfile::NamedTempFile::new_in(p.parent().ok_or("Bad path")?).map_err(err)?;
    f.write_all(bytes).map_err(err)?;
    if let Ok(m) = p.metadata() {
        f.as_file().set_permissions(m.permissions()).map_err(err)?
    }
    f.persist(p).map_err(err)?;
    Ok(json!(mtime(&p.metadata().map_err(err)?)))
}
/// A PDF or Office file, for the editors that work on the whole file.
#[tauri::command]
pub async fn file_read(window: WebviewWindow, path: PathBuf) -> Result<ipc::Response> {
    if window.label() != "main" {
        return Err("Main window only".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let grants = app.state::<Grants>();
        let p = grants.access.lock().map_err(err)?.allowed(&path)?;
        let m = p.metadata().map_err(err)?;
        if !m.is_file() || m.len() > MOST {
            return Err("Too large".into());
        }
        fs::read(&p).map(ipc::Response::new).map_err(err)
    })
    .await
    .map_err(err)?
}
/// Saves it back and returns the new time, or null when it is no longer the file read at `mtime`.
#[tauri::command]
pub async fn file_write(window: WebviewWindow, request: ipc::Request<'_>) -> Result<Value> {
    if window.label() != "main" {
        return Err("Main window only".into());
    }
    let header = |name| request.headers().get(name).and_then(|v| v.to_str().ok());
    let path = percent_encoding::percent_decode_str(header("path").ok_or("Missing path")?)
        .decode_utf8()
        .map_err(err)?;
    let grants = window.state::<Grants>();
    let p = grants
        .access
        .lock()
        .map_err(err)?
        .writable(Path::new(&*path))?;
    let ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Missing contents".into());
    };
    let expected = header("mtime").and_then(|v| v.parse().ok());
    save_over(&p, bytes, expected)
}
fn save_over(p: &Path, bytes: &[u8], expected: Option<u128>) -> Result<Value> {
    if let (Some(expected), Ok(m)) = (expected, p.metadata())
        && mtime(&m) != expected
    {
        return Ok(Value::Null);
    }
    replace(p, bytes)
}
/// The files of the drag that just ended. macOS keeps them on its drag pasteboard; the web view
/// itself only shows names and contents.
#[cfg(target_os = "macos")]
fn dragged() -> Vec<PathBuf> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardNameDrag, NSPasteboardTypeFileURL};
    let board = unsafe { NSPasteboard::pasteboardWithName(NSPasteboardNameDrag) };
    board
        .pasteboardItems()
        .iter()
        .flatten()
        .filter_map(|item| item.stringForType(unsafe { NSPasteboardTypeFileURL }))
        .filter_map(|s| objc2_foundation::NSURL::URLWithString(&s))
        .filter_map(|u| u.filePathURL()?.path())
        .map(|p| PathBuf::from(p.to_string()))
        .collect()
}
#[cfg(not(target_os = "macos"))]
fn dragged() -> Vec<PathBuf> {
    Vec::new()
}
#[tauri::command]
pub async fn files(window: WebviewWindow, op: String, args: Vec<Value>) -> Result<Value> {
    if window.label() != "main" {
        return Err("Main window only".into());
    }
    let app = window.app_handle().clone();
    if op == "dropped" {
        let name = args
            .first()
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = tx.send(dragged());
        })
        .map_err(err)?;
        let found = tauri::async_runtime::spawn_blocking(move || rx.recv())
            .await
            .map_err(err)?
            .map_err(err)?
            .into_iter()
            .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy() == name));
        let Some(path) = found else {
            return Ok(Value::Null);
        };
        let grants = app.state::<Grants>();
        let mut a = grants.access.lock().map_err(err)?;
        let path = a.grant(&path)?;
        grants.save(&a)?;
        return Ok(json!(path));
    }
    tauri::async_runtime::spawn_blocking(move || handle(&app, &op, &args))
        .await
        .map_err(err)?
}
fn handle(app: &AppHandle, op: &str, args: &[Value]) -> Result<Value> {
    let g = app.state::<Grants>();
    let arg = |n: usize| {
        args.get(n)
            .and_then(Value::as_str)
            .ok_or("Missing argument")
    };
    let mut a = g.access.lock().map_err(err)?;
    match op {
        "roots" => {
            return Ok(Value::Array(
                a.roots
                    .iter()
                    .filter(|p| p.is_dir())
                    .map(|p| entry(p))
                    .collect(),
            ));
        }
        "pending" => return Ok(json!(std::mem::take(&mut a.pending))),
        "open" | "folder" | "saveAs" | "saveBinary" => {
            drop(a);
            let dialog = rfd::FileDialog::new();
            let paths = match op {
                "open" => dialog.pick_files().unwrap_or_default(),
                "folder" => dialog.pick_folder().into_iter().collect(),
                _ => dialog
                    .set_file_name(checked_name(arg(0)?)?)
                    .save_file()
                    .into_iter()
                    .collect(),
            };
            if paths.is_empty() {
                return Ok(if op == "open" { json!([]) } else { Value::Null });
            }
            if op == "saveBinary" {
                use base64::{Engine, engine::general_purpose::STANDARD};
                let bytes = STANDARD.decode(arg(1)?).map_err(err)?;
                fs::write(&paths[0], bytes).map_err(err)?;
                // Large files come in pieces: the next ones go to the file just chosen, and only there.
                g.access.lock().map_err(err)?.saving = Some(paths[0].clone());
                return Ok(json!(paths[0]));
            }
            if op == "saveAs" {
                write(&paths[0], arg(1)?, &Value::Null)?;
            }
            a = g.access.lock().map_err(err)?;
            let paths = paths
                .iter()
                .map(|p| a.grant(p))
                .collect::<Result<Vec<_>>>()?;
            g.save(&a)?;
            return Ok(match op {
                "open" => json!(paths),
                "folder" => entry(&paths[0]),
                _ => json!(paths[0]),
            });
        }
        "appendBinary" => {
            use base64::{Engine, engine::general_purpose::STANDARD};
            use std::io::Write;
            let path = a.saving.clone().ok_or("No file chosen")?;
            let bytes = STANDARD.decode(arg(0)?).map_err(err)?;
            fs::OpenOptions::new()
                .append(true)
                .open(path)
                .and_then(|mut f| f.write_all(&bytes))
                .map_err(err)?;
        }
        "close" => {
            let p = Path::new(arg(0)?);
            a.roots.retain(|r| r != p);
            a.watchers.remove(p);
            g.save(&a)?;
        }
        "all" => {
            let mut out = Vec::new();
            for p in &a.roots {
                walk(p, 0, &mut out)
            }
            return Ok(json!(out));
        }
        "watch" => {
            for root in a.roots.clone() {
                if a.watchers.contains_key(&root) || !canonical(&root) {
                    continue;
                }
                let handle = app.clone();
                let base = root.clone();
                let mut w =
                    notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                        // Reading a file is an event too on Linux, and the app reads what changed.
                        if let Ok(event) = event
                            && !event.kind.is_access()
                        {
                            let paths: Vec<_> = event
                                .paths
                                .into_iter()
                                .filter(|p| !ignored(&base, p))
                                .collect();
                            if !paths.is_empty() {
                                let _ = handle.emit_to("main", "files-changed", paths);
                            }
                        }
                    })
                    .map_err(err)?;
                w.watch(&root, RecursiveMode::Recursive).map_err(err)?;
                a.watchers.insert(root, w);
            }
        }
        "write" => {
            let p = a.writable(Path::new(arg(0)?))?;
            return write(&p, arg(1)?, args.get(2).unwrap_or(&Value::Null));
        }
        _ => {
            let p = a.allowed(Path::new(arg(0)?))?;
            match op {
                "read" => return read(&p),
                "list" => {
                    let mut list: Vec<_> = p
                        .read_dir()
                        .map_err(err)?
                        .flatten()
                        .filter(|d| d.file_type().is_ok_and(|t| !t.is_symlink()))
                        .map(|d| entry(&d.path()))
                        .collect();
                    list.sort_by_cached_key(|v| {
                        (
                            v["dir"] != true,
                            v["name"].as_str().unwrap_or_default().to_lowercase(),
                        )
                    });
                    return Ok(Value::Array(list));
                }
                "create" => {
                    let to = p.join(checked_name(arg(1)?)?);
                    if args.get(2) == Some(&Value::Bool(true)) {
                        fs::create_dir(&to).map_err(err)?
                    } else {
                        fs::File::create_new(&to).map_err(err)?;
                    }
                    return Ok(json!(to));
                }
                "rename" | "trash" => {
                    if a.roots.contains(&p) {
                        return Err("Close the folder instead".into());
                    }
                    let to = if op == "rename" {
                        let to = p.with_file_name(checked_name(arg(1)?)?);
                        // The same file under another case is a rename Windows and macOS allow.
                        let same = dunce::canonicalize(&to).is_ok_and(|real| real == p);
                        if !same && to.symlink_metadata().is_ok() {
                            return Err("Already exists".into());
                        }
                        fs::rename(&p, &to).map_err(err)?;
                        Some(to)
                    } else {
                        trash::delete(&p).map_err(err)?;
                        None
                    };
                    if a.singles.contains(&p) {
                        a.singles.retain(|s| s != &p);
                        if let Some(ref new) = to {
                            a.singles.push(new.clone())
                        }
                    }
                    g.save(&a)?;
                    return Ok(json!(to));
                }
                "reveal" => tauri_plugin_opener::reveal_item_in_dir(&p).map_err(err)?,
                _ => return Err("Unknown file action".into()),
            }
        }
    }
    Ok(Value::Null)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir(&root).unwrap();
        let p = root.join("x");
        let out = dir.path().join("outside");
        fs::write(&out, "private").unwrap();
        let mut grants = Access::default();
        grants.grant(&root).unwrap();
        write(&p, "Merhaba\nİzmir", &json!({"bom":true,"eol":"\r\n"})).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "\u{feff}Merhaba\r\nİzmir");
        assert_eq!(
            read(&grants.allowed(&p).unwrap()).unwrap()["text"],
            "Merhaba\nİzmir"
        );
        assert!(grants.allowed(&out).is_err());
        assert!(checked_name("../other").is_err());
        // Deleted while open: it can be saved back, but nothing outside can be made.
        fs::remove_file(&p).unwrap();
        assert!(grants.allowed(&p).is_err());
        assert!(grants.writable(&p).is_ok());
        assert!(grants.writable(&dir.path().join("new")).is_err());
        assert!(grants.writable(&root.join("../new")).is_err());
        #[cfg(unix)]
        {
            let link = root.join("leak");
            std::os::unix::fs::symlink(&out, &link).unwrap();
            assert!(grants.allowed(&link).is_err());
        }
    }
    #[test]
    fn encodings_survive_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.txt");
        let mut utf16 = vec![255, 254];
        utf16.extend("ş ğ\r\nİ".encode_utf16().flat_map(u16::to_le_bytes));
        for bytes in [vec![0xFE, b' ', 0xF0, b'\r', b'\n', 0xDD], utf16] {
            fs::write(&p, &bytes).unwrap();
            let doc = read(&p).unwrap();
            assert_eq!(doc["text"], "ş ğ\nİ");
            write(&p, "ş ğ\nİ", &doc).unwrap();
            assert_eq!(fs::read(&p).unwrap(), bytes);
        }
        let old = json!({"encoding": TURKISH});
        assert!(write(&p, "日本", &old).is_err());
    }
    #[test]
    fn a_file_changed_elsewhere_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.docx");
        fs::write(&p, b"PK\0\x01").unwrap();
        let read_at = read(&p).unwrap();
        assert_eq!(read_at["binary"], true);
        let at = u128::from(read_at["mtime"].as_u64().unwrap());
        assert_eq!(save_over(&p, b"mine", Some(at + 1)).unwrap(), Value::Null);
        assert_eq!(fs::read(&p).unwrap(), b"PK\0\x01");
        assert!(save_over(&p, b"mine", Some(at)).unwrap().is_u64());
        assert_eq!(fs::read(&p).unwrap(), b"mine");
        // Asked and answered: over whatever is there. Deleted meanwhile: saved back.
        save_over(&p, b"again", None).unwrap();
        fs::remove_file(&p).unwrap();
        save_over(&p, b"back", Some(at)).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"back");
    }
    #[test]
    fn folders_left_out() {
        let root = Path::new("/build/project");
        assert!(!ignored(root, &root.join("src/a.txt")));
        assert!(ignored(root, &root.join("dist/a.txt")));
    }
}
