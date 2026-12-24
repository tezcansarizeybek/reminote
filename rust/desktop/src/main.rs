#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod files;
mod tools;

use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    menu::MenuBuilder, tray::TrayIconBuilder,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_window_state::StateFlags;
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
const KEYS: [(&str, &str); 3] = [
    ("Control+Alt+N", "quick"),
    ("Control+Alt+T", "today"),
    ("Control+Alt+B", "board"),
];

fn local(url: &tauri::Url) -> bool {
    matches!(
        (url.scheme(), url.host_str()),
        ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
    ) && url.port().is_none()
}
fn external(app: &AppHandle, url: &str) -> Result<()> {
    let url = tauri::Url::parse(url).map_err(err)?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err("Unsupported URL".into());
    }
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(err)
}
fn window(app: &AppHandle, kind: &str) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window(kind) {
        return Ok(w);
    }
    let (width, height, path) = match kind {
        "quick" => (620., 640., "index.html?window=quick#/"),
        "today" => (340., 480., "index.html?window=today#/agenda"),
        _ => (1280., 840., "index.html#/"),
    };
    let a = app.clone();
    let b = app.clone();
    let builder = WebviewWindowBuilder::new(app, kind, WebviewUrl::App(path.into()));
    #[cfg(all(feature = "smoke-test", debug_assertions))]
    let builder = if option_env!("REMINOTE_SITE") == Some("http://127.0.0.1:8787") {
        builder.initialization_script(include_str!("smoke.js"))
    } else {
        builder
    };
    builder
        .title("Reminote")
        .inner_size(width, height)
        .min_inner_size(260., 220.)
        .visible(false)
        .center()
        .decorations(kind == "main")
        .skip_taskbar(kind != "main")
        .always_on_top(kind != "main")
        .on_navigation(move |url| {
            if local(url) {
                true
            } else {
                let _ = external(&a, url.as_str());
                false
            }
        })
        .on_new_window(move |url, _| {
            let _ = external(&b, url.as_str());
            tauri::webview::NewWindowResponse::Deny
        })
        .build()
}
fn show(app: &AppHandle, kind: &str, arg: &Value) -> tauri::Result<()> {
    let label = match kind {
        "today" | "quick" => kind,
        _ => "main",
    };
    let exists = app.get_webview_window(label).is_some();
    let w = window(app, label)?;
    if label == "today" && !arg.as_bool().unwrap_or(!w.is_visible()?) {
        return w.hide();
    }
    w.unminimize()?;
    w.show()?;
    w.set_focus()?;
    if kind == "quick" && exists {
        w.emit("quick-note", ())?;
    }
    let route = if kind == "board" {
        Some("#/board")
    } else {
        arg.as_str()
    };
    if let Some(hash) = route.filter(|s| s.starts_with("#/")) {
        w.emit("navigate", hash)?;
    }
    Ok(())
}

#[tauri::command]
async fn desktop(window: WebviewWindow, op: String, arg: Value) -> Result<Value> {
    let app = window.app_handle();
    match op.as_str() {
        #[cfg(all(feature = "smoke-test", debug_assertions))]
        "smoke" => {
            eprintln!("smoke {} {arg}", window.label());
            if arg == "done" || arg == "failed" {
                app.exit(if arg == "done" { 0 } else { 1 });
            }
        }
        "show" | "quick" | "today" => show(app, &op, &arg).map_err(err)?,
        "hide" => window.hide().map_err(err)?,
        "pin" => window.set_always_on_top(arg == true).map_err(err)?,
        "pinned" => return window.is_always_on_top().map(Value::Bool).map_err(err),
        "keys" => return Ok(json!({"quick":KEYS[0].0,"today":KEYS[1].0})),
        "version" => return Ok(json!(app.package_info().version.to_string())),
        "focus" => {
            if let Some(tray) = app.tray_by_id("main") {
                let text = arg
                    .as_str()
                    .unwrap_or("Reminote")
                    .chars()
                    .take(40)
                    .collect::<String>();
                tray.set_tooltip(Some(text)).map_err(err)?;
            }
        }
        "external" => external(app, arg.as_str().unwrap_or(""))?,
        _ => return Err("Unknown action".into()),
    }
    Ok(Value::Null)
}

