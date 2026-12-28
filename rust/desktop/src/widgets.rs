// Home screen widgets in small windows of their own on the desktop, behind the other programs.
use crate::{Result, err, settings, window};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, menu::CheckMenuItem};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

const PREFIX: &str = "widget-";
/// The tray's switch for all of them.
pub struct Item(pub CheckMenuItem<tauri::Wry>);

pub fn is_widget(label: &str) -> bool {
    label.starts_with(PREFIX)
}
#[cfg(windows)]
pub fn id(label: &str) -> Option<&str> {
    label.strip_prefix(PREFIX)
}
fn label(id: &str) -> String {
    format!("{PREFIX}{id}")
}
/// The page names its widgets; anything else is not one.
fn valid(id: &str) -> bool {
    (1..=24).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase())
}
/// The size asked for, within what makes sense for a widget.
fn sized(size: &Value) -> (f64, f64) {
    let side = |n: usize, or: f64| {
        size[n]
            .as_f64()
            .filter(|v| *v > 0.)
            .unwrap_or(or)
            .clamp(160., 900.)
    };
    (side(0, 320.), side(1, 260.))
}

pub fn list(app: &AppHandle) -> Vec<String> {
    let s = app.state::<settings::Store>().get();
    if s.widgets_on { s.widgets } else { vec![] }
}

/// `{ id, open, size }`: puts a widget on the desktop or takes it away; returns the ones that are there.
pub fn set(app: &AppHandle, arg: &Value) -> Result<Value> {
    let id = arg["id"]
        .as_str()
        .filter(|s| valid(s))
        .ok_or("Unknown widget")?;
    let open = arg["open"] == true;
    let store = app.state::<settings::Store>();
    // Hidden from the tray and one is asked for: the others stay away, only this one comes.
    let mut now = list(app);
    now.retain(|w| w != id);
    if open {
        now.push(id.into());
        store.set(|s| {
            s.widget_sizes.insert(id.into(), sized(&arg["size"]));
        });
    }
    store.set(|s| {
        s.widgets = now;
        s.widgets_on = true;
        if !open {
            s.widgets_pinned.retain(|w| w != id);
        }
    });
    if open {
        show(app, id).map_err(err)?;
    } else if let Some(w) = app.get_webview_window(&label(id)) {
        remember(app);
        w.destroy().map_err(err)?;
    }
    Ok(json!(tell(app)))
}

pub fn pinned(app: &AppHandle, label: &str) -> bool {
    let s = app.state::<settings::Store>().get();
    label
        .strip_prefix(PREFIX)
        .is_some_and(|id| s.widgets_pinned.iter().any(|w| w == id))
}

/// A pinned widget keeps its place and size; its page stops dragging it.
pub fn pin(w: &WebviewWindow, on: bool) -> tauri::Result<()> {
    let Some(id) = w.label().strip_prefix(PREFIX) else {
        return Ok(());
    };
    w.set_resizable(!on)?;
    let app = w.app_handle();
    app.state::<settings::Store>().set(|s| {
        s.widgets_pinned.retain(|x| x != id);
        if on {
            s.widgets_pinned.push(id.into());
        }
    });
    #[cfg(windows)]
    if on {
        crate::spots::record(app, w);
    }
    remember(app);
    Ok(())
}

fn tell(app: &AppHandle) -> Vec<String> {
    let now = list(app);
    if let Some(item) = app.try_state::<Item>() {
        let _ = item.0.set_checked(!now.is_empty());
    }
    let _ = app.emit_to("main", "widgets", &now);
    now
}

/// Shows or hides all of them, from the tray. With none chosen yet the home screen opens, where they are.
pub fn toggle(app: &AppHandle) -> tauri::Result<()> {
    let store = app.state::<settings::Store>();
    let s = store.get();
    if s.widgets.is_empty() {
        tell(app);
        return crate::show(app, "board", &Value::Null);
    }
    store.set(|x| x.widgets_on = !s.widgets_on);
    if s.widgets_on {
        remember(app);
        for w in windows(app) {
            w.destroy()?;
        }
    } else {
        open_all(app);
    }
    tell(app);
    Ok(())
}

pub fn open_all(app: &AppHandle) {
    for id in list(app) {
        if let Err(e) = show(app, &id) {
            eprintln!("widget {id}: {e}");
        }
    }
}

pub fn windows(app: &AppHandle) -> Vec<WebviewWindow> {
    app.webview_windows()
        .into_iter()
        .filter_map(|(l, w)| is_widget(&l).then_some(w))
        .collect()
}

/// Where they stand is written down whenever one is let go: the computer may be turned off without a goodbye.
pub fn remember(app: &AppHandle) {
    let _ = app.save_window_state(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED);
}

fn show(app: &AppHandle, id: &str) -> tauri::Result<()> {
    let label = label(id);
    if app.get_webview_window(&label).is_some() {
        return Ok(());
    }
    let store = app.state::<settings::Store>();
    let w = window(app, &label)?;
    if !store.get().widgets_placed.iter().any(|p| p == id) {
        place(app, &w)?;
        store.set(|s| s.widgets_placed.push(id.into()));
    }
    #[cfg(windows)]
    {
        crate::spots::watch(&w)?;
        crate::spots::settle(app)?;
    }
    w.show()?;
    // Showing a window brings it to the front, whatever it was told before.
    w.set_always_on_bottom(false)?;
    w.set_always_on_bottom(true)
}

