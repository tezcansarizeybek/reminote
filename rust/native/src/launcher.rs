//! Search and run, like Spotlight: programs, files and folders of the user, Reminote's own screens and sums.
use crate::common::{BRAND, Result, copy_text, data_dir, load, now, save, tr};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Key, Rect, Sense, Stroke, StrokeKind,
    ViewportCommand, pos2, vec2,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{Receiver, channel},
};

const WIDTH: f32 = 700.;
const HEAD: f32 = 66.;
const ROW: f32 = 52.;
const FOOT: f32 = 30.;
const ROWS: usize = 8;
const INDEX: &str = "launcher-index.json";
const USED: &str = "launcher-used.json";
/// Enough for a home folder without its libraries of code.
const MOST_FILES: usize = 80_000;
const DEEPEST: usize = 7;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
enum Kind {
    Program,
    Folder,
    File,
    /// One of Reminote's own; the desktop app opens it.
    Own,
    Sum,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    kind: Kind,
    name: String,
    /// A path, a program's number in the system, or an order for the desktop app.
    target: String,
}
#[derive(Default, Serialize, Deserialize)]
struct Index {
    made: f64,
    entries: Vec<Entry>,
}

/// Letters as they are compared: small, without the marks of Turkish and its neighbours.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| *c != '\u{307}')
        .map(|c| match c {
            'ı' | 'î' | 'í' => 'i',
            'ş' => 's',
            'ğ' => 'g',
            'ç' => 'c',
            'ö' | 'ó' | 'ô' => 'o',
            'ü' | 'û' | 'ú' => 'u',
            'â' | 'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ê' => 'e',
            c => c,
        })
        .collect()
}
/// How well a folded name answers the folded words; None when it does not.
fn score(name: &str, query: &str) -> Option<i32> {
    let mut sum = 0;
    for word in query.split_whitespace() {
        sum += match name.find(word) {
            Some(0) if name.len() == word.len() => 120,
            Some(0) => 100,
            Some(at) if !name[..at].ends_with(char::is_alphanumeric) => 80,
            Some(_) => 45,
            None => {
                // First letters: "vsc" for "visual studio code".
                let first: String = name
                    .split(|c: char| !c.is_alphanumeric())
                    .filter_map(|w| w.chars().next())
                    .collect();
                if word.len() > 1 && first.starts_with(word) {
                    70
                } else {
                    return None;
                }
            }
        };
    }
    // Of two equal ones the shorter is meant.
    (sum > 0).then(|| sum - (name.chars().count() as i32 / 6).min(12))
}
fn own() -> Vec<Entry> {
    [
        ("Reminote", "Reminote", "show #/"),
        ("Notlar", "Notes", "show #/notes"),
        ("Görevler", "Tasks", "show #/tasks"),
        ("Planlar", "Plans", "show #/planning"),
        ("Takvim", "Calendar", "show #/calendar"),
        ("Akvaryum", "Aquarium", "run aquarium"),
        ("Sanal bebek", "Virtual baby", "run baby"),
        ("Renk seçici", "Colour picker", "run color"),
        ("Ekran kaydı", "Screen recorder", "run record"),
        ("Oynatıcı", "Player", "run player"),
        ("Video düzenleyici", "Video editor", "run cut"),
        ("Görsel düzenleyici", "Picture editor", "run picture"),
        ("Ekran görüntüsü", "Screen snip", "run snip"),
        (
            "Askı (panoya kopyalananlar)",
            "Shelf (clipboard)",
            "run shelf",
        ),
        ("Hızlı not", "Quick note", "run quick"),
        ("AImece", "AImece", "show #/aimece"),
    ]
    .map(|(turkish, english, order)| Entry {
        kind: Kind::Own,
        name: tr(turkish, english).into(),
        target: order.into(),
    })
    .into()
}

// Sums

