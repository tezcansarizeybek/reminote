//! Video editor: clips in a row, with texts, pictures, films and sounds laid over them.
mod model;
mod timeline;

use crate::{
    common::{self, Result, tr},
    ink::{self, Side},
    media::{
        self, Gate, Tools, clock, num,
        playback::{Picture, Playback, Source},
        sound::Speaker,
    },
};
use eframe::egui::*;
use model::{BLENDS, Clip, Item, Kind, LOOKS, Project, Text};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

const FILE: &str = "cut.json";
const ACCENT: Color32 = Color32::from_rgb(112, 142, 255);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pick {
    Clip(usize),
    Item(usize),
}
/// What a worker finds out about the files.
enum News {
    Clip(Box<Clip>),
    Sound(PathBuf, f64),
    Film(Box<Clip>),
    Thumb((PathBuf, u32), ColorImage),
    Wave(PathBuf, Vec<u8>),
    Failed(PathBuf, String),
}
enum Wish {
    Add(PathBuf),
    /// As something laid over the line.
    Over(PathBuf),
    Thumb(PathBuf, u32, bool),
    Wave(PathBuf),
}
struct Export {
    child: Arc<Mutex<Option<Child>>>,
    news: Receiver<std::result::Result<f32, String>>,
    done: f32,
    to: PathBuf,
}
struct Editor {
    gate: Gate,
    orders: Receiver<String>,
    speaker: Option<Speaker>,
    /// Texts of the preview; gone with the window.
    dir: PathBuf,
    p: Project,
    /// The project as it was after the last finished change, for undo.
    settled: Project,
    past: Vec<Project>,
    future: Vec<Project>,
    /// What the preview shows, to see when it is out of date.
    drawn: Option<Project>,
    redraw: Instant,
    file: Option<PathBuf>,
    /// Comes back the next time; only the first window does that.
    keep: bool,
    pick: Option<Pick>,
    head: f64,
    playing: bool,
    playback: Option<Playback>,
    /// The preview does not reach to the end; it goes on from here.
    until: f64,
    texture: Option<TextureHandle>,
    wishes: Sender<Wish>,
    news: Receiver<News>,
    adding: usize,
    thumbs: HashMap<(PathBuf, u32), Option<TextureHandle>>,
    waves: HashMap<PathBuf, Vec<u8>>,
    zoom: f32,
    hold: Option<timeline::Hold>,
    exporting: Option<Export>,
    export_open: bool,
    exported: Option<PathBuf>,
    quality: usize,
    format: usize,
    height: u32,
    message: Option<String>,
    /// A good one goes by itself.
    read: Option<Instant>,
}
fn thumb(tools: &Tools, path: &Path, second: u32, still: bool) -> Option<ColorImage> {
    let mut c = tools.run();
    c.args(["-loglevel", "error"]);
    if !still {
        c.args(["-ss", &second.to_string()]);
    }
    let out = c
        .arg("-i")
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-vf",
            "scale=-2:54",
            "-c:v",
            "png",
        ])
        .args(["-f", "image2pipe", "pipe:1"])
        .output()
        .ok()?;
    let p = image::load_from_memory(&out.stdout).ok()?.into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [p.width() as usize, p.height() as usize],
        &p,
    ))
}
/// The loudest sample of every twentieth of a second.
fn wave(tools: &Tools, path: &Path) -> Vec<u8> {
    let out = tools
        .run()
        .args(["-loglevel", "error", "-i"])
        .arg(path)
        .args([
            "-map", "0:a:0", "-ac", "1", "-ar", "4000", "-f", "u8", "pipe:1",
        ])
        .output();
    out.map_or(vec![], |o| {
        o.stdout
            .chunks(200)
            .map(|c| c.iter().map(|s| s.abs_diff(128)).max().unwrap_or(0))
            .collect()
    })
}
/// Looks into files one after the other, away from the window.
fn worker(wishes: Receiver<Wish>, to: Sender<News>, ctx: Context) {
    let mut tools = Tools::find();
    while let Ok(wish) = wishes.recv() {
        while tools.is_none() {
            std::thread::sleep(Duration::from_millis(500));
            tools = Tools::find();
        }
        let Some(tools) = &tools else { return };
        let news = match wish {
            Wish::Add(path) | Wish::Over(path) if media::is(&path, media::AUDIO) => {
                match media::probe(tools, &path.to_string_lossy()) {
                    Ok(i) if !i.audio.is_empty() && i.duration > 0. => {
                        News::Sound(path, i.duration)
                    }
                    Ok(_) => News::Failed(path, "No sound".into()),
                    Err(e) => News::Failed(path, e.to_string()),
                }
            }
            Wish::Add(path) => match model::clip(tools, &path) {
                Ok(c) => News::Clip(c.into()),
                Err(e) => News::Failed(path, e.to_string()),
            },
            Wish::Over(path) => match model::clip(tools, &path) {
                Ok(c) => News::Film(c.into()),
                Err(e) => News::Failed(path, e.to_string()),
            },
            Wish::Thumb(path, second, still) => match thumb(tools, &path, second, still) {
                Some(image) => News::Thumb((path, second), image),
                None => continue,
            },
            Wish::Wave(path) => {
                let wave = wave(tools, &path);
                News::Wave(path, wave)
            }
        };
        if to.send(news).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}
pub fn open(path: Option<PathBuf>) -> Result<()> {
    let title = tr("Video düzenleyici", "Video editor");
    // Two of them would overwrite each other's last project.
    let alone = common::only_one("cut", title)?;
    if alone.is_none() && path.is_none() {
        return Ok(());
    }
    let keep = alone.is_some();
    let dir = std::env::temp_dir().join(format!("reminote-cut-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let gone = dir.clone();
    ink::warm_up();
    let window = common::window(title, [1240., 780.])
        .with_min_inner_size([900., 560.])
        .with_drag_and_drop(true);
    let result = common::show(window, move |cc| {
        cc.egui_ctx.set_theme(Theme::Dark);
        let (wishes, asked) = channel();
        let (to, news) = channel();
        let ctx = cc.egui_ctx.clone();
        std::thread::spawn(move || worker(asked, to, ctx));
        let p: Project = match &path {
            None => common::load(FILE).unwrap_or_default(),
            Some(_) => Project::default(),
        };
        let mut editor = Editor {
            gate: Gate::default(),
            orders: common::orders(&cc.egui_ctx),
            speaker: Speaker::open().ok(),
            dir,
            settled: p.clone(),
            p,
            past: vec![],
            future: vec![],
            drawn: None,
            redraw: Instant::now(),
            file: None,
            keep,
            pick: None,
            head: 0.,
            playing: false,
            playback: None,
            until: 0.,
            texture: None,
            wishes,
            news,
            adding: 0,
            thumbs: HashMap::new(),
            waves: HashMap::new(),
            zoom: 40.,
            hold: None,
            exporting: None,
            export_open: false,
            exported: None,
            quality: 1,
            format: 0,
            height: 1080,
            message: None,
            read: None,
        };
        if let Some(path) = path {
            editor.add(vec![std::path::absolute(&path).unwrap_or(path)]);
        }
        editor
    });
    let _ = std::fs::remove_dir_all(gone);
    result
}
impl Editor {
    fn add(&mut self, files: Vec<PathBuf>) {
        for path in files {
            if media::is(&path, &["rmvideo"]) {
                self.load(&path);
                return;
            }
            self.adding += 1;
            let _ = self.wishes.send(Wish::Add(path));
        }
    }
    fn load(&mut self, path: &Path) {
        let read = || -> Result<Project> { Ok(serde_json::from_slice(&std::fs::read(path)?)?) };
        match read() {
            Ok(p) => {
                let lost = p
                    .clips
                    .iter()
                    .map(|c| &c.path)
                    .chain(p.items.iter().map(|i| &i.path))
                    .find(|f| !f.as_os_str().is_empty() && !f.exists());
                self.message = lost.map(|f| {
                    format!(
                        "{}: {}",
                        tr("Dosya yerinde yok", "File not found"),
                        f.display()
                    )
                });
                self.p = p;
                self.pick = None;
                self.head = 0.;
                self.file = Some(path.into());
            }
            Err(e) => self.message = Some(e.to_string()),
        }
    }
    fn save_as(&mut self) {
        let known = self.file.clone();
        let Some(path) = known.or_else(|| {
            common::ask_where(
                &media::videos_dir(),
                tr("Proje", "Project"),
                "Reminote",
                "rmvideo",
            )
        }) else {
            return;
        };
        let write =
            || -> Result<()> { Ok(std::fs::write(&path, serde_json::to_vec_pretty(&self.p)?)?) };
        self.message = Some(match write() {
            Ok(()) => format!(
                "✔ {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ),
            Err(e) => e.to_string(),
        });
        self.file = Some(path);
    }
    fn ask_files(&self, kinds: &[&[&str]]) -> Vec<PathBuf> {
        rfd::FileDialog::new()
            .add_filter(tr("Ortam dosyaları", "Media"), &kinds.concat())
            .set_directory(media::videos_dir())
            .pick_files()
            .unwrap_or_default()
    }
    fn undo(&mut self, back: bool) {
        let (from, to) = if back {
            (&mut self.past, &mut self.future)
        } else {
            (&mut self.future, &mut self.past)
        };
        if let Some(p) = from.pop() {
            to.push(std::mem::replace(&mut self.p, p.clone()));
            self.settled = p;
            self.pick = None;
        }
    }
    fn split(&mut self) {
        let t = self.head;
        if let Some(Pick::Item(i)) = self.pick
            && let Some(item) = self.p.items.get_mut(i)
        {
            if t > item.at + 0.1 && t < item.end() - 0.1 {
                let mut second = item.clone();
                let first = t - item.at;
                item.length = first;
                item.fade_out = 0.;
                second.at = t;
                second.from += first;
                second.length -= first;
                second.fade_in = 0.;
                self.p.items.insert(i + 1, second);
            }
        } else if self.p.split(t) {
            self.pick = None;
        }
    }
    fn delete(&mut self) {
        match self.pick.take() {
            Some(Pick::Clip(i)) if i < self.p.clips.len() => drop(self.p.clips.remove(i)),
            Some(Pick::Item(i)) if i < self.p.items.len() => drop(self.p.items.remove(i)),
            _ => {}
        }
    }
    fn duplicate(&mut self) {
        match self.pick {
            Some(Pick::Clip(i)) => {
                let c = self.p.clips[i].clone();
                self.p.clips.insert(i + 1, c);
                self.pick = Some(Pick::Clip(i + 1));
            }
            Some(Pick::Item(i)) => {
                let mut item = self.p.items[i].clone();
                item.at = item.end();
                self.p.items.push(item);
                self.pick = Some(Pick::Item(self.p.items.len() - 1));
            }
            None => {}
        }
    }
    fn write(&mut self) {
        let text = Text {
            text: tr("Yazın", "Your text").into(),
            ..Text::default()
        };
        let mut item = Item::new(Kind::Text(text), self.head, 4.);
        (item.fade_in, item.fade_out, item.y) = (0.3, 0.3, 0.82);
        self.p.items.push(item);
        self.pick = Some(Pick::Item(self.p.items.len() - 1));
    }
    fn seek(&mut self, to: f64) {
        self.head = to.clamp(0., self.p.length());
        self.drawn = None;
    }
    fn play(&mut self, on: bool) {
        if on && self.head >= self.p.length() - 0.05 {
            self.head = 0.;
        }
        self.playing = on;
        self.drawn = None;
    }
    fn hear(&mut self, ctx: &Context) {
        while let Ok(line) = self.orders.try_recv() {
            self.gate.hear(&line);
            if line == "front" {
                common::to_front(ctx);
            }
        }
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Clip(clip) => {
                    self.adding = self.adding.saturating_sub(1);
                    self.p.clips.push(*clip);
                    self.pick = Some(Pick::Clip(self.p.clips.len() - 1));
                }
                News::Film(clip) => {
                    self.adding = self.adding.saturating_sub(1);
                    let kind = if clip.still {
                        Kind::Picture
                    } else {
                        Kind::Film { sound: clip.sound }
                    };
                    self.p.items.push(Item {
                        path: clip.path,
                        full: clip.full,
                        ..Item::new(kind, self.head, clip.full)
                    });
                    self.pick = Some(Pick::Item(self.p.items.len() - 1));
                }
                News::Sound(path, full) => {
                    self.adding = self.adding.saturating_sub(1);
                    self.p.items.push(Item {
                        path,
                        full,
                        ..Item::new(Kind::Sound, self.head, full)
                    });
                    self.pick = Some(Pick::Item(self.p.items.len() - 1));
                }
                News::Thumb(key, image) => {
                    let t = ctx.load_texture("thumb", image, TextureOptions::LINEAR);
                    self.thumbs.insert(key, Some(t));
                }
                News::Wave(path, wave) => drop(self.waves.insert(path, wave)),
                News::Failed(path, e) => {
                    self.adding = self.adding.saturating_sub(1);
                    self.message = Some(format!(
                        "{}: {e}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ));
                }
            }
        }
        if let Some(x) = &mut self.exporting {
            let mut ended = None;
            while let Ok(news) = x.news.try_recv() {
                match news {
                    Ok(done) if done >= 2. => ended = Some(Ok(())),
                    Ok(done) => x.done = done,
                    Err(e) => ended = Some(Err(e)),
                }
            }
            match ended {
                Some(Ok(())) => {
                    self.exported = Some(x.to.clone());
                    self.exporting = None;
                }
                Some(Err(e)) => {
                    let _ = std::fs::remove_file(&x.to);
                    self.message = (!e.is_empty()).then_some(e);
                    self.exporting = None;
                }
                None => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
    }
    /// Keeps the picture in step with the project and the time.
    fn preview(&mut self, ctx: &Context) {
        let busy = self.hold.is_some() || ctx.input(|i| i.pointer.any_down());
        // What is being dragged is shown a few times a second.
        let stale = self.drawn.as_ref() != Some(&self.p);
        if stale && (!busy || self.redraw.elapsed().as_millis() > 350) {
            self.redraw = Instant::now();
            self.start(ctx);
        } else if stale {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        let Some(p) = &mut self.playback else { return };
        if let Some(frame) = p.tick(ctx) {
            match &mut self.texture {
                Some(t) => t.set(frame.image(), TextureOptions::LINEAR),
                None => {
                    self.texture =
                        Some(ctx.load_texture("preview", frame.image(), TextureOptions::LINEAR))
                }
            }
        }
        if self.playing {
            self.head = p.time().min(self.p.length());
            if p.over() || p.time() >= self.until {
                if self.until < self.p.length() - 0.05 {
                    self.head = self.until;
                    self.start(ctx);
                } else {
                    self.playing = false;
                }
            }
        }
    }
    fn start(&mut self, _: &Context) {
        self.playback = None;
        self.drawn = Some(self.p.clone());
        let length = self.p.length();
        self.head = self.head.min(length);
        let Some(tools) = self.gate.tools().filter(|_| length > 0.) else {
            self.texture = None;
            return;
        };
        // At the very end the last picture is shown.
        let from = if self.playing {
            self.head
        } else {
            self.head.min(length - 0.08).max(0.)
        };
        let most = if self.playing { 60. } else { 0. };
        let mut part = self.p.slice(from, most);
        self.until = if most > 0. && from + part.length() < length - 0.05 {
            from + part.length()
        } else {
            length
        };
        if !self.playing {
            // One picture needs no sound and no more than what is seen now.
            part.items.retain(|i| i.seen() && i.at <= 0.);
        }
        let [w, h] = self.p.size;
        let scale = (540. / w.min(h) as f32).min(1.);
        let size = [
            (w as f32 * scale) as u32 & !1,
            (h as f32 * scale) as u32 & !1,
        ];
        let recipe = match part.recipe(size, &self.dir) {
            Ok(r) => r,
            Err(e) => {
                self.message = Some(e.to_string());
                return;
            }
        };
        let arguments = |graph: &str, out: &str| {
            let mut a: Vec<std::ffi::OsString> = recipe.inputs.iter().map(Into::into).collect();
            a.extend(["-filter_complex", graph, "-map", out].map(Into::into));
            a
        };
        if self.speaker.as_ref().is_none_or(Speaker::broken) {
            self.speaker = Speaker::open().ok();
        }
        let source = Source {
            video: Some(Picture {
                arguments: arguments(&recipe.picture, "[v]"),
                size,
                fps: part.fps as f64,
            }),
            sound: self.playing.then(|| arguments(&recipe.sound, "[a]")),
        };
        match Playback::new(
            &tools,
            source,
            self.speaker.as_ref(),
            from,
            1.,
            self.playing,
        ) {
            Ok(p) => self.playback = Some(p),
            Err(e) => self.message = Some(e.to_string()),
        }
    }
    fn keys(&mut self, ctx: &Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let pressed = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        let (none, command) = (Modifiers::NONE, Modifiers::COMMAND);
        if pressed(command | Modifiers::SHIFT, Key::Z) || pressed(command, Key::Y) {
            self.undo(false);
        }
        if pressed(command, Key::Z) {
            self.undo(true);
        }
        if pressed(command, Key::S) {
            self.save_as();
        }
        if pressed(command, Key::D) {
            self.duplicate();
        }
        if pressed(none, Key::Space) {
            self.play(!self.playing);
        }
        if pressed(none, Key::S) {
            self.split();
        }
        if pressed(none, Key::Delete) || pressed(none, Key::Backspace) {
            self.delete();
        }
        let frame = 1. / self.p.fps as f64;
        for (key, to) in [
            (Key::ArrowLeft, self.head - frame),
            (Key::ArrowRight, self.head + frame),
            (Key::Home, 0.),
            (Key::End, f64::MAX),
        ] {
            if pressed(none, key) {
                self.playing = false;
                self.seek(to);
            }
        }
    }
    fn bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.set_min_height(34.);
            if ui.button(tr("➕ Ortam ekle", "➕ Add media")).clicked() {
                let files = self.ask_files(&[media::VIDEO, media::PICTURE, media::AUDIO]);
                self.add(files);
            }
            if ui.button(tr("🔤 Yazı", "🔤 Text")).clicked() {
                self.write();
            }
            if ui
                .button(tr("🖼 Üste koy", "🖼 Overlay"))
                .on_hover_text(tr(
                    "Ana videonun üstünde duran resim ya da video",
                    "A picture or film on top of the main one",
                ))
                .clicked()
            {
                for path in self.ask_files(&[media::VIDEO, media::PICTURE]) {
                    self.adding += 1;
                    let _ = self.wishes.send(Wish::Over(path));
                }
            }
            if ui.button(tr("🎵 Müzik", "🎵 Music")).clicked() {
                for path in self.ask_files(&[media::AUDIO, media::VIDEO]) {
                    self.adding += 1;
                    let _ = self.wishes.send(Wish::Add(path));
                }
            }
            ui.separator();
            if ui
                .add_enabled(!self.past.is_empty(), Button::new("↩"))
                .on_hover_text("Ctrl+Z")
                .clicked()
            {
                self.undo(true);
            }
            if ui
                .add_enabled(!self.future.is_empty(), Button::new("↪"))
                .on_hover_text("Ctrl+Y")
                .clicked()
            {
                self.undo(false);
            }
            ui.separator();
            let shapes = [
                ("16:9", [1920, 1080]),
                ("9:16", [1080, 1920]),
                ("1:1", [1080, 1080]),
                ("4:5", [1080, 1350]),
                ("4:3", [1440, 1080]),
                ("21:9", [2520, 1080]),
            ];
            let name = shapes
                .iter()
                .find(|s| s.1 == self.p.size)
                .map_or("?", |s| s.0);
            ComboBox::from_id_salt("shape")
                .width(64.)
                .selected_text(name)
                .show_ui(ui, |ui| {
                    for (name, size) in shapes {
                        ui.selectable_value(&mut self.p.size, size, name);
                    }
                });
            ComboBox::from_id_salt("fps")
                .width(74.)
                .selected_text(format!("{} fps", self.p.fps))
                .show_ui(ui, |ui| {
                    for fps in [24, 25, 30, 50, 60] {
                        ui.selectable_value(&mut self.p.fps, fps, format!("{fps} fps"));
                    }
                });
            if self.adding > 0 {
                ui.spinner();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ready = self.p.length() > 0.;
                if ui
                    .add_enabled(
                        ready,
                        Button::new(
                            RichText::new(tr("Dışa aktar", "Export")).color(Color32::WHITE),
                        )
                        .fill(common::BRAND),
                    )
                    .clicked()
                {
                    self.export_open = true;
                    self.exported = None;
                    self.playing = false;
                    self.drawn = None;
                }
                if ui
                    .button(tr("Kaydet", "Save"))
                    .on_hover_text("Ctrl+S")
                    .clicked()
                {
                    self.save_as();
                }
                if ui.button(tr("Proje aç", "Open project")).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Reminote", &["rmvideo"])
                        .pick_file()
                {
                    self.load(&path);
                }
                if ui.button(tr("Yeni", "New")).clicked() {
                    self.p = Project::default();
                    self.file = None;
                    self.pick = None;
                    self.seek(0.);
                }
            });
        });
    }
    fn stage(&mut self, ui: &mut Ui) {
        let (whole, res) =
            ui.allocate_exact_size(ui.available_size() - vec2(0., 40.), Sense::click());
        let [w, h] = self.p.size.map(|n| n as f32);
        let scale = (whole.width() / w).min(whole.height() / h);
        let r = Rect::from_center_size(whole.center(), vec2(w, h) * scale);
        let p = ui.painter_at(whole);
        p.rect_filled(r, 0., Color32::BLACK);
        if res.clicked() {
            self.pick = None;
        }
        if self.p.length() <= 0. {
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                tr(
                    "Video, resim ya da müzik dosyalarını buraya bırak",
                    "Drop films, pictures or music here",
                ),
                FontId::proportional(17.),
                Color32::from_gray(150),
            );
        } else if let Some(t) = &self.texture {
            p.image(
                t.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        // What lies over the line can be taken with the mouse.
        for i in (0..self.p.items.len()).rev() {
            let item = &self.p.items[i];
            let here = item.at <= self.head + 0.05 && self.head < item.end() + 0.05;
            if !item.seen() || !here || self.playing {
                continue;
            }
            let size = match &item.kind {
                Kind::Text(t) => {
                    let (_, [tw, th]) = ink::write(&ink::Writing {
                        text: &t.text,
                        family: &t.family,
                        bold: t.bold,
                        italic: t.italic,
                        size: t.size * r.height(),
                        side: t.side,
                    });
                    vec2(tw, th)
                }
                _ => {
                    let shape = self
                        .thumbs
                        .get(&(item.path.clone(), item.from as u32))
                        .and_then(|t| t.as_ref())
                        .map_or(16. / 9., |t| t.aspect_ratio());
                    vec2(1., 1. / shape) * item.width * r.width()
                }
            };
            let own = Rect::from_center_size(
                r.min + vec2(item.x, item.y) * r.size(),
                size.max(Vec2::splat(12.)),
            );
            let picked = self.pick == Some(Pick::Item(i));
            let res = ui.interact(
                own.expand(4.),
                ui.id().with(("over", i)),
                Sense::click_and_drag(),
            );
            if res.clicked() || res.drag_started() {
                self.pick = Some(Pick::Item(i));
            }
            if res.hovered() || picked {
                let color = if picked {
                    ACCENT
                } else {
                    Color32::from_white_alpha(120)
                };
                p.rect_stroke(
                    own.expand(4.),
                    2.,
                    Stroke::new(1.5_f32, color),
                    StrokeKind::Outside,
                );
            }
            let item = &mut self.p.items[i];
            if res.dragged() {
                let by = res.drag_delta() / r.size();
                item.x = (item.x + by.x).clamp(-0.2, 1.2);
                item.y = (item.y + by.y).clamp(-0.2, 1.2);
            }
            if picked {
                let corner = Rect::from_center_size(own.expand(4.).max, Vec2::splat(11.));
                let res = ui
                    .interact(corner.expand(5.), ui.id().with(("size", i)), Sense::drag())
                    .on_hover_cursor(CursorIcon::ResizeNwSe);
                p.rect_filled(corner, 3., ACCENT);
                if let (true, Some(at)) = (res.dragged(), res.interact_pointer_pos()) {
                    let was = (corner.center() - own.center()).length().max(8.);
                    let by = ((at - own.center()).length() / was).clamp(0.5, 2.);
                    match &mut item.kind {
                        Kind::Text(t) => t.size = (t.size * by).clamp(0.015, 0.8),
                        _ => item.width = (item.width * by).clamp(0.03, 2.),
                    }
                }
            }
        }
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() / 2. - 110.).max(0.));
            if ui.button("⏮").clicked() {
                self.playing = false;
                self.seek(0.);
            }
            let icon = if self.playing { "⏸" } else { "▶" };
            if ui
                .add(Button::new(RichText::new(icon).size(17.)).min_size(vec2(44., 30.)))
                .on_hover_text(tr("Boşluk", "Space"))
                .clicked()
            {
                self.play(!self.playing);
            }
            ui.label(
                RichText::new(format!(
                    "{}.{} / {}",
                    clock(self.head),
                    (self.head.fract() * 10.) as u8,
                    clock(self.p.length())
                ))
                .monospace(),
            );
        });
    }
    fn details(&mut self, ui: &mut Ui) {
        ui.spacing_mut().slider_width = 130.;
        match self.pick {
            Some(Pick::Clip(i)) if i < self.p.clips.len() => self.clip_details(ui, i),
            Some(Pick::Item(i)) if i < self.p.items.len() => self.item_details(ui, i),
            _ => {
                ui.strong(tr("Kısayollar", "Keys"));
                for (key, text) in [
                    (tr("Boşluk", "Space"), tr("Oynat", "Play")),
                    ("S", tr("İmleçten böl", "Split at the line")),
                    ("Delete", tr("Seçileni sil", "Delete the selection")),
                    ("Ctrl+D", tr("Çoğalt", "Duplicate")),
                    ("⬅ ➡", tr("Bir kare", "One picture")),
                    ("Ctrl+Z", tr("Geri al", "Undo")),
                ] {
                    ui.horizontal(|ui| {
                        ui.monospace(key);
                        ui.weak(text);
                    });
                }
                ui.add_space(8.);
                ui.weak(tr(
                    "Klipleri sürükleyerek sırala, kenarlarından tutarak kısalt.",
                    "Drag clips to order them, and their edges to shorten them.",
                ));
            }
        }
    }
    fn clip_details(&mut self, ui: &mut Ui, i: usize) {
        let c = &mut self.p.clips[i];
        ui.add(
            Label::new(
                RichText::new(c.path.file_name().unwrap_or_default().to_string_lossy()).strong(),
            )
            .truncate(),
        );
        ui.weak(clock(c.length()));
        ui.separator();
        Grid::new("clip").num_columns(2).show(ui, |ui| {
            if c.still {
                ui.label(tr("Süre", "Length"));
                ui.add(Slider::new(&mut c.to, 0.5..=30.).suffix(" s"));
                ui.end_row();
            } else {
                ui.label(tr("Hız", "Speed"));
                ui.add(
                    Slider::new(&mut c.speed, 0.25..=4.)
                        .logarithmic(true)
                        .suffix("×")
                        .max_decimals(2),
                );
                ui.end_row();
                if c.sound {
                    ui.label(tr("Ses", "Volume"));
                    percent(ui, &mut c.volume, 0.0..=2.);
                    ui.end_row();
                }
            }
            ui.label(tr("Sığdırma", "Fit"));
            let fits = [
                tr("Siyah kenar", "Black bars"),
                tr("Bulanık kenar", "Blurred bars"),
                tr("Doldur", "Fill"),
            ];
            choice(ui, "fit", &mut c.fit, &fits);
            ui.end_row();
            ui.label(tr("Döndür", "Turn"));
            ui.horizontal(|ui| {
                if ui.button("⟳ 90°").clicked() {
                    c.turn = (c.turn + 90) % 360;
                }
                ui.toggle_value(&mut c.mirror, "↔")
                    .on_hover_text(tr("Aynala", "Mirror"));
            });
            ui.end_row();
            ui.label(tr("Görünüm", "Look"));
            let looks = [
                tr("Olduğu gibi", "As it is"),
                tr("Siyah beyaz", "Black and white"),
                tr("Sıcak", "Warm"),
                tr("Soğuk", "Cool"),
                tr("Eski", "Vintage"),
                tr("Canlı", "Vivid"),
            ];
            debug_assert_eq!(looks.len(), LOOKS.len());
            choice(ui, "look", &mut c.look, &looks);
            ui.end_row();
            for (name, value, range) in [
                (tr("Parlaklık", "Brightness"), &mut c.bright, -0.5..=0.5),
                (tr("Karşıtlık", "Contrast"), &mut c.contrast, 0.5..=1.8),
                (tr("Doygunluk", "Saturation"), &mut c.colour, 0.0..=2.5),
            ] {
                ui.label(name);
                ui.add(Slider::new(value, range).max_decimals(2));
                ui.end_row();
            }
            if i > 0 {
                ui.label(tr("Geçiş", "Transition"));
                let mut on = c.blend > 0.;
                if ui
                    .checkbox(&mut on, tr("önceki klipten", "from the last clip"))
                    .changed()
                {
                    c.blend = if on { 0.8 } else { 0. };
                }
                ui.end_row();
                if c.blend > 0. {
                    ui.label("");
                    let kinds = [
                        tr("Erime", "Fade"),
                        tr("Siyahtan", "Through black"),
                        tr("Dağılma", "Dissolve"),
                        tr("Silme", "Wipe"),
                        tr("Kayma", "Slide"),
                        tr("Yukarı", "Upwards"),
                        tr("Daire", "Circle"),
                        tr("Piksel", "Pixels"),
                    ];
                    debug_assert_eq!(kinds.len(), BLENDS.len());
                    choice(ui, "blend", &mut c.blend_kind, &kinds);
                    ui.end_row();
                    ui.label("");
                    ui.add(
                        Slider::new(&mut c.blend, 0.1..=3.)
                            .suffix(" s")
                            .max_decimals(1),
                    );
                    ui.end_row();
                }
            }
        });
        self.buttons(ui);
    }
    fn item_details(&mut self, ui: &mut Ui, i: usize) {
        let item = &mut self.p.items[i];
        let (seen, most) = (item.seen(), item.most());
        if let Kind::Text(t) = &mut item.kind {
            ui.add(
                TextEdit::multiline(&mut t.text)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ink::font(ui, &mut t.family);
            ui.horizontal(|ui| {
                ui.toggle_value(&mut t.bold, RichText::new("B").strong());
                ui.toggle_value(&mut t.italic, RichText::new("I").italics());
                for (side, icon) in [
                    (Side::Left, tr("Sol", "Left")),
                    (Side::Middle, tr("Orta", "Middle")),
                    (Side::Right, tr("Sağ", "Right")),
                ] {
                    ui.selectable_value(&mut t.side, side, icon);
                }
            });
            Grid::new("text").num_columns(2).show(ui, |ui| {
                ui.label(tr("Boyut", "Size"));
                ui.add(
                    Slider::new(&mut t.size, 0.02..=0.5)
                        .logarithmic(true)
                        .show_value(false),
                );
                ui.end_row();
                ui.label(tr("Renk", "Colour"));
                ink::color_button(ui, &mut t.color);
                ui.end_row();
                ui.label(tr("Kenar", "Outline"));
                ui.horizontal(|ui| {
                    ink::color_button(ui, &mut t.edge);
                    ui.spacing_mut().slider_width = 90.;
                    ui.add(Slider::new(&mut t.edge_width, 0.0..=0.25).show_value(false));
                });
                ui.end_row();
                ui.label(tr("Zemin", "Ground"));
                ink::color_button(ui, &mut t.back);
                ui.end_row();
            });
        } else {
            ui.add(
                Label::new(
                    RichText::new(item.path.file_name().unwrap_or_default().to_string_lossy())
                        .strong(),
                )
                .truncate(),
            );
        }
        ui.separator();
        Grid::new("item").num_columns(2).show(ui, |ui| {
            ui.label(tr("Süre", "Length"));
            ui.add(
                DragValue::new(&mut item.length)
                    .range(0.2..=most.min(3600.))
                    .speed(0.05)
                    .suffix(" s")
                    .max_decimals(2),
            );
            ui.end_row();
            if matches!(item.kind, Kind::Sound | Kind::Film { sound: true }) {
                ui.label(tr("Ses", "Volume"));
                percent(ui, &mut item.volume, 0.0..=2.);
                ui.end_row();
            }
            if seen {
                if !matches!(item.kind, Kind::Text(_)) {
                    ui.label(tr("Genişlik", "Width"));
                    ui.add(Slider::new(&mut item.width, 0.05..=1.5).show_value(false));
                    ui.end_row();
                }
                ui.label(tr("Opaklık", "Opacity"));
                ui.add(Slider::new(&mut item.opacity, 0.05..=1.).show_value(false));
                ui.end_row();
            }
            let most = item.length / 2.;
            for (name, v) in [
                (tr("Açılış", "Fade in"), &mut item.fade_in),
                (tr("Kapanış", "Fade out"), &mut item.fade_out),
            ] {
                ui.label(name);
                ui.add(
                    Slider::new(v, 0.0..=most.min(5.))
                        .suffix(" s")
                        .max_decimals(1),
                );
                ui.end_row();
            }
        });
        self.buttons(ui);
    }
    fn buttons(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(tr("✂ Böl", "✂ Split")).clicked() {
                self.split();
            }
            if ui.button(tr("Çoğalt", "Duplicate")).clicked() {
                self.duplicate();
            }
            if ui.button(tr("🗑 Sil", "🗑 Delete")).clicked() {
                self.delete();
            }
        });
    }
    fn export(&mut self, ctx: &Context) -> Result<()> {
        let tools = self.gate.tools().ok_or("FFmpeg")?;
        let (ext, name) = [("mp4", "MP4"), ("gif", "GIF"), ("mp3", "MP3")][self.format];
        let Some(to) = common::ask_where(&media::videos_dir(), tr("Videom", "My film"), name, ext)
        else {
            return Ok(());
        };
        // A file that is being read cannot be written.
        if self
            .p
            .clips
            .iter()
            .map(|c| &c.path)
            .chain(self.p.items.iter().map(|i| &i.path))
            .any(|p| *p == to)
        {
            return Err(tr(
                "Bu dosya projede kullanılıyor, başka bir ad seç.",
                "The project uses this file, choose another name.",
            )
            .into());
        }
        let [w, h] = self.p.size;
        let scale = self.height as f32 / w.min(h) as f32;
        let size = [w, h].map(|n| (n as f32 * scale).round() as u32);
        let recipe = self.p.recipe(size, &self.dir)?;
        let length = self.p.length();
        let mut c = tools.run();
        c.args(["-loglevel", "error", "-nostats", "-progress", "pipe:1"])
            .args(&recipe.inputs);
        let level = ["26", "21", "17"][self.quality];
        match self.format {
            0 => c
                .args(["-filter_complex", &format!("{};{}", recipe.picture, recipe.sound), "-map", "[v]", "-map", "[a]"])
                .args(["-c:v", "libx264", "-preset", "medium", "-crf", level, "-pix_fmt", "yuv420p"])
                .args(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"]),
            1 => c.args([
                "-filter_complex",
                &format!("{};[v]fps=15,split[x][y];[x]palettegen=stats_mode=diff[z];[y][z]paletteuse=dither=bayer[g]", recipe.picture),
                "-map", "[g]", "-loop", "0",
            ]),
            _ => c.args(["-filter_complex", &recipe.sound, "-map", "[a]", "-b:a", "256k"]),
        };
        let mut child = c
            .args(["-t", &num(length)])
            .arg(&to)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (out, mut err) = (
            child.stdout.take().ok_or("No pipe")?,
            child.stderr.take().ok_or("No pipe")?,
        );
        let child = Arc::new(Mutex::new(Some(child)));
        let (tell, news) = channel();
        let (own, ctx) = (child.clone(), ctx.clone());
        let said = std::thread::spawn(move || {
            let mut said = String::new();
            let _ = std::io::Read::read_to_string(&mut err, &mut said);
            said
        });
        std::thread::spawn(move || {
            for line in BufReader::new(out)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if let Some(us) = line
                    .strip_prefix("out_time_us=")
                    .and_then(|v| v.parse::<f64>().ok())
                {
                    let _ = tell.send(Ok((us / 1e6 / length).clamp(0., 1.) as f32));
                    ctx.request_repaint();
                }
            }
            let said = said.join().unwrap_or_default();
            // Cancelling takes the process away.
            let child = own.lock().ok().and_then(|mut c| c.take());
            let _ = tell.send(match child.map(|mut c| c.wait()) {
                Some(Ok(s)) if s.success() => Ok(2.),
                Some(_) => Err(said.lines().last().unwrap_or("FFmpeg").into()),
                None => Err(String::new()),
            });
            ctx.request_repaint();
        });
        self.exporting = Some(Export {
            child,
            news,
            done: 0.,
            to,
        });
        Ok(())
    }
    fn export_window(&mut self, ctx: &Context) {
        let mut open = self.export_open;
        Window::new(tr("Dışa aktar", "Export"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(340.);
                if let Some(x) = &self.exporting {
                    ui.add(ProgressBar::new(x.done).show_percentage());
                    if ui.button(tr("Vazgeç", "Cancel")).clicked()
                        && let Ok(mut c) = x.child.lock()
                        && let Some(mut c) = c.take()
                    {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                    return;
                }
                if let Some(path) = self.exported.clone() {
                    ui.label(format!(
                        "✔ {}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ));
                    ui.horizontal(|ui| {
                        let mut done = Ok(());
                        if ui.button(tr("İzle", "Play")).clicked() {
                            done = common::open_with("player", &path);
                        }
                        if ui.button(tr("Klasörde göster", "Show in folder")).clicked() {
                            done = common::reveal(&path);
                        }
                        if let Err(e) = done {
                            self.message = Some(e.to_string());
                        }
                    });
                    return;
                }
                Grid::new("export").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Biçim", "Format"));
                    ui.horizontal(|ui| {
                        for (i, name) in ["MP4", "GIF", tr("MP3 (yalnız ses)", "MP3 (sound only)")]
                            .into_iter()
                            .enumerate()
                        {
                            ui.selectable_value(&mut self.format, i, name);
                        }
                    });
                    ui.end_row();
                    if self.format < 2 {
                        ui.label(tr("Boyut", "Size"));
                        ui.horizontal(|ui| {
                            let all: &[u32] = if self.format == 1 {
                                &[240, 360, 480]
                            } else {
                                &[480, 720, 1080, 1440, 2160]
                            };
                            if !all.contains(&self.height) {
                                self.height = all[all.len() / 2];
                            }
                            for h in all {
                                ui.selectable_value(
                                    &mut self.height,
                                    *h,
                                    if *h == 2160 {
                                        "4K".into()
                                    } else {
                                        format!("{h}p")
                                    },
                                );
                            }
                        });
                        ui.end_row();
                    }
                    if self.format == 0 {
                        ui.label(tr("Kalite", "Quality"));
                        ui.horizontal(|ui| {
                            for (i, name) in [
                                tr("Küçük dosya", "Small file"),
                                tr("İyi", "Good"),
                                tr("En iyi", "Best"),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                ui.selectable_value(&mut self.quality, i, name);
                            }
                        });
                        ui.end_row();
                    }
                });
                if ui
                    .add(
                        Button::new(RichText::new(tr("Kaydet…", "Save…")).color(Color32::WHITE))
                            .fill(common::BRAND),
                    )
                    .clicked()
                    && let Err(e) = self.export(ctx)
                {
                    self.message = Some(e.to_string());
                }
            });
        self.export_open = open || self.exporting.is_some();
    }
}
fn percent(ui: &mut Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.add(
        Slider::new(v, range)
            .custom_formatter(|v, _| format!("{:.0}%", v * 100.))
            .custom_parser(|s| Some(s.trim_end_matches('%').trim().parse::<f64>().ok()? / 100.)),
    );
}
fn choice(ui: &mut Ui, id: &str, value: &mut usize, names: &[&str]) {
    ComboBox::from_id_salt(id)
        .width(130.)
        .selected_text(names[(*value).min(names.len() - 1)])
        .show_ui(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                ui.selectable_value(value, i, *name);
            }
        });
}
impl eframe::App for Editor {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.playback = None;
        if let Some(x) = &self.exporting
            && let Ok(mut c) = x.child.lock()
            && let Some(mut c) = c.take()
        {
            let _ = c.kill();
            let _ = c.wait();
            let _ = std::fs::remove_file(&x.to);
        }
        if self.keep
            && let Err(e) = common::save(FILE, &self.p)
        {
            eprintln!("{FILE}: {e}");
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.hear(ctx);
        if self.gate.tools().is_none() {
            CentralPanel::default().show(ctx, |ui| self.gate.ask(ui));
            return;
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        self.add(dropped);
        self.keys(ctx);
        let side = |m| Frame::side_top_panel(&ctx.style()).inner_margin(m);
        TopBottomPanel::top("bar").frame(side(8.)).show(ctx, |ui| {
            self.bar(ui);
            if let Some(m) = self.message.clone() {
                let since = *self.read.get_or_insert_with(Instant::now);
                if m.starts_with('✔') && since.elapsed().as_secs() >= 4 {
                    self.message = None;
                }
                ctx.request_repaint_after(Duration::from_secs(1));
                ui.horizontal(|ui| {
                    if ui.small_button("✖").clicked() {
                        self.message = None;
                    }
                    ui.label(m);
                });
            } else {
                self.read = None;
            }
        });
        TopBottomPanel::bottom("timeline")
            .resizable(true)
            .default_height(240.)
            .min_height(140.)
            .frame(side(8.))
            .show(ctx, |ui| self.timeline(ui));
        SidePanel::right("details")
            .exact_width(290.)
            .resizable(false)
            .frame(side(12.))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.details(ui))
            });
        CentralPanel::default().show(ctx, |ui| self.stage(ui));
        if self.export_open {
            self.export_window(ctx);
        }
        // A change counts for undo once the mouse lets go.
        if self.p != self.settled
            && self.hold.is_none()
            && !ctx.input(|i| i.pointer.any_down())
            && !ctx.wants_keyboard_input()
        {
            self.past
                .push(std::mem::replace(&mut self.settled, self.p.clone()));
            self.future.clear();
            if self.past.len() > 100 {
                self.past.remove(0);
            }
        }
        self.preview(ctx);
    }
}
