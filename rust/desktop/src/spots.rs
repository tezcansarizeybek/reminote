// Where each widget belongs on each screen. Windows moves windows away when a screen is unplugged; they
// go back once it returns. Only a move by hand changes what is remembered.
use crate::{
    arrangement::{self, Monitor},
    grid::Rect,
    settings::{self, Spot},
    widgets,
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW},
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{WM_DISPLAYCHANGE, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_NCDESTROY},
    },
};

struct Screen {
    id: String,
    /// The part without the taskbar, and its scale.
    part: Monitor,
    at: (i32, i32),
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
        .map(|m| Screen {
            id: screen_id(m.name().map_or("", |n| n)),
            part: Monitor::new(m),
            at: (m.position().x, m.position().y),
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
fn pixels(spot: &Spot, on: &Screen) -> Rect {
    let px = |v: f64| (v * on.part.scale).round() as i32;
    let (w, h) = (px(spot.width), px(spot.height));
    let (ax, ay, aw, ah) = on.part.area;
    let x = (on.at.0 + px(spot.x)).min(ax + aw - w).max(ax);
    let y = (on.at.1 + px(spot.y)).min(ay + ah - h).max(ay);
    (x, y, w, h)
}

fn spots(app: &AppHandle, w: &WebviewWindow) -> Vec<Spot> {
    widgets::id(w.label())
        .and_then(|id| app.state::<settings::Store>().get().widget_spots.remove(id))
        .unwrap_or_default()
}

/// Remembers where a widget stands now.
pub fn record(app: &AppHandle, w: &WebviewWindow) {
    let (Some(id), Ok(p)) = (widgets::id(w.label()), arrangement::rect(w)) else {
        return;
    };
    let all = screens(app);
    let Some(on) = all.iter().find(|m| m.part.holds(p)) else {
        return;
    };
    let scale = on.part.scale;
    let spot = Spot {
        screen: on.id.clone(),
        x: f64::from(p.0 - on.at.0) / scale,
        y: f64::from(p.1 - on.at.1) / scale,
        width: f64::from(p.2) / scale,
        height: f64::from(p.3) / scale,
    };
    app.state::<settings::Store>().set(|x| {
        keep(
            x.widget_spots.entry(id.into()).or_default(),
            spot,
            |screen| all.iter().any(|m| m.id == screen),
        )
    });
}

/// Puts every widget where it belongs with the screens there are now. Those whose screens are all away
/// wait in a free spot, which is not remembered.
pub fn settle(app: &AppHandle) -> tauri::Result<()> {
    let all = screens(app);
    let grid = widgets::on_grid(app);
    let (mut placed, mut waiting, mut new) = (vec![], vec![], vec![]);
    for w in widgets::windows(app) {
        let spots = spots(app, &w);
        if spots.is_empty() {
            let at = arrangement::rect(&w)?;
            let on = all.iter().position(|m| m.part.holds(at));
            new.push(w.clone());
            placed.push((w, on, at));
            continue;
        }
        let found = spots
            .iter()
            .find_map(|s| Some((s, all.iter().position(|m| m.id == s.screen)?)));
        match found {
            Some((spot, on)) => placed.push((w, Some(on), pixels(spot, &all[on]))),
            None => waiting.push(w),
        }
    }
    if grid {
        for (n, screen) in all.iter().enumerate() {
            let grid = screen.part.grid();
            let mut here: Vec<_> = placed.iter_mut().filter(|p| p.1 == Some(n)).collect();
            let cells = grid.tidy(&here.iter().map(|p| p.2).collect::<Vec<_>>());
            for (p, c) in here.iter_mut().zip(cells) {
                p.2 = grid.pixels(c);
            }
        }
    }
    for (w, _, to) in &placed {
        arrangement::put(w, *to)?;
    }
    for w in new {
        record(app, &w);
    }
    for w in waiting {
        let at = arrangement::rect(&w)?;
        let (r, b) = (at.0 + at.2, at.1 + at.3);
        let seen = all
            .iter()
            .any(|m| m.part.holds((at.0, at.1, 0, 0)) && m.part.holds((r - 1, b - 1, 0, 0)));
        let covered = widgets::taken(app, &w)
            .iter()
            .any(|x| crate::grid::hit(at, *x));
        if !seen || covered {
            widgets::place(app, &w)?;
        }
    }
    Ok(())
}

/// A widget was let go after moving or resizing it by hand: it goes to the nearest cells.
fn dropped(app: &AppHandle, w: &WebviewWindow, before: Option<Rect>) -> tauri::Result<()> {
    let all = screens(app);
    let now = arrangement::rect(w)?;
    // Left partly outside: the nearest screen.
    let on = all.iter().min_by_key(|m| m.part.away(now));
    if let (true, Some(on)) = (widgets::on_grid(app), on) {
        let grid = on.part.grid();
        let mut others = widgets::taken(app, w);
        others.retain(|r| on.part.holds(*r));
        let before = before.and_then(|old| {
            let from = all.iter().find(|m| m.part.holds(old))?;
            let cells = from.part.grid().tidy(&[old])[0];
            // On another screen only its size matters, which that screen's scale may have changed.
            Some(if from.id == on.id {
                (old, cells)
            } else {
                (now, cells)
            })
        });
        let to = grid.drop(now, before, &grid.tidy(&others));
        arrangement::put(w, grid.pixels(to))?;
        // The others stay in line with it from now on, too.
        for x in widgets::windows(app) {
            let home = spots(app, &x)
                .iter()
                .find_map(|s| all.iter().find(|m| m.id == s.screen).map(|m| m.id.clone()));
            if x.label() != w.label() && home.as_ref() == Some(&on.id) {
                record(app, &x);
            }
        }
    }
    record(app, w);
    widgets::remember(app);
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

struct Watched {
    w: WebviewWindow,
    /// Where it was when the move began.
    from: Option<Rect>,
}

/// Hears about moves by hand and changes of the screens, which the window events do not tell apart.
pub fn watch(w: &WebviewWindow) -> tauri::Result<()> {
    let handle = w.hwnd()?.0 as isize;
    let w2 = w.clone();
    w.run_on_main_thread(move || unsafe {
        let data = Box::into_raw(Box::new(Watched { w: w2, from: None }));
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
    let own = data as *mut Watched;
    match msg {
        WM_ENTERSIZEMOVE => unsafe { (*own).from = arrangement::rect(&(*own).w).ok() },
        WM_EXITSIZEMOVE => {
            let (w, from) = unsafe { ((*own).w.clone(), (*own).from.take()) };
            std::thread::spawn(move || {
                if let Err(e) = dropped(w.app_handle(), &w, from) {
                    eprintln!("widget move: {e}");
                }
            });
        }
        WM_DISPLAYCHANGE => screens_changed(unsafe { (*own).w.app_handle().clone() }),
        // The last message a window gets.
        WM_NCDESTROY => drop(unsafe { Box::from_raw(own) }),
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
            part: Monitor {
                area: (-1920, 0, 1920, 1040),
                scale: 1.,
            },
            at: (-1920, 0),
        };
        assert_eq!(pixels(&spot("two", 100.), &on), (-1820, 20, 300, 200));
        on.at = (2560, 0);
        on.part.area = (2560, 0, 1920, 1040);
        on.part.scale = 1.5;
        assert_eq!(pixels(&spot("two", 100.), &on), (2710, 30, 450, 300));
        assert_eq!(pixels(&spot("two", 5000.), &on), (4030, 30, 450, 300));
    }
}