/// A sum such as `12*(3+4,5)`: + - * / ^ % and brackets. None when it is not one.
fn sum(text: &str) -> Option<f64> {
    let text: String = text
        .replace(',', ".")
        .replace('×', "*")
        .replace('÷', "/")
        .split_whitespace()
        .collect();
    if text.len() > 200
        || !text.bytes().any(|b| b.is_ascii_digit())
        || text.parse::<f64>().is_ok()
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || b"+-*/^%().".contains(&b))
    {
        return None;
    }
    let mut p = Parser(text.as_bytes(), 0);
    let value = p.add(0)?;
    (p.1 == text.len() && value.is_finite()).then_some(value)
}
struct Parser<'a>(&'a [u8], usize);
impl Parser<'_> {
    fn next(&mut self, any: &[u8]) -> Option<u8> {
        let b = *self.0.get(self.1)?;
        any.contains(&b).then(|| {
            self.1 += 1;
            b
        })
    }
    fn add(&mut self, depth: usize) -> Option<f64> {
        let mut a = self.times(depth)?;
        while let Some(op) = self.next(b"+-") {
            let b = self.times(depth)?;
            a = if op == b'+' { a + b } else { a - b };
        }
        Some(a)
    }
    fn times(&mut self, depth: usize) -> Option<f64> {
        let mut a = self.sign(depth)?;
        while let Some(op) = self.next(b"*/") {
            let b = self.sign(depth)?;
            a = if op == b'*' { a * b } else { a / b };
        }
        Some(a)
    }
    fn sign(&mut self, depth: usize) -> Option<f64> {
        if depth > 60 {
            return None;
        }
        match self.next(b"+-") {
            Some(b'-') => Some(-self.sign(depth + 1)?),
            Some(_) => self.sign(depth + 1),
            None => self.power(depth),
        }
    }
    fn power(&mut self, depth: usize) -> Option<f64> {
        let mut a = if self.next(b"(").is_some() {
            let a = self.add(depth + 1)?;
            self.next(b")")?;
            a
        } else {
            let from = self.1;
            while self.next(b"0123456789.").is_some() {}
            std::str::from_utf8(&self.0[from..self.1])
                .ok()?
                .parse()
                .ok()?
        };
        while self.next(b"%").is_some() {
            a /= 100.;
        }
        if self.next(b"^").is_some() {
            a = a.powf(self.sign(depth + 1)?);
        }
        Some(a)
    }
}
fn number(value: f64) -> String {
    let text = format!("{value:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let text = if text == "-0" { "0" } else { text };
    tr(&text.replace('.', ","), text).into()
}

// What there is to find

const SKIPPED: [&str; 9] = [
    "node_modules",
    "target",
    "vendor",
    "__pycache__",
    "venv",
    "dist",
    "build",
    "appdata",
    "library",
];
fn hidden(name: &str, _path: &std::fs::DirEntry) -> bool {
    if name.starts_with(['.', '~', '$']) || name.eq_ignore_ascii_case("desktop.ini") {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Hidden, system, or a link that could lead round in circles.
        _path
            .metadata()
            .is_ok_and(|m| m.file_attributes() & (0x2 | 0x4 | 0x400) != 0 && !is_cloud(&m))
    }
    #[cfg(not(windows))]
    false
}
/// OneDrive's folders carry the mark of a link as well.
#[cfg(windows)]
fn is_cloud(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x6 == 0 && !m.file_type().is_symlink()
}
/// Files and folders under `root`, the ones near the top first.
fn walk(root: &Path, out: &mut Vec<Entry>, most: usize) {
    let mut level = vec![root.to_path_buf()];
    for _ in 0..DEEPEST {
        let mut below = vec![];
        for dir in level {
            let Ok(found) = std::fs::read_dir(&dir) else {
                continue;
            };
            for item in found.flatten() {
                let name = item.file_name().to_string_lossy().into_owned();
                let Ok(kind) = item.file_type() else { continue };
                if kind.is_symlink() || hidden(&name, &item) {
                    continue;
                }
                if out.len() >= most {
                    return;
                }
                let path = item.path();
                out.push(Entry {
                    kind: if kind.is_dir() {
                        Kind::Folder
                    } else {
                        Kind::File
                    },
                    name: name.clone(),
                    target: path.to_string_lossy().into_owned(),
                });
                if kind.is_dir() && !SKIPPED.contains(&name.to_lowercase().as_str()) {
                    below.push(path);
                }
            }
        }
        level = below;
    }
}
fn places() -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = [
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
        dirs::picture_dir(),
        dirs::video_dir(),
        dirs::audio_dir(),
    ]
    .into_iter()
    .flatten()
    .filter(|p| p.is_dir())
    .collect();
    places.dedup();
    places
}
#[cfg(windows)]
fn programs() -> Vec<Entry> {
    use std::os::windows::process::CommandExt;
    // Also knows the Store's programs, which have no shortcut on the disk.
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ForEach-Object { $_.Name + \"`t\" + $_.AppID }";
    let Ok(out) = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x0800_0000) // No console window.
        .output()
    else {
        return vec![];
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim_start_matches('\u{feff}').split_once('\t'))
        .filter(|(name, id)| !name.trim().is_empty() && !id.starts_with("http"))
        .map(|(name, id)| Entry {
            kind: Kind::Program,
            name: name.trim().into(),
            target: id.trim().into(),
        })
        .collect()
}
#[cfg(target_os = "macos")]
fn programs() -> Vec<Entry> {
    let home = dirs::home_dir().unwrap_or_default().join("Applications");
    let places = [
        PathBuf::from("/Applications"),
        "/Applications/Utilities".into(),
        "/System/Applications".into(),
        "/System/Applications/Utilities".into(),
        home,
    ];
    places
        .iter()
        .filter_map(|p| std::fs::read_dir(p).ok())
        .flat_map(|d| d.flatten())
        .filter_map(|f| {
            let path = f.path();
            (path.extension()? == "app").then(|| Entry {
                kind: Kind::Program,
                name: path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                target: path.to_string_lossy().into(),
            })
        })
        .collect()
}
#[cfg(not(any(windows, target_os = "macos")))]
fn programs() -> Vec<Entry> {
    let own = dirs::data_dir().unwrap_or_default().join("applications");
    let places = [
        own,
        "/usr/share/applications".into(),
        "/usr/local/share/applications".into(),
        "/var/lib/flatpak/exports/share/applications".into(),
    ];
    places
        .iter()
        .filter_map(|p| std::fs::read_dir(p).ok())
        .flat_map(|d| d.flatten())
        .filter_map(|f| {
            let path = f.path();
            if path.extension()? != "desktop" {
                return None;
            }
            let text = std::fs::read_to_string(&path).ok()?;
            if text.lines().any(|l| l.trim() == "NoDisplay=true") {
                return None;
            }
            let name = text.lines().find_map(|l| l.strip_prefix("Name="))?;
            Some(Entry {
                kind: Kind::Program,
                name: name.into(),
                target: path.file_stem()?.to_string_lossy().into(),
            })
        })
        .collect()
}
fn make_index() -> Index {
    let mut entries = programs();
    let mut names = std::collections::HashSet::new();
    entries.retain(|e| names.insert(e.name.clone()));
    let places = places();
    let most = entries.len() + MOST_FILES;
    for place in &places {
        entries.push(Entry {
            kind: Kind::Folder,
            name: place
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            target: place.to_string_lossy().into(),
        });
    }
    for place in &places {
        walk(place, &mut entries, most);
    }
    Index {
        made: now(),
        entries,
    }
}