#[tauri::command]
async fn api_request(
    client: tauri::State<'_, reqwest::Client>,
    path: String,
    method: String,
    headers: HashMap<String, String>,
    body: Option<String>,
) -> Result<Value> {
    let site = option_env!("REMINOTE_SITE").ok_or("REMINOTE_SITE missing")?;
    let origin = tauri::Url::parse(site).map_err(err)?;
    let url = origin.join(&path).map_err(err)?;
    if !(origin.scheme() == "https"
        || cfg!(debug_assertions)
            && origin.scheme() == "http"
            && matches!(origin.host_str(), Some("127.0.0.1" | "localhost")))
        || url.origin() != origin.origin()
        || !["/api/", "/downloads/"]
            .iter()
            .any(|prefix| url.path().starts_with(prefix))
        || !matches!(method.as_str(), "GET" | "PUT" | "POST" | "DELETE" | "PATCH")
    {
        return Err("Unsupported request".into());
    }
    let mut req = client.request(method.parse().map_err(err)?, url);
    for key in ["authorization", "content-type", "accept"] {
        if let Some(val) = headers.get(key) {
            req = req.header(key, val);
        }
    }
    if let Some(body) = body {
        req = req.body(body)
    }
    let res = req.send().await.map_err(err)?;
    let status = res.status().as_u16();
    let mime = res
        .headers()
        .get("content-type")
        .and_then(|s| s.to_str().ok())
        .unwrap_or("application/json")
        .to_owned();
    Ok(json!({"status":status,"contentType":mime,"body":res.text().await.map_err(err)?}))
}

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle();
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    app.manage(files::Grants::load(dir.join("folders.json")));
    let auto = app.autolaunch().is_enabled().unwrap_or(false);
    let tr = std::env::var("LANG").unwrap_or_default().starts_with("tr");
    let labels = if tr {
        [
            "Reminote’u aç",
            "Hızlı not",
            "Bugün",
            "Oturum açılınca başlat",
            "Çıkış",
        ]
    } else {
        [
            "Open Reminote",
            "Quick note",
            "Today",
            "Start at login",
            "Quit",
        ]
    };
    let check =
        tauri::menu::CheckMenuItem::with_id(app, "auto", labels[3], true, auto, None::<&str>)?;
    let menu = MenuBuilder::new(app)
        .text("show", labels[0])
        .text("quick", labels[1])
        .text("today", labels[2])
        .item(&check)
        .separator()
        .text("quit", labels[4])
        .build()?;
    TrayIconBuilder::with_id("main")
        .menu(&menu)
        .tooltip("Reminote")
        .icon(app.default_window_icon().unwrap().clone())
        .on_menu_event(move |app, e| match e.id().as_ref() {
            "quit" => app.exit(0),
            "auto" => {
                let a = app.autolaunch();
                let _ = if check.is_checked().unwrap_or(false) {
                    a.enable()
                } else {
                    a.disable()
                };
                let _ = check.set_checked(a.is_enabled().unwrap_or(false));
            }
            op => {
                let _ = show(app, op, &Value::Null);
            }
        })
        .build(app)?;
    for (key, kind) in KEYS {
        if let Err(e) = app
            .global_shortcut()
            .on_shortcut(key, move |app, _, event| {
                if event.state == ShortcutState::Pressed {
                    let _ = show(app, kind, &Value::Null);
                }
            })
        {
            eprintln!("{key}: {e}");
        }
    }
    let main = window(handle, "main")?;
    if !std::env::args().any(|s| s == "--hidden") {
        main.show()?;
    }
    files::opened(
        handle,
        std::env::args_os().skip(1).map(Into::into).collect(),
    );
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            let _ = show(app, "show", &Value::Null);
            files::opened(app, args.into_iter().skip(1).map(Into::into).collect());
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--hidden")
                .build(),
        )
        .manage(
            reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap(),
        )
        .manage(tools::History::default())
        .invoke_handler(tauri::generate_handler![
            desktop,
            api_request,
            files::files,
            tools::stats,
            tools::clips
        ])
        .setup(setup)
        .on_window_event(|win, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = win.hide();
            }
            WindowEvent::Focused(false) if win.label() == "quick" => {
                let _ = win.hide();
            }
            WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                files::opened(win.app_handle(), paths.clone())
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("Reminote desktop")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            match _event {
                tauri::RunEvent::Opened { urls } => files::opened(
                    _app,
                    urls.iter().filter_map(|u| u.to_file_path().ok()).collect(),
                ),
                tauri::RunEvent::Reopen { .. } => {
                    let _ = show(_app, "show", &Value::Null);
                }
                _ => {}
            }
        });
}
