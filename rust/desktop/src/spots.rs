// Where each widget belongs on each screen. Windows moves windows away when a screen is unplugged; they
// go back once it returns. Only a move by hand changes what is remembered.
use crate::{
    settings::{self, Spot},
    widgets,
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW},
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{WM_DISPLAYCHANGE, WM_EXITSIZEMOVE, WM_NCDESTROY},
    },
};

struct Screen {
    id: String,
    /// The part without the taskbar.
    area: (i32, i32, i32, i32),
    at: (i32, i32),
    scale: f64,
}

/// The name of the screen itself: `\\.\DISPLAY2` may be another one after plugging in again.
fn screen_id(name: &str) -> String {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    for n in 0.. {
        let mut d = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // 1: EDD_GET_DEVICE_INTERFACE_NAME, and below DISPLAY_DEVICE_ACTIVE.
        if !unsafe { EnumDisplayDevicesW(windows_core::PCWSTR(wide.as_ptr()), n, &mut d, 1) }
            .as_bool()
        {
            break;
        }
        let end = d.DeviceID.iter().position(|c| *c == 0).unwrap_or(0);
        if d.StateFlags.0 & 1 != 0 && end > 0 {
            return String::from_utf16_lossy(&d.DeviceID[..end]);
        }
    }
    name.into()
}

fn screens(app: &AppHandle) -> Vec<Screen> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let (p, s) = (m.work_area().position, m.work_area().size);
            Screen {
                id: screen_id(m.name().map_or("", |n| n)),
                area: (p.x, p.y, s.width as i32, s.height as i32),
                at: (m.position().x, m.position().y),
                scale: m.scale_factor(),
            }
        })
        .collect()
}

/// Puts a new spot first among the screens that are there. Screens that are away stay ahead of it:
/// the widget still goes back to them.
fn keep(spots: &mut Vec<Spot>, new: Spot, here: impl Fn(&str) -> bool) {
    spots.retain(|s| s.screen != new.screen);
    let at = spots
        .iter()
        .position(|s| here(&s.screen))
        .unwrap_or(spots.len());
    spots.insert(at, new);
}

/// Position and size of a spot in pixels, inside the screen even if its resolution changed.
fn pixels(spot: &Spot, on: &Screen) -> ((i32, i32), (i32, i32)) {
    let px = |v: f64| (v * on.scale).round() as i32;
    let (w, h) = (px(spot.width), px(spot.height));
    let (ax, ay, aw, ah) = on.area;
    let x = (on.at.0 + px(spot.x)).min(ax + aw - w).max(ax);
    let y = (on.at.1 + px(spot.y)).min(ay + ah - h).max(ay);
    ((x, y), (w, h))
}

fn spots(app: &AppHandle, w: &WebviewWindow) -> Vec<Spot> {
    widgets::id(w.label())
        .and_then(|id| app.state::<settings::Store>().get().widget_spots.remove(id))
        .unwrap_or_default()
}

/// Remembers where a widget stands now.
pub fn record(app: &AppHandle, w: &WebviewWindow) {
    let (Some(id), Ok(p), Ok(s)) = (widgets::id(w.label()), w.outer_position(), w.inner_size())
    else {
        return;
    };
    let all = screens(app);
    let (cx, cy) = (p.x + s.width as i32 / 2, p.y + s.height as i32 / 2);
    let Some(on) = all.iter().find(|m| inside(m.area, cx, cy)) else {
        return;
    };
    let spot = Spot {
        screen: on.id.clone(),
        x: f64::from(p.x - on.at.0) / on.scale,
        y: f64::from(p.y - on.at.1) / on.scale,
        width: f64::from(s.width) / on.scale,
        height: f64::from(s.height) / on.scale,
    };
    app.state::<settings::Store>().set(|x| {
        keep(
            x.widget_spots.entry(id.into()).or_default(),
            spot,
            |screen| all.iter().any(|m| m.id == screen),
        )
    });
}

