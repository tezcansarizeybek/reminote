#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod aimece;
mod arrangement;
#[cfg(windows)]
mod drop_target;
mod files;
mod google;
mod grid;
mod island;
mod media;
mod native;
mod print;
mod settings;
mod shelf;
#[cfg(windows)]
mod spots;
mod tools;
mod widgets;

use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf, sync::Mutex, time::Duration};
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    menu::{CheckMenuItem, MenuBuilder, MenuItem, SubmenuBuilder},
    tray::TrayIconBuilder,
    webview::DownloadEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_window_state::StateFlags;
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
const SITE: Option<&str> = option_env!("REMINOTE_SITE");
fn turkish() -> bool {
    sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("tr"))
}
const KEYS: [(&str, &str); 10] = [
    ("Control+Alt+N", "quick"),
    ("Control+Alt+T", "today"),
    ("Control+Alt+B", "board"),
    ("Control+Alt+V", "shelf"),
    ("Control+Alt+S", "snip"),
    ("Control+Alt+A", "assistant"),
    ("Control+Alt+M", "meeting"),
    ("Control+Alt+Space", "launcher"),
    ("Control+Alt+C", "color"),
    ("Control+Alt+R", "record-key"),
];

fn local(url: &tauri::Url) -> bool {
    matches!(
        (url.scheme(), url.host_str()),
        ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
    ) && url.port().is_none()
}
/// The Office editor's frame comes from the site; some web views ask about frames as well.
fn office(url: &tauri::Url) -> bool {
    SITE.and_then(|site| tauri::Url::parse(site).ok())
        .is_some_and(|site| site.origin() == url.origin() && url.path().starts_with("/office/"))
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
/// Where the main window should go; kept until its page is ready to hear about it.
#[derive(Default)]
struct Route {
    ready: bool,
    waiting: Option<String>,
}
fn navigate(app: &AppHandle, hash: &str) {
    let state = app.state::<Mutex<Route>>();
    let Ok(mut route) = state.lock() else { return };
    if route.ready {
        let _ = app.emit_to("main", "navigate", hash);
    } else {
        route.waiting = Some(hash.into());
    }
}
/// A name in the downloads folder that is not taken yet.
fn free_name(wanted: PathBuf) -> PathBuf {
    let stem = wanted
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let ext = wanted
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (1..1000)
        .map(|n| {
            if n == 1 {
                wanted.clone()
            } else {
                wanted.with_file_name(format!("{stem} ({n}){ext}"))
            }
        })
        .find(|p| !p.exists())
        .unwrap_or(wanted)
}
/// Quick add opens near the top of the screen in use, Today in the corner the first time.
fn place(app: &AppHandle, w: &WebviewWindow, kind: &str) -> tauri::Result<()> {
    let monitor = match kind {
        "quick" => {
            let c = app.cursor_position()?;
            app.monitor_from_point(c.x, c.y)?
        }
        "today" if !app.state::<settings::Store>().get().today_placed => {
            app.state::<settings::Store>()
                .set(|s| s.today_placed = true);
            None
        }
        _ => return Ok(()),
    };
    let Some(m) = monitor.or(app.primary_monitor()?) else {
        return Ok(());
    };
    let (at, size, own) = (m.work_area().position, m.work_area().size, w.outer_size()?);
    let free = size.width.saturating_sub(own.width) as i32;
    let gap = (20. * m.scale_factor()) as i32;
    let (x, y) = if kind == "quick" {
        (free / 2, size.height as i32 * 12 / 100)
    } else {
        (free - gap, gap)
    };
    w.set_position(tauri::PhysicalPosition::new(at.x + x, at.y + y))
}
fn window(app: &AppHandle, kind: &str) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window(kind) {
        return Ok(w);
    }
    let (width, height, path) = match kind {
        "quick" => (620., 640., "index.html?window=quick#/"),
        "today" => (340., 480., "index.html?window=today#/agenda"),
        "assistant" => (440., 640., "index.html?window=assistant#/assistant"),
        "meeting" => (440., 640., "index.html?window=meeting#/meeting"),
        "island" => (340., 340., "desktop-island.html"),
        "shelf" => (420., 580., "desktop-shelf.html"),
        "snip" => (800., 600., "desktop-shelf.html"),
        _ if widgets::is_widget(kind) => {
            let sizes = app.state::<settings::Store>().get().widget_sizes;
            let (w, h) = sizes
                .get(&kind["widget-".len()..])
                .copied()
                .unwrap_or((320., 260.));
            (w, h, "index.html?window=widget#/")
        }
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
    #[cfg(windows)]
    let builder = builder.additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows");
    let pinned = matches!(kind, "quick" | "island" | "shelf" | "snip")
        || kind == "today" && app.state::<settings::Store>().get().today_pinned;
    // Opening the island must not take the focus from the program the file comes from.
    let builder = if kind == "island" {
        builder
            .transparent(true)
            .shadow(false)
            .focusable(false)
            .focused(false)
            .visible_on_all_workspaces(true)
    } else if widgets::is_widget(kind) {
        builder
            .transparent(true)
            .shadow(false)
            .focused(false)
            .always_on_bottom(true)
            .minimizable(false)
            .resizable(!widgets::pinned(app, kind))
            .visible_on_all_workspaces(true)
    } else if matches!(kind, "shelf" | "snip") {
        // A shadow would add an edge around the picture of the screen.
        builder
            .visible_on_all_workspaces(true)
            .shadow(kind == "shelf")
    } else {
        builder
    };
    let smallest = if widgets::is_widget(kind) {
        (160., 110.)
    } else {
        (260., 220.)
    };
    // Dragging inside pages needs the web view's own drag and drop; the island wants the paths.
    let builder = if kind == "island" {
        builder
    } else {
        builder.disable_drag_drop_handler()
    };
    // The assistants are windows like any other program's: they stay open next to the work.
    let own = matches!(kind, "main" | "assistant" | "meeting");
    let title = match (kind, turkish()) {
        ("assistant", true) => "Kişisel asistan",
        ("assistant", _) => "Personal assistant",
        ("meeting", true) => "Toplantı asistanı",
        ("meeting", _) => "Meeting assistant",
        _ => "Reminote",
    };
    let w = builder
        .title(title)
        .inner_size(width, height)
        .min_inner_size(smallest.0, smallest.1)
        .visible(false)
        .center()
        .decorations(own)
        .skip_taskbar(!own)
        .always_on_top(pinned)
        .zoom_hotkeys_enabled(true)
        // Reminders keep their timing while the window is hidden in the tray.
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .on_download(|w, event| {
            if let DownloadEvent::Requested { destination, .. } = event
                && let (Ok(dir), Some(name)) = (
                    w.app_handle().path().download_dir(),
                    destination.file_name(),
                )
            {
                *destination = free_name(dir.join(name));
            }
            true
        })
        .on_navigation(move |url| {
            if local(url) || office(url) {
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
        .build()?;
    place(app, &w, kind)?;
    Ok(w)
}
fn show(app: &AppHandle, kind: &str, arg: &Value) -> tauri::Result<()> {
    match kind {
        "shelf" => return shelf::open(app),
        "snip" => {
            shelf::snip(app, arg.as_str().unwrap_or_default());
            return Ok(());
        }
        "record-key" => {
            return native::record(app).map_err(|e| std::io::Error::other(e).into());
        }
        "aquarium" | "baby" | "color" | "cut" | "launcher" | "picture" | "player" | "record" => {
            return native::open(app, kind).map_err(|e| std::io::Error::other(e).into());
        }
        _ => {}
    }
    let label = match kind {
        "today" | "quick" | "assistant" | "meeting" => kind,
        _ => "main",
    };
    let exists = app.get_webview_window(label).is_some();
    let w = window(app, label)?;
    if label == "today" {
        let open = arg.as_bool().unwrap_or(!w.is_visible()?);
        app.state::<settings::Store>().set(|s| s.today_open = open);
        if let Some(item) = app.try_state::<TodayItem>() {
            item.0.set_checked(open)?;
        }
        if !open {
            return w.hide();
        }
    }
    if kind == "quick" && exists {
        place(app, &w, kind)?;
    }
    w.unminimize()?;
    w.show()?;
    w.set_focus()?;
    if kind == "quick" && exists {
        w.emit("quick-note", ())?;
    }
    let route = match kind {
        "board" => Some("#/"),
        "convert" => Some("#/tools/convert"),
        _ => arg.as_str(),
    };
    if let Some(hash) = route.filter(|s| s.starts_with("#/")) {
        navigate(app, hash);
    }
    Ok(())
}
struct TodayItem(CheckMenuItem<tauri::Wry>);
struct NoticeItem(CheckMenuItem<tauri::Wry>);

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
            return Ok(json!(std::env::var("REMINOTE_SMOKE").unwrap_or_default()));
        }
        "show" | "quick" | "today" | "shelf" | "snip" | "assistant" | "meeting" => {
            show(app, &op, &arg).map_err(err)?
        }
        "native" if window.label() == "main" => {
            native::open(app, arg.as_str().unwrap_or_default())?
        }
        "ready" if window.label() == "main" => {
            let state = app.state::<Mutex<Route>>();
            let mut route = state.lock().map_err(err)?;
            route.ready = true;
            let waiting = route.waiting.take();
            drop(route);
            // A page that was loaded again starts without it.
            #[cfg(windows)]
            aimece::place(&window, &json!({"rect": null}))?;
            return Ok(json!(waiting));
        }
        "hide" if window.label() == "today" => show(app, "today", &json!(false)).map_err(err)?,
        "hide" => window.hide().map_err(err)?,
        "widgets" => return Ok(json!(widgets::list(app))),
        "widget" => return widgets::set(app, &arg),
        // A widget window closes itself; its label is trusted, so odd/legacy ids still work.
        "widget-close" if widgets::is_widget(window.label()) => {
            let id = widgets::id(window.label()).unwrap_or("").to_owned();
            return Ok(json!(widgets::remove(app, &id).map_err(err)?));
        }
        "arrangement" => return Ok(arrangement::read(app)),
        "arrange" => return arrangement::apply(app, &arg),
        "grid" => {
            return widgets::grid(app, arg.as_bool())
                .map(Value::Bool)
                .map_err(err);
        }
        "pin" if widgets::is_widget(window.label()) => {
            widgets::pin(&window, arg == true).map_err(err)?
        }
        "pinned" if widgets::is_widget(window.label()) => {
            return Ok(json!(widgets::pinned(app, window.label())));
        }
        "pin" => {
            window.set_always_on_top(arg == true).map_err(err)?;
            if window.label() == "today" {
                app.state::<settings::Store>()
                    .set(|s| s.today_pinned = arg == true);
            }
        }
        "pinned" => return window.is_always_on_top().map(Value::Bool).map_err(err),
        "keys" => {
            return Ok(
                json!({"quick":KEYS[0].0,"today":KEYS[1].0,"shelf":KEYS[3].0,"snip":KEYS[4].0,"assistant":KEYS[5].0,"meeting":KEYS[6].0,"launcher":KEYS[7].0,"color":KEYS[8].0,"record":KEYS[9].0}),
            );
        }
        "clipboard" if window.label() == "assistant" => {
            // Only when its button is pressed. No text is not an error.
            let text = arboard::Clipboard::new().and_then(|mut c| c.get_text());
            return Ok(json!(text.unwrap_or_default()));
        }
        "version" => return Ok(json!(app.package_info().version.to_string())),
        "focus" => {
            if let Some(tray) = app.tray_by_id("main") {
                let text: Option<String> = arg.as_str().map(|s| s.chars().take(40).collect());
                let tip = text
                    .as_ref()
                    .map_or("Reminote".into(), |s| format!("Reminote · {s}"));
                tray.set_tooltip(Some(tip)).map_err(err)?;
                #[cfg(target_os = "macos")]
                tray.set_title(Some(text.unwrap_or_default()))
                    .map_err(err)?;
            }
        }
        "external" => external(app, arg.as_str().unwrap_or(""))?,
        // The web hands over the Firebase session for the AImece sidecar (null signs it out).
        "aimece-session" => {
            aimece::save_session(app, &arg).map_err(err)?;
            return Ok(json!(true));
        }
        #[cfg(windows)]
        "aimece" if window.label() == "main" => return aimece::place(&window, &arg),
        #[cfg(not(windows))]
        "aimece" => aimece::open(app)?,
        "island" if window.label() == "island" => {
            return island::action(&window, &arg);
        }
        #[cfg(all(feature = "smoke-test", debug_assertions))]
        "island" => island::smoke(app, &arg).map_err(err)?,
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
    let site = SITE.ok_or("REMINOTE_SITE missing")?;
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

/// Whether the entry that starts the app at login is there. Installing an update takes it away, so it is
/// looked for at every start. One that Task Manager has switched off is there, and stays off.
fn starts_with_computer(app: &AppHandle) -> bool {
    #[cfg(windows)]
    return windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .and_then(|run| run.get_string(&app.package_info().name))
        .is_ok();
    #[cfg(not(windows))]
    app.autolaunch().is_enabled().unwrap_or(false)
}

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle();
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let store = settings::Store::load(dir.join("settings.json"));
    let first = !dir.join("folders.json").exists();
    app.manage(files::Grants::load(dir.join("folders.json")));
    #[cfg(not(feature = "smoke-test"))]
    if first && let Ok(old) = app.path().config_dir() {
        // The Electron app's folder list; its own files stay as they are.
        app.state::<files::Grants>()
            .import(&old.join("Reminote").join("folders.json"));
    }
    let _ = first;
    let auto = app.autolaunch();
    if !cfg!(debug_assertions)
        && store.get().autostart
        && std::env::var_os("REMINOTE_NO_AUTOSTART").is_none()
        && !starts_with_computer(handle)
        && let Err(e) = auto.enable()
    {
        eprintln!("autostart: {e}");
    }
    let today_open = store.get().today_open;
    let island_on = store.get().island;
    let notice_on = store.get().shelf_notice;
    app.manage(store);
    let labels = if turkish() {
        [
            "Reminote’u aç",
            "Ana sayfa",
            "Dosya araçları",
            "Hızlı not",
            "Bugün penceresi",
            "Dosya Adası",
            "Masaüstü widget’ları",
            "Askı",
            "Ekran alıntısı",
            "Kişisel asistan",
            "Toplantı asistanı",
            "Oturum açılınca başlat",
            "Çıkış",
        ]
    } else {
        [
            "Open Reminote",
            "Home",
            "File tools",
            "Quick note",
            "Today window",
            "File Island",
            "Desktop widgets",
            "Shelf",
            "Screen snip",
            "Personal assistant",
            "Meeting assistant",
            "Start at login",
            "Quit",
        ]
    };
    let today = CheckMenuItem::with_id(app, "today", labels[4], true, today_open, Some(KEYS[1].0))?;
    let check = CheckMenuItem::with_id(
        app,
        "auto",
        labels[11],
        true,
        auto.is_enabled().unwrap_or(false),
        None::<&str>,
    )?;
    let island_item =
        CheckMenuItem::with_id(app, "island", labels[5], true, island_on, None::<&str>)?;
    let own = |turkish_text, english| if turkish() { turkish_text } else { english };
    let notice_item = CheckMenuItem::with_id(
        app,
        "notice",
        own("Kopyalama bildirimi", "Notice after copying"),
        true,
        notice_on,
        None::<&str>,
    )?;
    let play = SubmenuBuilder::new(app, own("Eğlence", "Play"))
        .text("aquarium", own("Akvaryum", "Aquarium"))
        .text("baby", own("Sanal bebek", "Virtual baby"))
        .build()?;
    let studio = SubmenuBuilder::new(app, own("Stüdyo", "Studio"))
        .item(&MenuItem::with_id(
            app,
            "record",
            own("Ekran kaydı", "Screen recorder"),
            true,
            Some(KEYS[9].0),
        )?)
        .text("player", own("Oynatıcı", "Player"))
        .text("cut", own("Video düzenleyici", "Video editor"))
        .text("picture", own("Görsel düzenleyici", "Picture editor"))
        .build()?;
    let widgets_item = CheckMenuItem::with_id(
        app,
        "widgets",
        labels[6],
        true,
        !widgets::list(handle).is_empty(),
        None::<&str>,
    )?;
    let menu = MenuBuilder::new(app)
        .text("show", labels[0])
        .item(&MenuItem::with_id(
            app,
            "launcher",
            own("Ara ve çalıştır", "Search and run"),
            true,
            Some(KEYS[7].0),
        )?)
        .item(&MenuItem::with_id(
            app,
            "board",
            labels[1],
            true,
            Some(KEYS[2].0),
        )?)
        .text("convert", labels[2])
        .item(&MenuItem::with_id(
            app,
            "quick",
            labels[3],
            true,
            Some(KEYS[0].0),
        )?)
        .item(&today)
        .item(&widgets_item)
        .item(&MenuItem::with_id(
            app,
            "shelf",
            labels[7],
            true,
            Some(KEYS[3].0),
        )?)
        .item(&MenuItem::with_id(
            app,
            "snip",
            labels[8],
            true,
            Some(KEYS[4].0),
        )?)
        .item(&MenuItem::with_id(
            app,
            "color",
            own("Renk seçici", "Colour picker"),
            true,
            Some(KEYS[8].0),
        )?)
        .item(&studio)
        .item(&play)
        .item(&MenuItem::with_id(
            app,
            "assistant",
            labels[9],
            true,
            Some(KEYS[5].0),
        )?)
        .item(&MenuItem::with_id(
            app,
            "meeting",
            labels[10],
            true,
            Some(KEYS[6].0),
        )?)
        .text("aimece", "AImece")
        .separator()
        .item(&island_item)
        .item(&notice_item)
        .item(&check)
        .separator()
        .text("quit", labels[12])
        .build()?;
    app.manage(TodayItem(today));
    app.manage(NoticeItem(notice_item));
    app.manage(widgets::Item(widgets_item));
    TrayIconBuilder::with_id("main")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .tooltip("Reminote")
        .icon(tauri::include_image!("icons/tray.png"))
        .on_tray_icon_event(|tray, event| {
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
            if !cfg!(target_os = "macos")
                && matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                )
            {
                let _ = show(tray.app_handle(), "show", &Value::Null);
            }
        })
        .on_menu_event(move |app, e| match e.id().as_ref() {
            #[cfg(windows)]
            "quit" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    aimece::close(&app);
                    app.exit(0);
                });
            }
            #[cfg(not(windows))]
            "quit" => app.exit(0),
            "aimece" => {
                let _ = show(app, "show", &json!("#/aimece"));
            }
            "island" => {
                let on = island_item.is_checked().unwrap_or(true);
                app.state::<settings::Store>().set(|s| s.island = on);
            }
            "auto" => {
                let a = app.autolaunch();
                let on = check.is_checked().unwrap_or(false);
                app.state::<settings::Store>().set(|s| s.autostart = on);
                let _ = if on { a.enable() } else { a.disable() };
                let _ = check.set_checked(a.is_enabled().unwrap_or(false));
            }
            "notice" => {
                let on = app
                    .try_state::<NoticeItem>()
                    .is_some_and(|i| i.0.is_checked().unwrap_or(true));
                app.state::<settings::Store>().set(|s| s.shelf_notice = on);
            }
            "widgets" => {
                let _ = widgets::toggle(app);
            }
            op @ ("show" | "board" | "convert" | "quick" | "today" | "shelf" | "snip"
            | "assistant" | "meeting" | "launcher" | "color" | "aquarium" | "baby"
            | "record" | "player" | "cut" | "picture") => {
                if let Err(e) = show(app, op, &Value::Null) {
                    eprintln!("{op}: {e}");
                }
            }
            _ => {}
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
    island::start(handle);
    shelf::start(handle);
    if today_open {
        show(handle, "today", &json!(true))?;
    }
    widgets::open_all(handle);
    #[cfg(windows)]
    widgets::watch_desktop(handle);
    files::opened(
        handle,
        &std::env::current_dir().unwrap_or_default(),
        std::env::args_os().skip(1).map(Into::into).collect(),
    );
    Ok(())
}
fn main() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let _ = show(app, "show", &Value::Null);
            files::opened(
                app,
                cwd.as_ref(),
                args.into_iter().skip(1).map(Into::into).collect(),
            );
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&["quick", "island", "shelf", "snip"])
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
        .manage(Mutex::new(Route::default()))
        .manage(native::Windows::default());
    #[cfg(windows)]
    let builder = builder.manage(aimece::Inside::default());
    builder
        .invoke_handler(tauri::generate_handler![
            desktop,
            api_request,
            files::files,
            files::file_read,
            files::file_write,
            tools::stats,
            tools::desktop_files,
            google::google,
            island::island_read,
            island::island_save,
            island::island_picture,
            island::island_setup,
            island::island_media,
            island::island_look,
            island::island_unpack,
            island::island_printers,
            island::island_print,
            island::island_office,
            shelf::shelf,
            shelf::shelf_picture,
            shelf::shelf_copy,
            shelf::shelf_save,
            shelf::snip_screen
        ])
        .setup(setup)
        .on_webview_event(|view, event| {
            if let tauri::WebviewEvent::DragDrop(event) = event
                && view.label() == "island"
            {
                island::dragged(view.app_handle(), event)
            }
        })
        .on_window_event(|win, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                if win.label() == "today" {
                    let _ = show(win.app_handle(), "today", &json!(false));
                } else if widgets::is_widget(win.label()) {
                    // Alt+F4 / Cmd+W removes it from the desktop for good (the X calls the same path).
                    // Deferred so the forced destroy does not run inside this close event.
                    let app = win.app_handle().clone();
                    let label = win.label().to_owned();
                    std::thread::spawn(move || widgets::remove_label(&app, &label));
                } else if win.label() == "island" {
                    island::closed(win.app_handle());
                } else {
                    let _ = win.hide();
                }
            }
            WindowEvent::DragDrop(event) if win.label() == "island" => {
                island::dragged(win.app_handle(), event)
            }
            #[cfg(windows)]
            WindowEvent::Focused(true) if win.label() == "main" => {
                aimece::returned(win.app_handle())
            }
            WindowEvent::Focused(false) if win.label() == "quick" => {
                let _ = win.hide();
            }
            WindowEvent::Focused(false) if widgets::is_widget(win.label()) => {
                // Windows tells when a widget is let go; elsewhere this is the first news of it.
                if !cfg!(windows) && widgets::on_grid(win.app_handle()) {
                    let _ = arrangement::align(win.app_handle());
                }
                widgets::remember(win.app_handle());
            }
            WindowEvent::Focused(false) if win.label() == "shelf" => shelf::left(win.app_handle()),
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("Reminote desktop")
        .run(|_app, _event| {
            #[cfg(target_os = "linux")]
            if matches!(_event, tauri::RunEvent::Exit) {
                shelf::stop();
            }
            #[cfg(target_os = "macos")]
            match _event {
                tauri::RunEvent::Opened { urls } => files::opened(
                    _app,
                    "/".as_ref(),
                    urls.iter().filter_map(|u| u.to_file_path().ok()).collect(),
                ),
                tauri::RunEvent::Reopen { .. } => {
                    let _ = show(_app, "show", &Value::Null);
                }
                _ => {}
            }
        });
}
