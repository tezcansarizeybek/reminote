// A whole arrangement of desktop widgets: read to be saved under the account, and put back on this or
// another computer. Counted in cells of the grid, so it fits screens of another size.
use crate::{
    Result, err,
    grid::{Grid, Rect},
    settings, widgets,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Serialize, Deserialize)]
struct Widget {
    id: String,
    /// Which of `screens` it is on.
    screen: usize,
    cells: Rect,
    #[serde(default)]
    pinned: bool,
}
#[derive(Serialize, Deserialize)]
struct Arrangement {
    /// Columns and rows of each screen, the main one first.
    screens: Vec<(i32, i32)>,
    widgets: Vec<Widget>,
}

pub struct Monitor {
    pub area: Rect,
    pub scale: f64,
}
impl Monitor {
    pub fn new(m: &tauri::Monitor) -> Self {
        let (p, s) = (m.work_area().position, m.work_area().size);
        Self {
            area: (p.x, p.y, s.width as i32, s.height as i32),
            scale: m.scale_factor(),
        }
    }
    pub fn grid(&self) -> Grid {
        Grid::new(self.area, self.scale)
    }
    /// How far the middle of a window is from it; 0 on it.
    #[cfg(windows)]
    pub fn away(&self, (x, y, w, h): Rect) -> i64 {
        let (ax, ay, aw, ah) = self.area;
        let (cx, cy) = (x + w / 2, y + h / 2);
        let far =
            |c: i32, from: i32, side: i32| i64::from((from - c).max(c - from - side + 1).max(0));
        far(cx, ax, aw).pow(2) + far(cy, ay, ah).pow(2)
    }
    /// Whether the middle of a window is on it.
    pub fn holds(&self, (x, y, w, h): Rect) -> bool {
        let (ax, ay, aw, ah) = self.area;
        let (cx, cy) = (x + w / 2, y + h / 2);
        cx >= ax && cx < ax + aw && cy >= ay && cy < ay + ah
    }
}

/// The main screen first, then the others from left to right.
fn monitors(app: &AppHandle) -> Vec<Monitor> {
    let main = app.primary_monitor().ok().flatten().map(|m| *m.position());
    let mut all = app.available_monitors().unwrap_or_default();
    all.sort_by_key(|m| (Some(*m.position()) != main, m.position().x, m.position().y));
    all.iter().map(Monitor::new).collect()
}

pub fn rect(w: &WebviewWindow) -> tauri::Result<Rect> {
    let (p, s) = (w.outer_position()?, w.outer_size()?);
    Ok((p.x, p.y, s.width as i32, s.height as i32))
}

pub fn put(w: &WebviewWindow, to: Rect) -> tauri::Result<()> {
    if rect(w)? == to {
        return Ok(());
    }
    let at = PhysicalPosition::new(to.0, to.1);
    w.set_position(at)?;
    // Another scale on the new screen resizes it, which may move it too.
    w.set_size(PhysicalSize::new(to.2 as u32, to.3 as u32))?;
    w.set_position(at)
}

/// Wayland tells no program where its windows are.
fn places_known() -> bool {
    !cfg!(target_os = "linux") || std::env::var_os("WAYLAND_DISPLAY").is_none()
}

/// The open widgets on each screen, in cells.
fn on_grid(app: &AppHandle) -> Vec<(Monitor, Vec<(WebviewWindow, Rect)>)> {
    let mut open: Vec<_> = widgets::windows(app)
        .into_iter()
        .filter_map(|w| Some((rect(&w).ok()?, w)))
        .collect();
    monitors(app)
        .into_iter()
        .map(|m| {
            let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut open)
                .into_iter()
                .partition(|(r, _)| m.holds(*r));
            open = rest;
            let cells = m
                .grid()
                .tidy(&here.iter().map(|(r, _)| *r).collect::<Vec<_>>());
            let here = here.into_iter().map(|(_, w)| w).zip(cells).collect();
            (m, here)
        })
        .collect()
}

/// Brings the widgets onto the grid where they stand.
pub fn align(app: &AppHandle) -> tauri::Result<()> {
    if !places_known() {
        return Ok(());
    }
    for (m, here) in on_grid(app) {
        let grid = m.grid();
        for (w, cells) in here {
            put(&w, grid.pixels(cells))?;
        }
    }
    Ok(())
}