fn inside((ax, ay, aw, ah): (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= ax && x < ax + aw && y >= ay && y < ay + ah
}

/// Puts every widget where it belongs with the screens there are now. Those whose screens are all away
/// wait in a free spot, which is not remembered.
pub fn settle(app: &AppHandle) -> tauri::Result<()> {
    let all = screens(app);
    let mut waiting = vec![];
    for w in widgets::windows(app) {
        let spots = spots(app, &w);
        if spots.is_empty() {
            record(app, &w);
            continue;
        }
        let found = spots
            .iter()
            .find_map(|s| Some((s, all.iter().find(|m| m.id == s.screen)?)));
        let Some((spot, on)) = found else {
            waiting.push(w);
            continue;
        };
        let ((x, y), (width, height)) = pixels(spot, on);
        let at = PhysicalPosition::new(x, y);
        let size = PhysicalSize::new(width as u32, height as u32);
        if w.outer_position()? != at || w.inner_size()? != size {
            w.set_position(at)?;
            // Another scale on the new screen resizes it, which may move it too.
            w.set_size(size)?;
            w.set_position(at)?;
        }
    }
    for w in waiting {
        let (p, s) = (w.outer_position()?, w.outer_size()?);
        let (r, b) = (p.x + s.width as i32, p.y + s.height as i32);
        let seen = all
            .iter()
            .any(|m| inside(m.area, p.x, p.y) && inside(m.area, r - 1, b - 1));
        let covered = widgets::taken(app, &w)
            .iter()
            .any(|(x, y, tw, th)| p.x < x + tw && r > *x && p.y < y + th && b > *y);
        if !seen || covered {
            widgets::place(app, &w)?;
        }
    }
    Ok(())
}

/// Screens come and go in several steps, and Windows moves windows itself meanwhile: waits for quiet,
/// then looks once more.
fn screens_changed(app: AppHandle) {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let mine = LAST.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        for wait in [1000, 2500] {
            std::thread::sleep(Duration::from_millis(wait));
            if LAST.load(Ordering::SeqCst) != mine {
                return;
            }
            if let Err(e) = settle(&app) {
                eprintln!("widget screens: {e}");
            }
        }
    });
}

/// Hears about moves by hand and changes of the screens, which the window events do not tell apart.
pub fn watch(w: &WebviewWindow) -> tauri::Result<()> {
    let handle = w.hwnd()?.0 as isize;
    let w2 = w.clone();
    w.run_on_main_thread(move || unsafe {
        let data = Box::into_raw(Box::new(w2));
        if !SetWindowSubclass(HWND(handle as _), Some(heard), 1, data as usize).as_bool() {
            drop(Box::from_raw(data));
        }
    })
}

unsafe extern "system" fn heard(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    let w = data as *mut WebviewWindow;
    match msg {
        WM_EXITSIZEMOVE => {
            let w = unsafe { (*w).clone() };
            std::thread::spawn(move || record(w.app_handle(), &w));
        }
        WM_DISPLAYCHANGE => screens_changed(unsafe { (*w).app_handle().clone() }),
        // The last message a window gets.
        WM_NCDESTROY => drop(unsafe { Box::from_raw(w) }),
        _ => {}
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(screen: &str, x: f64) -> Spot {
        Spot {
            screen: screen.into(),
            x,
            y: 20.,
            width: 300.,
            height: 200.,
        }
    }
    fn order(spots: &[Spot]) -> Vec<(&str, f64)> {
        spots.iter().map(|s| (s.screen.as_str(), s.x)).collect()
    }

    #[test]
    fn a_screen_that_is_away_keeps_its_widget() {
        let mut spots = vec![];
        keep(&mut spots, spot("one", 1.), |_| true);
        keep(&mut spots, spot("two", 2.), |_| true);
        assert_eq!(order(&spots), [("two", 2.), ("one", 1.)]);
        // The second screen is unplugged and the widget is moved on the first.
        keep(&mut spots, spot("one", 3.), |s| s == "one");
        assert_eq!(order(&spots), [("two", 2.), ("one", 3.)]);
        // With both there, moving it to the first is a choice.
        keep(&mut spots, spot("one", 4.), |_| true);
        assert_eq!(order(&spots), [("one", 4.), ("two", 2.)]);
    }

    #[test]
    fn spots_follow_the_screen_and_stay_inside() {
        let mut on = Screen {
            id: "two".into(),
            area: (-1920, 0, 1920, 1040),
            at: (-1920, 0),
            scale: 1.,
        };
        assert_eq!(pixels(&spot("two", 100.), &on), ((-1820, 20), (300, 200)));
        on.at = (2560, 0);
        on.area = (2560, 0, 1920, 1040);
        on.scale = 1.5;
        assert_eq!(pixels(&spot("two", 100.), &on), ((2710, 30), (450, 300)));
        assert_eq!(pixels(&spot("two", 5000.), &on).0, (4030, 30));
    }
}