// Opening what was found

#[cfg(windows)]
fn start(target: &str, arguments: Option<&str>) -> Result<()> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (target, arguments) = (wide(target), arguments.map(wide));
    let done = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            target.as_ptr(),
            arguments.as_ref().map_or(std::ptr::null(), |a| a.as_ptr()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if done as isize > 32 {
        Ok(())
    } else {
        Err(tr("Açılamadı.", "It could not be opened.").into())
    }
}
fn run(e: &Entry) -> Result<()> {
    match e.kind {
        Kind::Own => println!("{}", e.target),
        Kind::Sum => copy_text(&e.target)?,
        #[cfg(windows)]
        Kind::Program => start(&format!(r"shell:AppsFolder\{}", e.target), None)?,
        #[cfg(windows)]
        _ => start(&e.target, None)?,
        #[cfg(target_os = "macos")]
        _ => drop(Command::new("open").arg(&e.target).spawn()?),
        #[cfg(not(any(windows, target_os = "macos")))]
        Kind::Program => drop(Command::new("gtk-launch").arg(&e.target).spawn()?),
        #[cfg(not(any(windows, target_os = "macos")))]
        _ => drop(Command::new("xdg-open").arg(&e.target).spawn()?),
    }
    Ok(())
}
/// Shows a file in its folder.
fn reveal(e: &Entry) -> Result<()> {
    #[cfg(windows)]
    // A path cannot hold a quotation mark.
    start("explorer.exe", Some(&format!("/select,\"{}\"", e.target)))?;
    #[cfg(target_os = "macos")]
    Command::new("open").args(["-R", &e.target]).spawn()?;
    #[cfg(not(any(windows, target_os = "macos")))]
    if let Some(dir) = Path::new(&e.target).parent() {
        Command::new("xdg-open").arg(dir).spawn()?;
    }
    Ok(())
}