/// What is on the desktop now; null with no widgets there.
pub fn read(app: &AppHandle) -> Value {
    let pinned = app.state::<settings::Store>().get().widgets_pinned;
    let mut now = Arrangement {
        screens: vec![],
        widgets: vec![],
    };
    if places_known() {
        for (screen, (m, here)) in on_grid(app).into_iter().enumerate() {
            let grid = m.grid();
            now.screens.push((grid.cols, grid.rows));
            now.widgets
                .extend(here.into_iter().filter_map(|(w, cells)| {
                    let id = widgets::id(w.label())?.to_owned();
                    Some(Widget {
                        screen,
                        cells,
                        pinned: pinned.contains(&id),
                        id,
                    })
                }));
        }
    }
    if now.widgets.is_empty() {
        Value::Null
    } else {
        json!(now)
    }
}

/// Makes the desktop look like a saved arrangement; returns the widgets that are there.
pub fn apply(app: &AppHandle, arg: &Value) -> Result<Value> {
    let Arrangement {
        screens,
        widgets: list,
    } = Arrangement::deserialize(arg).map_err(err)?;
    let mut wanted: Vec<Widget> = vec![];
    for mut w in list {
        if widgets::valid(&w.id) && !wanted.iter().any(|x| x.id == w.id) {
            let (x, y, cw, ch) = w.cells;
            w.cells = (
                x.clamp(0, 999),
                y.clamp(0, 999),
                cw.clamp(1, 999),
                ch.clamp(1, 999),
            );
            wanted.push(w);
        }
    }
    let store = app.state::<settings::Store>();
    let pinned = store.get().widgets_pinned;
    store.set(|s| {
        s.widgets = wanted.iter().map(|w| w.id.clone()).collect();
        s.widgets_on = true;
        s.widgets_pinned = wanted
            .iter()
            .filter(|w| w.pinned)
            .map(|w| w.id.clone())
            .collect();
        for w in &wanted {
            // The old places, also those on screens that are away, belong to the arrangement before.
            s.widget_spots.remove(&w.id);
            if !s.widgets_placed.contains(&w.id) {
                s.widgets_placed.push(w.id.clone());
            }
        }
    });
    for w in widgets::windows(app) {
        if !wanted.iter().any(|x| widgets::id(w.label()) == Some(&x.id)) {
            w.destroy().map_err(err)?;
        }
    }
    let mut opened = vec![];
    let mut all = vec![];
    for w in &wanted {
        let (window, new) = widgets::build(app, &w.id).map_err(err)?;
        if new {
            opened.push(window.clone());
        } else if pinned.contains(&w.id) != w.pinned {
            window.set_resizable(!w.pinned).map_err(err)?;
            // Its page asks once, at the start.
            window.eval("location.reload()").map_err(err)?;
        }
        all.push(window);
    }
    let here_now = monitors(app);
    for (n, m) in here_now.iter().enumerate() {
        let grid = m.grid();
        // Those of a screen that is missing here go to the main one.
        let here: Vec<_> = wanted
            .iter()
            .zip(&all)
            .filter(|(w, _)| w.screen == n || n == 0 && w.screen >= here_now.len())
            .collect();
        let cells: Vec<_> = here
            .iter()
            .map(|(w, _)| {
                let from = screens.get(n).map_or(grid.cols, |s| s.0);
                (w.screen == n).then(|| grid.moved(w.cells, from))
            })
            .collect();
        let sizes: Vec<_> = here.iter().map(|(w, _)| (w.cells.2, w.cells.3)).collect();
        if places_known() {
            for ((_, window), to) in here.iter().zip(grid.arrange(&cells, &sizes)) {
                put(window, grid.pixels(to)).map_err(err)?;
            }
        }
    }
    #[cfg(windows)]
    for w in &all {
        crate::spots::record(app, w);
    }
    for w in opened {
        widgets::reveal(&w).map_err(err)?;
    }
    widgets::remember(app);
    Ok(json!(widgets::tell(app)))
}