pub type Rect = (i32, i32, i32, i32);
/// The first free spot of `size` in `area`: down the right edge, then the next column to the left.
fn free_spot(area: Rect, size: (i32, i32), taken: &[Rect], gap: i32) -> (i32, i32) {
    let (ax, ay, aw, ah) = area;
    let mut right = ax + aw - gap;
    while right - size.0 >= ax {
        let mut y = ay + gap;
        while y + size.1 <= ay + ah {
            let x = right - size.0;
            let hit = taken.iter().find(|(tx, ty, tw, th)| {
                x < tx + tw + gap
                    && x + size.0 + gap > *tx
                    && y < ty + th + gap
                    && y + size.1 + gap > *ty
            });
            match hit {
                None => return (x, y),
                Some((_, ty, _, th)) => y = ty + th + gap,
            }
        }
        // The next column starts left of the widgets that end this one.
        let next = taken
            .iter()
            .filter(|t| t.0 < right && t.0 + t.2 + gap > right - size.0)
            .map(|t| t.0 - gap)
            .max();
        right = next.filter(|n| *n < right).unwrap_or(right - gap);
    }
    (ax + gap, ay + gap)
}

/// Where the other widgets are.
pub fn taken(app: &AppHandle, w: &WebviewWindow) -> Vec<Rect> {
    windows(app)
        .iter()
        .filter(|x| x.label() != w.label())
        .filter_map(|x| {
            let (p, s) = (x.outer_position().ok()?, x.outer_size().ok()?);
            Some((p.x, p.y, s.width as i32, s.height as i32))
        })
        .collect()
}

pub fn place(app: &AppHandle, w: &WebviewWindow) -> tauri::Result<()> {
    let Some(m) = app.primary_monitor()? else {
        return Ok(());
    };
    let (at, area, own) = (m.work_area().position, m.work_area().size, w.outer_size()?);
    let (x, y) = free_spot(
        (at.x, at.y, area.width as i32, area.height as i32),
        (own.width as i32, own.height as i32),
        &taken(app, w),
        (12. * m.scale_factor()) as i32,
    );
    w.set_position(PhysicalPosition::new(x, y))
}

/// "Show desktop" (Win+D) lifts the desktop over every window, widgets included. While it is up they
/// go above it, and back behind the other programs when one of those returns.
#[cfg(windows)]
pub fn watch_desktop(app: &AppHandle) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GW_HWNDNEXT, GetClassNameW, GetForegroundWindow, GetWindow,
    };
    fn class(h: windows_sys::Win32::Foundation::HWND) -> String {
        let mut name = [0u16; 64];
        let n = unsafe { GetClassNameW(h, name.as_mut_ptr(), 64) };
        String::from_utf16_lossy(&name[..n.max(0) as usize])
    }
    /// The window with the desktop's icons.
    fn is_desktop(h: windows_sys::Win32::Foundation::HWND) -> bool {
        let view: Vec<u16> = "SHELLDLL_DefView\0".encode_utf16().collect();
        matches!(class(h).as_str(), "Progman" | "WorkerW")
            && !unsafe { FindWindowExW(h, std::ptr::null_mut(), view.as_ptr(), std::ptr::null()) }
                .is_null()
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let (mut up, mut rounds) = (false, 0);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let open = windows(&app);
            let handles: Vec<_> = open.iter().filter_map(|w| Some(w.hwnd().ok()?.0)).collect();
            let Some(&first) = handles.first() else {
                up = false;
                continue;
            };
            let front = unsafe { GetForegroundWindow() };
            let next = if up {
                // The desktop, the taskbar, its menus or a widget in front: still showing the desktop.
                front.is_null()
                    || handles.contains(&front)
                    || matches!(
                        class(front).as_str(),
                        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
                    )
            } else {
                // Over the widget, where the desktop never is otherwise.
                let mut below = first;
                loop {
                    below = unsafe { GetWindow(below, GW_HWNDNEXT) };
                    if below.is_null() {
                        break true;
                    }
                    if is_desktop(below) {
                        break false;
                    }
                }
            };
            if next != up {
                up = next;
                // Windows moves windows around for a moment more: told again on the next rounds.
                rounds = 3;
            }
            if rounds == 0 {
                continue;
            }
            rounds -= 1;
            for w in open {
                let _ = if up {
                    w.set_always_on_bottom(false)
                        .and_then(|_| w.set_always_on_top(false))
                        .and_then(|_| w.set_always_on_top(true))
                } else {
                    w.set_always_on_top(false)
                        .and_then(|_| w.set_always_on_bottom(false))
                        .and_then(|_| w.set_always_on_bottom(true))
                };
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_names_are_widgets() {
        assert!(valid("weather"));
        for id in ["", "../x", "Main", "a b", "abcdefghijklmnopqrstuvwxyz"] {
            assert!(!valid(id), "{id}");
        }
        assert_eq!(sized(&json!([300, 5000])), (300., 900.));
        assert_eq!(sized(&json!([0, 0])), (320., 260.));
    }

    #[test]
    fn new_widgets_take_a_free_spot() {
        let area = (0, 0, 1000, 600);
        let mut taken = vec![];
        for _ in 0..6 {
            let (x, y) = free_spot(area, (300, 250), &taken, 10);
            assert!(x >= 0 && y >= 0 && x + 300 <= 1000 && y + 250 <= 600);
            for (tx, ty, tw, th) in &taken {
                assert!(x >= tx + tw || x + 300 <= *tx || y >= ty + th || y + 250 <= *ty);
            }
            taken.push((x, y, 300, 250));
        }
        assert_eq!((taken[0].0, taken[0].1), (690, 10));
        assert_eq!((taken[1].0, taken[1].1), (690, 270));
        // Full: it still opens somewhere on the screen.
        assert_eq!(free_spot(area, (300, 250), &taken, 10), (10, 10));
    }
}