pub fn open() -> Result<()> {
    data_dir()?;
    let view = egui::ViewportBuilder::default()
        .with_title(tr("Ara ve çalıştır", "Search and run"))
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_inner_size([WIDTH, HEAD + ROW * ROWS as f32 + FOOT + 12.]);
    crate::common::show(view, |cc| {
        let (send, fresh) = channel();
        let ctx = cc.egui_ctx.clone();
        let index: Index = load(INDEX).unwrap_or_default();
        // The old list answers at once; a new one follows when it is no longer fresh.
        if now() - index.made > 120. || index.made > now() {
            std::thread::spawn(move || {
                let index = make_index();
                if let Err(e) = save(INDEX, &index) {
                    eprintln!("{INDEX}: {e}");
                }
                let _ = send.send(index);
                ctx.request_repaint();
            });
        }
        let ready = !index.entries.is_empty();
        let mut l = Launcher {
            fresh,
            all: vec![],
            used: load(USED).unwrap_or_default(),
            query: String::new(),
            found: vec![],
            chosen: 0,
            ready,
            focused: false,
            error: None,
        };
        l.fill(index);
        #[cfg(debug_assertions)]
        if let Ok(query) = std::env::var("REMINOTE_VIEW") {
            l.query = query;
            l.look();
        }
        l
    })
}

struct Launcher {
    fresh: Receiver<Index>,
    /// Every entry with its folded name.
    all: Vec<(String, Entry)>,
    /// How often each was opened, so that habits come first.
    used: HashMap<String, u32>,
    query: String,
    found: Vec<Entry>,
    chosen: usize,
    ready: bool,
    focused: bool,
    error: Option<String>,
}
impl Launcher {
    fn fill(&mut self, index: Index) {
        self.all = own()
            .into_iter()
            .chain(index.entries)
            .map(|e| (fold(&e.name), e))
            .collect();
        self.look();
    }
    fn look(&mut self) {
        self.found = find(&self.all, &self.used, &self.query);
        self.chosen = self.chosen.min(self.found.len().saturating_sub(1));
    }
    fn act(&mut self, ctx: &egui::Context, how: impl Fn(&Entry) -> Result<()>) {
        let Some(e) = self.found.get(self.chosen) else {
            return;
        };
        match how(e) {
            Ok(()) => {
                if e.kind != Kind::Sum {
                    *self.used.entry(e.target.clone()).or_default() += 1;
                    let _ = save(USED, &self.used);
                }
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}
fn find(all: &[(String, Entry)], used: &HashMap<String, u32>, query: &str) -> Vec<Entry> {
    let mut found: Vec<(i32, &Entry)> = vec![];
    let folded = fold(query);
    let habit = |e: &Entry| (used.get(&e.target).copied().unwrap_or(0).min(12) * 4) as i32;
    if folded.trim().is_empty() {
        found.extend(
            all.iter()
                .map(|(_, e)| (habit(e), e))
                .filter(|(h, e)| *h > 0 || e.kind == Kind::Own),
        );
    } else {
        for (name, e) in all {
            if let Some(s) = score(name, &folded) {
                let bonus = match e.kind {
                    Kind::Program => 30,
                    Kind::Own => 26,
                    Kind::Folder => 8,
                    _ => 0,
                };
                found.push((s + bonus + habit(e), e));
            }
        }
    }
    // Stable: the ones near the top of the disk stay first among equals.
    found.sort_by_key(|(s, _)| -s);
    let answer = sum(query).map(|value| Entry {
        kind: Kind::Sum,
        name: format!("= {}", number(value)),
        target: number(value),
    });
    answer
        .into_iter()
        .chain(found.into_iter().map(|(_, e)| e.clone()))
        .take(ROWS)
        .collect()
}

fn badge(p: &egui::Painter, rect: Rect, e: &Entry) {
    let (color, letters) = match e.kind {
        Kind::Program => (
            Color32::from_rgb(72, 118, 214),
            e.name.chars().take(1).collect::<String>().to_uppercase(),
        ),
        Kind::Own => (BRAND, "R".into()),
        Kind::Sum => (Color32::from_rgb(180, 112, 34), "=".into()),
        Kind::Folder => (Color32::from_rgb(214, 160, 50), String::new()),
        Kind::File => (
            Color32::from_rgb(92, 104, 116),
            Path::new(&e.name)
                .extension()
                .map(|x| x.to_string_lossy().chars().take(4).collect::<String>())
                .unwrap_or_default()
                .to_uppercase(),
        ),
    };
    if e.kind == Kind::Folder {
        let tab = Rect::from_min_size(rect.min + vec2(3., 6.), vec2(14., 8.));
        p.rect_filled(tab, 3., color.gamma_multiply(0.8));
        let body = Rect::from_min_max(rect.min + vec2(3., 10.), rect.max - vec2(3., 5.));
        p.rect_filled(body, 4., color);
        return;
    }
    // The chosen row has the brand's colour as well.
    p.rect(
        rect,
        9.,
        color,
        Stroke::new(1_f32, Color32::from_white_alpha(70)),
        StrokeKind::Inside,
    );
    let size = if letters.chars().count() > 2 {
        10.
    } else {
        17.
    };
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        letters,
        FontId::proportional(size),
        Color32::WHITE,
    );
}
fn detail(e: &Entry) -> String {
    match e.kind {
        Kind::Program => tr("Uygulama", "Program").into(),
        Kind::Own => "Reminote".into(),
        Kind::Sum => tr("Enter kopyalar", "Enter copies it").into(),
        _ => Path::new(&e.target)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}
impl eframe::App for Launcher {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Ok(index) = self.fresh.try_recv() {
            self.ready = true;
            self.fill(index);
        }
        let (up, down, enter, with, escape, focus) = ctx.input_mut(|i| {
            let ctrl = egui::Modifiers::COMMAND;
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.key_pressed(Key::Enter) && !i.modifiers.command,
                i.consume_key(ctrl, Key::Enter),
                i.key_pressed(Key::Escape),
                i.viewport().focused,
            )
        });
        // Clicking elsewhere closes it, once it has had the focus.
        self.focused |= focus == Some(true);
        if escape || self.focused && focus == Some(false) && !cfg!(debug_assertions) {
            return ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if down && self.chosen + 1 < self.found.len() {
            self.chosen += 1;
        }
        if up {
            self.chosen = self.chosen.saturating_sub(1);
        }
        let dark = ctx.style().visuals.dark_mode;
        let (paper, ink, weak) = if dark {
            (
                Color32::from_rgb(28, 32, 30),
                Color32::from_gray(238),
                Color32::from_gray(155),
            )
        } else {
            (
                Color32::from_rgb(252, 253, 252),
                Color32::from_gray(28),
                Color32::from_gray(105),
            )
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let rows = self.found.len().max(1);
                let height = HEAD + ROW * rows as f32 + FOOT + 8.;
                // No larger than what is seen: the rest would take the clicks meant for what is behind.
                if (ctx.screen_rect().height() - height - 2.).abs() > 1. {
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(WIDTH, height + 2.)));
                }
                let whole = Rect::from_min_size(pos2(1., 1.), vec2(WIDTH - 2., height));
                ui.painter().rect(
                    whole,
                    CornerRadius::same(18),
                    paper,
                    Stroke::new(1_f32, Color32::from_gray(128).gamma_multiply(0.45)),
                    StrokeKind::Inside,
                );
                let glass = pos2(36., 33.);
                let line = Stroke::new(2.2_f32, weak);
                ui.painter().circle_stroke(glass, 8., line);
                ui.painter()
                    .line_segment([glass + vec2(6., 6.), glass + vec2(12., 12.)], line);
                let edit = egui::TextEdit::singleline(&mut self.query)
                    .frame(false)
                    .font(FontId::proportional(22.))
                    .text_color(ink)
                    .hint_text(tr(
                        "Uygulama, dosya, klasör ara ya da hesap yap",
                        "Find a program, file or folder, or do a sum",
                    ));
                let at = Rect::from_min_size(pos2(62., 17.), vec2(WIDTH - 86., 32.));
                let r = ui.put(at, edit);
                if r.changed() {
                    self.chosen = 0;
                    self.error = None;
                    self.look();
                }
                r.request_focus();
                let top = Rect::from_min_size(pos2(14., HEAD - 1.), vec2(WIDTH - 28., 1.));
                ui.painter()
                    .rect_filled(top, 0., Color32::from_gray(128).gamma_multiply(0.25));
                let mut clicked = false;
                let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
                for (n, e) in self.found.iter().enumerate() {
                    let row = Rect::from_min_size(
                        pos2(8., HEAD + 4. + n as f32 * ROW),
                        vec2(WIDTH - 16., ROW - 2.),
                    );
                    let r = ui.interact(row, ui.id().with(n), Sense::click());
                    if r.hovered() && moved || r.clicked() {
                        self.chosen = n;
                    }
                    clicked |= r.clicked();
                    let on = self.chosen == n;
                    let p = ui.painter();
                    if on {
                        p.rect_filled(row, 11., BRAND);
                    }
                    let icon = Rect::from_min_size(row.min + vec2(9., 8.), vec2(34., 34.));
                    badge(p, icon, e);
                    let text = |s: String, size: f32, color: Color32, y: f32| {
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            s,
                            FontId::proportional(size),
                            color,
                        );
                        job.wrap = egui::text::TextWrapping::truncate_at_width(WIDTH - 110.);
                        let galley = ui.fonts(|f| f.layout_job(job));
                        p.galley(row.min + vec2(56., y), galley, color);
                    };
                    let (name, below) = if on {
                        (Color32::WHITE, Color32::from_white_alpha(200))
                    } else {
                        (ink, weak)
                    };
                    text(e.name.clone(), 15.5, name, 6.);
                    text(detail(e), 12., below, 27.);
                }
                if self.found.is_empty() {
                    let words = if self.ready {
                        tr("Sonuç yok", "Nothing found")
                    } else {
                        tr("Liste hazırlanıyor…", "Making the list…")
                    };
                    ui.painter().text(
                        pos2(WIDTH / 2., HEAD + ROW / 2.),
                        Align2::CENTER_CENTER,
                        words,
                        FontId::proportional(15.),
                        weak,
                    );
                }
                let hint = self.error.clone().unwrap_or_else(|| {
                    tr(
                        "Enter: aç   ·   Ctrl+Enter: klasöründe göster   ·   Esc: kapat",
                        "Enter: open   ·   Ctrl+Enter: show in its folder   ·   Esc: close",
                    )
                    .into()
                });
                ui.painter().text(
                    pos2(22., whole.bottom() - FOOT / 2. - 1.),
                    Align2::LEFT_CENTER,
                    hint,
                    FontId::proportional(12.),
                    weak,
                );
                if with {
                    let file = self
                        .found
                        .get(self.chosen)
                        .is_some_and(|e| matches!(e.kind, Kind::File | Kind::Folder));
                    if file {
                        self.act(ctx, reveal);
                    }
                } else if enter || clicked {
                    self.act(ctx, run);
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(kind: Kind, name: &str) -> (String, Entry) {
        let e = Entry {
            kind,
            name: name.into(),
            target: name.into(),
        };
        (fold(name), e)
    }
    #[test]
    fn turkish_letters_do_not_matter() {
        assert_eq!(fold("İŞ ılık ÇÖĞÜ"), "is ilik cogu");
        assert!(score(&fold("Fatura Şubat.pdf"), &fold("subat")).is_some());
    }
    #[test]
    fn better_answers_come_first() {
        let all = [
            entry(Kind::File, "my code.txt"),
            entry(Kind::File, "encode.rs"),
            entry(Kind::Program, "Visual Studio Code"),
            entry(Kind::File, "other.txt"),
        ];
        let names = |q: &str, used: &HashMap<String, u32>| -> Vec<String> {
            find(&all, used, q).into_iter().map(|e| e.name).collect()
        };
        let mut used = HashMap::new();
        assert_eq!(
            names("code", &used),
            ["Visual Studio Code", "my code.txt", "encode.rs"]
        );
        assert_eq!(names("vsc", &used), ["Visual Studio Code"]);
        assert!(names("nothing", &used).is_empty());
        used.insert("encode.rs".into(), 30);
        assert_eq!(names("code", &used)[0], "Visual Studio Code");
        assert_eq!(names("code", &used)[1], "encode.rs");
    }
    #[test]
    fn sums() {
        for (text, value) in [
            ("2+3*4", 14.),
            ("(2+3)*4", 20.),
            ("1,5*2", 3.),
            ("-2^2", -4.),
            ("2^3^2", 512.),
            ("200*18%", 36.),
            ("10/4 - 1", 1.5),
        ] {
            assert_eq!(sum(text), Some(value), "{text}");
        }
        for not in ["", "5", "2+", "(1", "abc", "1/0", "1..2+1", "note 2+2"] {
            assert_eq!(sum(not), None, "{not}");
        }
        assert_eq!(sum(&"(".repeat(150)), None);
        assert_eq!(sum(&format!("{}1", "-".repeat(150))), None);
    }
    #[test]
    fn walks_without_hidden_and_library_folders() {
        let root = std::env::temp_dir().join(format!("reminote-walk-{}", std::process::id()));
        for dir in ["a/b", "node_modules/x", ".git/y"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in ["a/b/c.txt", "node_modules/x/d.js", ".git/y/e"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        let mut out = vec![];
        walk(&root, &mut out, 100);
        let mut names: Vec<_> = out.iter().map(|e| e.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["a", "b", "c.txt", "node_modules"]);
        let mut few = vec![];
        walk(&root, &mut few, 2);
        assert_eq!(few.len(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }
}
