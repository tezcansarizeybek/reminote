//! Player for everything FFmpeg can read: films, music and addresses of streams.
use crate::{
    common::{self, Result, tr},
    media::{
        self, Gate, Info, Tools, clock,
        playback::{Picture, Playback, Source},
        sound::Speaker,
    },
};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

const FILE: &str = "player.json";
const SPEEDS: [f64; 8] = [0.25, 0.5, 0.75, 1., 1.25, 1.5, 2., 4.];

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    volume: f32,
    /// Where films were left, the latest last.
    places: Vec<(String, f64)>,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            volume: 0.8,
            places: vec![],
        }
    }
}
impl Saved {
    fn place(&self, source: &str) -> Option<f64> {
        Some(self.places.iter().find(|p| p.0 == source)?.1)
    }
    fn leave(&mut self, source: &str, at: f64, duration: f64) {
        self.places.retain(|p| p.0 != source);
        // Short clips, beginnings and ends are not worth coming back to.
        if duration > 300. && at > 30. && at < duration * 0.96 {
            self.places.push((source.into(), at));
        }
        let extra = self.places.len().saturating_sub(200);
        self.places.drain(..extra);
    }
}

// Subtitles

#[derive(Debug, PartialEq, Clone)]
struct Line {
    from: f64,
    to: f64,
    text: String,
}
fn stamp(text: &str) -> Option<f64> {
    text.trim().split(':').try_fold(0., |sum, part| {
        Some(sum * 60. + part.replace(',', ".").trim().parse::<f64>().ok()?)
    })
}
/// Reads SubRip and WebVTT.
fn subtitles(text: &str) -> Vec<Line> {
    let mut lines: Vec<Line> = vec![];
    for block in text
        .replace("\r\n", "\n")
        .trim_start_matches('\u{feff}')
        .split("\n\n")
    {
        let mut rows = block.lines();
        let Some((from, to)) = rows.find_map(|r| {
            let (from, to) = r.split_once("-->")?;
            Some((stamp(from)?, stamp(to.split_whitespace().next()?)?))
        }) else {
            continue;
        };
        let text = rows
            .map(plain)
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_owned();
        if !text.is_empty() {
            lines.push(Line { from, to, text });
        }
    }
    lines.sort_by(|a, b| a.from.total_cmp(&b.from));
    lines
}
/// Without <i> and {\an8}.
fn plain(row: &str) -> String {
    let (mut out, mut inside) = (String::new(), None);
    for (i, c) in row.char_indices() {
        match (inside, c) {
            (None, '<') if row[i..].contains('>') => inside = Some('>'),
            (None, '{') if row[i..].starts_with("{\\") => inside = Some('}'),
            (None, c) => out.push(c),
            (Some(end), c) if c == end => inside = None,
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}
/// Old Turkish subtitles are not in UTF-8.
fn decode(bytes: &[u8]) -> String {
    let (encoding, _) = encoding_rs::Encoding::for_bom(bytes).unwrap_or((encoding_rs::UTF_8, 0));
    match std::str::from_utf8(bytes) {
        Ok(text) => text.into(),
        Err(_) if encoding != encoding_rs::UTF_8 => encoding.decode(bytes).0.into(),
        Err(_) => encoding_rs::WINDOWS_1254.decode(bytes).0.into(),
    }
}
#[derive(Clone, PartialEq)]
enum Subtitle {
    Off,
    Track(usize),
    File(PathBuf),
}
fn read_subtitles(tools: &Tools, film: &str, which: &Subtitle) -> Result<Vec<Line>> {
    let (source, map) = match which {
        Subtitle::Off => return Ok(vec![]),
        Subtitle::Track(n) => (film.to_owned(), format!("0:s:{n}")),
        Subtitle::File(path) => {
            if media::is(path, &["srt", "vtt"]) {
                return Ok(subtitles(&decode(&std::fs::read(path)?)));
            }
            (path.to_string_lossy().into(), "0:s:0".into())
        }
    };
    let out = tools
        .run()
        .args([
            "-loglevel",
            "error",
            "-i",
            &source,
            "-map",
            &map,
            "-f",
            "srt",
            "pipe:1",
        ])
        .stderr(Stdio::piped())
        .output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr)
            .trim()
            .to_owned()
            .into());
    }
    Ok(subtitles(&String::from_utf8_lossy(&out.stdout)))
}
/// A subtitle file with the film's name next to it.
fn beside(film: &Path) -> Option<PathBuf> {
    let stem = film.file_stem()?.to_str()?.to_lowercase();
    let mut all: Vec<_> = std::fs::read_dir(film.parent()?)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| media::is(p, &["srt", "vtt", "ass", "ssa"]))
        .filter(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.to_lowercase().starts_with(&stem))
        })
        .collect();
    let own = if common::turkish() { ".tr" } else { ".en" };
    all.sort_by_key(|p| (!p.to_string_lossy().to_lowercase().contains(own), p.clone()));
    all.into_iter().next()
}

/// Bölüm 2 comes before Bölüm 10.
fn natural(name: &str) -> Vec<(u64, String)> {
    let mut parts = vec![(0u64, String::new())];
    let mut number = false;
    for c in name.to_lowercase().chars() {
        if let Some(d) = c.to_digit(10) {
            if !number {
                parts.push((0, String::new()));
            }
            number = true;
            if let Some(last) = parts.last_mut() {
                last.0 = last.0.saturating_mul(10).saturating_add(d as u64);
            }
        } else {
            number = false;
            if let Some(last) = parts.last_mut() {
                last.1.push(c);
            }
        }
    }
    parts
}
/// The file with its neighbours of the same kind, and its place among them.
fn neighbours(path: &Path) -> (Vec<PathBuf>, usize) {
    let kinds = if media::is(path, media::AUDIO) {
        media::AUDIO
    } else {
        media::VIDEO
    };
    let mut all: Vec<PathBuf> = path
        .parent()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| media::is(p, kinds) && p.is_file())
        .collect();
    all.sort_by_cached_key(|p| natural(&p.file_name().unwrap_or_default().to_string_lossy()));
    match all.iter().position(|p| p == path) {
        Some(i) => (all, i),
        None => (vec![path.into()], 0),
    }
}
fn tempo(speed: f64) -> String {
    let mut left = speed;
    let mut chain = vec![];
    while left < 0.5 {
        chain.push("atempo=0.5".to_owned());
        left /= 0.5;
    }
    chain.push(format!("atempo={}", media::num(left)));
    chain.join(",")
}
/// Something to play, from the moment its content is known.
struct Film {
    source: String,
    name: String,
    info: Info,
    cover: Option<ColorImage>,
}
fn look(tools: &Tools, source: &str) -> Result<Film> {
    let info = media::probe(tools, source)?;
    let cover = info.cover.then(|| {
        let out = tools
            .run()
            .args([
                "-loglevel",
                "error",
                "-i",
                source,
                "-map",
                "0:v:0",
                "-frames:v",
                "1",
            ])
            .args([
                "-vf",
                "scale=600:600:force_original_aspect_ratio=decrease",
                "-c:v",
                "png",
            ])
            .args(["-f", "image2pipe", "pipe:1"])
            .output()
            .ok()?;
        let p = image::load_from_memory(&out.stdout).ok()?.into_rgba8();
        let size = [p.width() as usize, p.height() as usize];
        Some(ColorImage::from_rgba_unmultiplied(size, &p))
    });
    let name = match &info.title {
        Some(title) if !info.video && !title.trim().is_empty() => title.clone(),
        _ => Path::new(source)
            .file_name()
            .map_or(source.into(), |n| n.to_string_lossy().into()),
    };
    Ok(Film {
        source: source.into(),
        name,
        info,
        cover: cover.flatten(),
    })
}

// The window

#[derive(Clone, Copy, PartialEq)]
enum Repeat {
    Off,
    One,
    All,
}
struct Player {
    gate: Gate,
    orders: Receiver<String>,
    speaker: Option<Speaker>,
    saved: Saved,
    wanted: Option<String>,
    list: Vec<PathBuf>,
    at: usize,
    loading: Option<Receiver<std::result::Result<Film, String>>>,
    film: Option<Film>,
    playback: Option<Playback>,
    texture: Option<TextureHandle>,
    playing: bool,
    muted: bool,
    speed: f64,
    track: usize,
    subtitle: Subtitle,
    lines: Vec<Line>,
    reading: Option<Receiver<std::result::Result<Vec<Line>, String>>>,
    /// Seconds the subtitles come later.
    delay: f64,
    /// 0 fits, 1 fills the window, then fixed shapes.
    shape: usize,
    repeat: Repeat,
    part: (Option<f64>, Option<f64>),
    /// Where the bar is being dragged to, and when that was last shown.
    seeking: Option<(f64, Instant)>,
    full: bool,
    moved: Instant,
    message: Option<(String, Instant)>,
    told: Receiver<String>,
    tell: std::sync::mpsc::Sender<String>,
    error: Option<String>,
    address: Option<String>,
    show_list: bool,
    awake: bool,
}
pub fn open(path: Option<PathBuf>) -> Result<()> {
    let window = common::window(tr("Oynatıcı", "Player"), [1000., 620.])
        .with_min_inner_size([480., 320.])
        .with_drag_and_drop(true);
    common::show(window, move |cc| {
        cc.egui_ctx.set_theme(Theme::Dark);
        let (tell, told) = channel();
        let mut player = Player {
            gate: Gate::default(),
            orders: common::orders(&cc.egui_ctx),
            speaker: Speaker::open().map_err(|e| eprintln!("sound: {e}")).ok(),
            saved: common::load(FILE).unwrap_or_default(),
            wanted: None,
            list: vec![],
            at: 0,
            loading: None,
            film: None,
            playback: None,
            texture: None,
            playing: true,
            muted: false,
            speed: 1.,
            track: 0,
            subtitle: Subtitle::Off,
            lines: vec![],
            reading: None,
            delay: 0.,
            shape: 0,
            repeat: Repeat::Off,
            part: (None, None),
            seeking: None,
            full: false,
            moved: Instant::now(),
            message: None,
            told,
            tell,
            error: None,
            address: None,
            show_list: false,
            awake: false,
        };
        if let Some(path) = path {
            player.open(path);
        }
        player
    })
}
impl Player {
    fn open(&mut self, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        (self.list, self.at) = neighbours(&path);
        self.wanted = Some(path.to_string_lossy().into());
    }
    fn open_all(&mut self, mut files: Vec<PathBuf>) {
        if let [one] = &files[..] {
            let one = one.clone();
            if media::is(&one, &["srt", "vtt", "ass", "ssa"]) {
                if self.film.is_some() {
                    self.choose(Subtitle::File(one));
                }
            } else {
                self.open(one);
            }
        } else if !files.is_empty() {
            files.sort_by_cached_key(|p| natural(&p.to_string_lossy()));
            self.wanted = Some(files[0].to_string_lossy().into());
            self.list = files;
            self.at = 0;
        }
    }
    fn go(&mut self, by: isize) {
        if self.list.is_empty() {
            return;
        }
        let n = self.list.len() as isize;
        self.at = (self.at as isize + by).rem_euclid(n) as usize;
        self.wanted = Some(self.list[self.at].to_string_lossy().into());
    }
    fn say(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), Instant::now()));
    }
    fn time(&self) -> f64 {
        self.seeking
            .map(|s| s.0)
            .or(self.playback.as_ref().map(|p| p.time()))
            .unwrap_or(0.)
    }
    /// Keeps the place of what is open.
    fn leave(&mut self) {
        let at = self.time();
        if let Some(f) = &self.film {
            self.saved.leave(&f.source, at, f.info.duration);
        }
        if let Err(e) = common::save(FILE, &self.saved) {
            eprintln!("{FILE}: {e}");
        }
    }
    /// Starts to decode from a moment of the film.
    fn start(&mut self, ctx: &Context, at: f64) {
        let Some((tools, film)) = self.gate.tools().zip(self.film.as_ref()) else {
            return;
        };
        let info = &film.info;
        let at = if info.duration > 0. {
            at.clamp(0., (info.duration - 0.1).max(0.))
        } else {
            at.max(0.)
        };
        let input = |list: &mut Vec<std::ffi::OsString>| {
            if at > 0. {
                list.extend(["-ss".into(), media::num(at).into()]);
            }
            list.extend(["-i".into(), film.source.clone().into()]);
        };
        let video = info.video.then(|| {
            // No larger than the screen, and no more pictures than it shows.
            let screen = ctx
                .input(|i| i.viewport().monitor_size)
                .filter(|s| s.x > 100.)
                .unwrap_or(vec2(1920., 1080.))
                * ctx.pixels_per_point();
            let (w, h) = (info.width.max(2) as f32, info.height.max(2) as f32);
            let scale = (screen.x / w).min(screen.y / h).min(1.);
            let size = [(w * scale).round() as u32, (h * scale).round() as u32];
            let fps = info.fps.min(60. / self.speed).max(1.);
            let mut arguments = vec![];
            input(&mut arguments);
            arguments.extend(
                [
                    "-map",
                    "0:V:0",
                    "-vf",
                    &format!(
                        "scale={}:{},setsar=1,fps={fps}:start_time=0",
                        size[0], size[1]
                    ),
                ]
                .map(Into::into),
            );
            Picture {
                arguments,
                size,
                fps,
            }
        });
        let sound = (!info.audio.is_empty()).then(|| {
            let mut arguments = vec![];
            input(&mut arguments);
            let filter = format!("aresample=async=1:first_pts=0,{}", tempo(self.speed));
            arguments
                .extend(["-map", &format!("0:a:{}", self.track), "-af", &filter].map(Into::into));
            arguments
        });
        if self.speaker.as_ref().is_none_or(Speaker::broken) {
            self.speaker = Speaker::open().ok();
        }
        // The old processes go first.
        self.playback = None;
        let playing = self.playing && self.seeking.is_none();
        match Playback::new(
            &tools,
            Source { video, sound },
            self.speaker.as_ref(),
            at,
            self.speed,
            playing,
        ) {
            Ok(p) => {
                p.set_volume(self.loudness());
                self.playback = Some(p);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    fn loudness(&self) -> f32 {
        if self.muted {
            0.
        } else {
            // The ear does not hear evenly.
            self.saved.volume.powi(2)
        }
    }
    fn set_volume(&mut self, v: f32) {
        self.saved.volume = v.clamp(0., 1.5);
        self.muted = false;
        self.apply_volume();
        self.say(format!("🔊 {:.0}%", self.saved.volume * 100.));
    }
    fn apply_volume(&self) {
        if let Some(p) = &self.playback {
            p.set_volume(self.loudness());
        }
    }
    fn set_speed(&mut self, ctx: &Context, speed: f64) {
        let at = self.time();
        self.speed = speed;
        self.start(ctx, at);
        self.say(format!("{speed}×"));
    }
    fn jump(&mut self, ctx: &Context, by: f64) {
        let at = (self.time() + by).max(0.);
        self.start(ctx, at);
        if let Some(f) = &self.film {
            self.say(format!(
                "{} / {}",
                clock(at.min(f.info.duration)),
                clock(f.info.duration)
            ));
        }
    }
    fn toggle(&mut self, ctx: &Context) {
        self.playing = !self.playing;
        if self.playback.as_ref().is_none_or(Playback::over) && self.playing {
            self.start(ctx, 0.);
        } else if let Some(p) = &mut self.playback {
            p.playing = self.playing;
        }
    }
    fn choose(&mut self, which: Subtitle) {
        self.subtitle = which.clone();
        self.lines.clear();
        self.reading = None;
        if which == Subtitle::Off {
            return;
        }
        let Some((tools, film)) = self.gate.tools().zip(self.film.as_ref()) else {
            return;
        };
        let (to, lines) = channel();
        let film = film.source.clone();
        std::thread::spawn(move || {
            let _ = to.send(read_subtitles(&tools, &film, &which).map_err(|e| e.to_string()));
        });
        self.reading = Some(lines);
    }
    fn snapshot(&mut self) {
        let Some((tools, film)) = self
            .gate
            .tools()
            .zip(self.film.as_ref().filter(|f| f.info.video))
        else {
            return;
        };
        let dir = dirs::picture_dir().unwrap_or_else(media::videos_dir);
        let _ = std::fs::create_dir_all(&dir);
        let at = self.time();
        let name = Path::new(&film.name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let to = media::free(
            &dir,
            &format!("{name} {}", clock(at).replace(':', ".")),
            "png",
        );
        let (source, tell) = (film.source.clone(), self.tell.clone());
        std::thread::spawn(move || {
            let done = tools
                .run()
                .args([
                    "-loglevel",
                    "error",
                    "-ss",
                    &media::num(at),
                    "-i",
                    &source,
                    "-map",
                    "0:V:0",
                    "-frames:v",
                    "1",
                ])
                .arg(&to)
                .status()
                .is_ok_and(|s| s.success());
            let _ = tell.send(if done {
                format!(
                    "📷 {}",
                    to.file_name().unwrap_or_default().to_string_lossy()
                )
            } else {
                tr("Görüntü kaydedilemedi", "The picture was not saved").into()
            });
        });
    }
    fn set_full(&mut self, ctx: &Context, on: bool) {
        self.full = on;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
    }
    fn watch(&mut self, ctx: &Context) {
        while let Ok(line) = self.orders.try_recv() {
            self.gate.hear(&line);
        }
        while let Ok(text) = self.told.try_recv() {
            self.say(text);
        }
        if let Some(tools) = self.gate.tools()
            && let Some(source) = self.wanted.take()
        {
            self.leave();
            self.playback = None;
            self.film = None;
            self.texture = None;
            self.error = None;
            let (to, film) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = to.send(look(&tools, &source).map_err(|e| e.to_string()));
                ctx.request_repaint();
            });
            self.loading = Some(film);
        }
        if let Some(Ok(result)) = self.loading.as_ref().map(|l| l.try_recv()) {
            self.loading = None;
            match result {
                Ok(mut film) => {
                    let place = self.saved.place(&film.source);
                    self.texture = film
                        .cover
                        .take()
                        .map(|c| ctx.load_texture("cover", c, TextureOptions::LINEAR));
                    let subtitle = beside(Path::new(&film.source))
                        .filter(|_| film.info.video)
                        .map_or(Subtitle::Off, Subtitle::File);
                    self.film = Some(film);
                    self.track = 0;
                    self.delay = 0.;
                    self.part = (None, None);
                    self.playing = true;
                    self.choose(subtitle);
                    self.start(ctx, place.unwrap_or(0.));
                    if let Some(at) = place {
                        self.say(format!(
                            "{} {}",
                            tr("Kaldığın yerden:", "Continuing at"),
                            clock(at)
                        ));
                    }
                }
                Err(e) => self.error = Some(e),
            }
        }
        if let Some(Ok(result)) = self.reading.as_ref().map(|r| r.try_recv()) {
            self.reading = None;
            match result {
                Ok(lines) => self.lines = lines,
                Err(e) => {
                    self.subtitle = Subtitle::Off;
                    self.say(format!("{}: {e}", tr("Altyazı okunamadı", "No subtitles")));
                }
            }
        } else if self.reading.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if self.speaker.as_ref().is_some_and(Speaker::broken) && self.playback.is_some() {
            let at = self.time();
            self.start(ctx, at);
        }
        if let Some(p) = &mut self.playback {
            if let Some(f) = p.tick(ctx) {
                self.show(ctx, f.image());
            }
            if self.playing && self.seeking.is_none() {
                self.end(ctx);
            }
        }
        let awake = self.playing
            && self.playback.is_some()
            && self.film.as_ref().is_some_and(|f| f.info.video);
        if awake != self.awake {
            self.awake = awake;
            stay_awake(awake);
        }
    }
    fn show(&mut self, ctx: &Context, image: ColorImage) {
        match &mut self.texture {
            Some(t) => t.set(image, TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("film", image, TextureOptions::LINEAR)),
        }
    }
    /// What follows when a part or the film is over.
    fn end(&mut self, ctx: &Context) {
        let over = self.playback.as_ref().is_some_and(Playback::over);
        if let (Some(from), Some(to)) = self.part
            && (over || self.time() >= to)
        {
            self.start(ctx, from);
        } else if over {
            match self.repeat {
                Repeat::One => self.start(ctx, 0.),
                Repeat::All => self.go(1),
                Repeat::Off if self.at + 1 < self.list.len() => self.go(1),
                Repeat::Off => self.playing = false,
            }
        }
    }
    fn keys(&mut self, ctx: &Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let pressed = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let command = |k| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        if command(Key::O) {
            self.ask();
        }
        if pressed(Key::Escape) {
            self.set_full(ctx, false);
        }
        if self.film.is_none() {
            return;
        }
        if pressed(Key::Space) || pressed(Key::K) {
            self.toggle(ctx);
        }
        for (key, by) in [
            (Key::ArrowLeft, -5.),
            (Key::ArrowRight, 5.),
            (Key::J, -10.),
            (Key::L, 10.),
        ] {
            if pressed(key) {
                self.jump(ctx, by);
            }
        }
        for (key, by) in [(Key::ArrowLeft, -60.), (Key::ArrowRight, 60.)] {
            if command(key) {
                self.jump(ctx, by);
            }
        }
        for (key, by) in [(Key::ArrowUp, 0.05), (Key::ArrowDown, -0.05)] {
            if pressed(key) {
                self.set_volume(self.saved.volume + by);
            }
        }
        if pressed(Key::M) {
            self.muted = !self.muted;
            self.apply_volume();
        }
        if pressed(Key::F) || pressed(Key::F11) {
            self.set_full(ctx, !self.full);
        }
        if pressed(Key::N) {
            self.go(1);
        }
        if pressed(Key::P) {
            self.go(-1);
        }
        if pressed(Key::S) {
            self.snapshot();
        }
        if pressed(Key::V) {
            self.next_subtitle();
        }
        for (key, up) in [(Key::OpenBracket, false), (Key::CloseBracket, true)] {
            if pressed(key)
                && let Some(i) = SPEEDS.iter().position(|s| *s == self.speed)
            {
                let i = if up {
                    (i + 1).min(SPEEDS.len() - 1)
                } else {
                    i.saturating_sub(1)
                };
                self.set_speed(ctx, SPEEDS[i]);
            }
        }
        if pressed(Key::Period) {
            self.playing = false;
            let frame = self.playback.as_mut().and_then(|p| {
                p.playing = false;
                p.step()
            });
            if let Some(f) = frame {
                self.show(ctx, f.image());
            }
        }
    }
    fn next_subtitle(&mut self) {
        let Some(f) = &self.film else { return };
        let mut all = vec![Subtitle::Off];
        all.extend(beside(Path::new(&f.source)).map(Subtitle::File));
        all.extend(
            f.info
                .subtitles
                .iter()
                .enumerate()
                .filter(|(_, s)| s.1)
                .map(|(i, _)| Subtitle::Track(i)),
        );
        let i = all.iter().position(|s| *s == self.subtitle).unwrap_or(0);
        let next = all[(i + 1) % all.len()].clone();
        self.say(match &next {
            Subtitle::Off => tr("Altyazı kapalı", "No subtitles").to_owned(),
            Subtitle::Track(n) => f.info.subtitles[*n].0.clone(),
            Subtitle::File(p) => p.file_name().unwrap_or_default().to_string_lossy().into(),
        });
        self.choose(next);
    }
    fn ask(&mut self) {
        let all: Vec<&str> = media::VIDEO.iter().chain(media::AUDIO).copied().collect();
        if let Some(files) = rfd::FileDialog::new()
            .add_filter(tr("Video ve ses", "Video and sound"), &all)
            .add_filter(tr("Tüm dosyalar", "All files"), &["*"])
            .set_directory(media::videos_dir())
            .pick_files()
        {
            self.open_all(files);
        }
    }
    /// The picture, the subtitles and what the mouse does on them.
    fn stage(&mut self, ui: &mut Ui) {
        let (r, res) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        let p = ui.painter_at(r);
        p.rect_filled(r, 0., Color32::BLACK);
        if res.double_clicked() {
            self.set_full(ui.ctx(), !self.full);
        } else if res.clicked() && self.film.is_some() {
            self.toggle(ui.ctx());
        }
        if res.hovered() {
            let wheel = ui.input(|i| i.raw_scroll_delta.y);
            if wheel != 0. && self.film.is_some() {
                self.set_volume(self.saved.volume + wheel.signum() * 0.05);
            }
        }
        res.context_menu(|ui| self.menu(ui));
        let Some(film) = &self.film else {
            self.empty(ui, r);
            return;
        };
        let mut picture = r;
        if let Some(t) = &self.texture {
            let own = if film.info.picture() && film.info.height > 0 {
                film.info.width as f32 / film.info.height as f32
            } else {
                1.
            };
            let shape = [own, r.aspect_ratio(), 16. / 9., 4. / 3., 2.35][self.shape.min(4)];
            let size = if r.aspect_ratio() > shape {
                vec2(r.height() * shape, r.height())
            } else {
                vec2(r.width(), r.width() / shape)
            };
            let size = if film.info.video { size } else { size * 0.7 };
            picture = Rect::from_center_size(r.center(), size);
            p.image(
                t.id(),
                picture,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else if !film.info.video {
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                "🎵",
                FontId::proportional(90.),
                Color32::from_gray(90),
            );
        }
        if !film.info.video {
            p.text(
                r.center_bottom() - vec2(0., 24.),
                Align2::CENTER_BOTTOM,
                &film.name,
                FontId::proportional(20.),
                Color32::WHITE,
            );
        }
        let now = self.time() - self.delay;
        let due: Vec<&str> = self
            .lines
            .iter()
            .filter(|l| l.from <= now && now < l.to)
            .map(|l| l.text.as_str())
            .collect();
        if !due.is_empty() {
            let size = (picture.height() * 0.055).clamp(14., 56.);
            let font = FontId::proportional(size);
            let lay = |color| {
                let text = due.join("\n");
                let mut job = text::LayoutJob::simple(text, font.clone(), color, r.width() * 0.9);
                job.halign = Align::Center;
                p.layout_job(job)
            };
            let (dark, light) = (lay(Color32::BLACK), lay(Color32::WHITE));
            let over = if self.full && self.controls_shown() {
                84.
            } else {
                0.
            };
            let low = picture.max.y.min(r.max.y) - size * 0.8 - over;
            let at = pos2(r.center().x, low - light.size().y);
            // The edge keeps them readable on a bright picture.
            let e = (size / 14.).max(1.);
            for (x, y) in [(1., 0.), (0., 1.), (0.7, 0.7), (0.7, -0.7)] {
                for by in [vec2(x, y) * e, vec2(-x, -y) * e] {
                    p.galley(at + by, dark.clone(), Color32::BLACK);
                }
            }
            p.galley(at, light, Color32::WHITE);
        }
        if let Some((text, since)) = &self.message {
            let left = 1.6 - since.elapsed().as_secs_f32();
            if left > 0. {
                let c = Color32::WHITE.gamma_multiply(left.min(0.4) / 0.4);
                let g = p.layout_no_wrap(text.clone(), FontId::proportional(20.), c);
                let at = r.min + vec2(20., 18.);
                p.rect_filled(
                    Rect::from_min_size(at, g.size()).expand2(vec2(10., 6.)),
                    8.,
                    Color32::from_black_alpha((170. * left.min(0.4) / 0.4) as u8),
                );
                p.galley(at, g, c);
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            } else {
                self.message = None;
            }
        }
    }
    fn empty(&mut self, ui: &mut Ui, r: Rect) {
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(r.height() * 0.34);
                if self.loading.is_some() {
                    ui.spinner();
                    return;
                }
                ui.label(RichText::new("▶").size(54.).color(Color32::from_gray(110)));
                ui.label(
                    RichText::new(tr(
                        "Bir video ya da ses dosyası bırak",
                        "Drop a video or sound file here",
                    ))
                    .size(18.),
                );
                if ui.button(tr("Dosya aç…", "Open a file…")).clicked() {
                    self.ask();
                }
                if ui
                    .link(tr("Yayın adresi aç", "Open a stream’s address"))
                    .clicked()
                {
                    self.address = Some(String::new());
                }
                if let Some(e) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
        });
    }
    fn menu(&mut self, ui: &mut Ui) {
        if ui.button(tr("Dosya aç…", "Open a file…")).clicked() {
            ui.close();
            self.ask();
        }
        if ui
            .button(tr("Yayın adresi aç…", "Open an address…"))
            .clicked()
        {
            ui.close();
            self.address = Some(String::new());
        }
        let Some(film) = &self.film else { return };
        let (info, source) = (film.info.clone(), film.source.clone());
        ui.separator();
        ui.menu_button(tr("Hız", "Speed"), |ui| {
            for s in SPEEDS {
                if ui.radio(self.speed == s, format!("{s}×")).clicked() {
                    ui.close();
                    self.set_speed(ui.ctx(), s);
                }
            }
        });
        if info.audio.len() > 1 {
            ui.menu_button(tr("Ses parçası", "Sound track"), |ui| {
                for (i, name) in info.audio.iter().enumerate() {
                    if ui
                        .radio(self.track == i, format!("{}. {name}", i + 1))
                        .clicked()
                    {
                        ui.close();
                        let at = self.time();
                        self.track = i;
                        self.start(ui.ctx(), at);
                    }
                }
            });
        }
        if info.video {
            ui.menu_button(tr("Altyazı", "Subtitles"), |ui| {
                if ui
                    .radio(self.subtitle == Subtitle::Off, tr("Kapalı", "Off"))
                    .clicked()
                {
                    self.choose(Subtitle::Off);
                }
                for (i, (name, text)) in info.subtitles.iter().enumerate() {
                    let own = Subtitle::Track(i);
                    let row = ui.add_enabled(
                        *text,
                        RadioButton::new(self.subtitle == own, format!("{}. {name}", i + 1)),
                    );
                    if row
                        .on_disabled_hover_text(tr(
                            "Resim olarak kayıtlı altyazılar gösterilemiyor",
                            "Subtitles stored as pictures cannot be shown",
                        ))
                        .clicked()
                    {
                        self.choose(own);
                    }
                }
                if let Subtitle::File(p) = &self.subtitle {
                    let _ = ui.radio(true, p.file_name().unwrap_or_default().to_string_lossy());
                }
                if ui.button(tr("Dosyadan…", "From a file…")).clicked() {
                    ui.close();
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter(tr("Altyazı", "Subtitles"), &["srt", "vtt", "ass", "ssa"])
                        .pick_file()
                    {
                        self.choose(Subtitle::File(p));
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Gecikme", "Delay"));
                    ui.add(
                        DragValue::new(&mut self.delay)
                            .speed(0.05)
                            .suffix(" s")
                            .max_decimals(2),
                    );
                });
            });
            ui.menu_button(tr("En-boy oranı", "Shape"), |ui| {
                for (i, name) in [
                    tr("Kendi oranı", "Its own"),
                    tr("Pencereyi doldur", "Fill the window"),
                    "16:9",
                    "4:3",
                    "2.35:1",
                ]
                .into_iter()
                .enumerate()
                {
                    if ui.radio_value(&mut self.shape, i, name).clicked() {
                        ui.close();
                    }
                }
            });
            if ui
                .button(tr("Kareyi kaydet (S)", "Save this picture (S)"))
                .clicked()
            {
                ui.close();
                self.snapshot();
            }
        }
        ui.menu_button(tr("Bölümü yinele", "Repeat a part"), |ui| {
            let now = self.time();
            let name = |t: Option<f64>| t.map_or("–".into(), clock);
            if ui
                .button(format!(
                    "{}: {}",
                    tr("Başı burası", "Starts here"),
                    name(self.part.0)
                ))
                .clicked()
            {
                self.part = (Some(now), self.part.1.filter(|to| *to > now));
            }
            if ui
                .button(format!(
                    "{}: {}",
                    tr("Sonu burası", "Ends here"),
                    name(self.part.1)
                ))
                .clicked()
            {
                self.part.1 =
                    Some(now).filter(|to| self.part.0.is_some_and(|from| *to > from + 0.2));
            }
            if ui.button(tr("Kaldır", "Clear")).clicked() {
                self.part = (None, None);
            }
        });
        if info.video && !source.contains("://") {
            let path = PathBuf::from(&source);
            if ui
                .button(tr("Video düzenleyicide aç", "Open in the video editor"))
                .clicked()
            {
                ui.close();
                if let Err(e) = common::open_with("cut", &path) {
                    self.say(e.to_string());
                }
            }
        }
    }
    fn controls_shown(&self) -> bool {
        !self.full || !self.playing || self.moved.elapsed().as_secs_f32() < 2.2
    }
    fn controls(&mut self, ui: &mut Ui) {
        let Some(film) = &self.film else { return };
        let (duration, video) = (film.info.duration, film.info.video);
        let now = self.time();
        // The bar
        let (r, res) =
            ui.allocate_exact_size(vec2(ui.available_width(), 18.), Sense::click_and_drag());
        let p = ui.painter();
        let bar = Rect::from_center_size(
            r.center(),
            vec2(
                r.width(),
                if res.hovered() || res.dragged() {
                    7.
                } else {
                    5.
                },
            ),
        );
        p.rect_filled(bar, 4., Color32::from_gray(74));
        if duration > 0. {
            let x = |t: f64| bar.min.x + bar.width() * (t / duration).clamp(0., 1.) as f32;
            if let (Some(from), to) = self.part {
                p.rect_filled(
                    bar.with_min_x(x(from))
                        .with_max_x(x(to.unwrap_or(duration))),
                    4.,
                    Color32::from_rgb(120, 104, 40),
                );
            }
            p.rect_filled(bar.with_max_x(x(now)), 4., Color32::from_rgb(104, 136, 255));
            p.circle_filled(
                pos2(x(now), bar.center().y),
                if res.hovered() { 7. } else { 5. },
                Color32::WHITE,
            );
            let time_at =
                |p: Pos2| ((p.x - bar.min.x) / bar.width()).clamp(0., 1.) as f64 * duration;
            if let Some(at) = res.hover_pos().map(time_at) {
                res.clone().on_hover_text_at_pointer(clock(at));
            }
            if let Some(at) = res.interact_pointer_pos().map(time_at) {
                if res.clicked() {
                    self.start(ui.ctx(), at);
                } else if res.dragged() {
                    let shown = self
                        .seeking
                        .map_or(Instant::now() - Duration::from_secs(1), |s| s.1);
                    self.seeking = Some((at, shown));
                    // A picture every now and then is enough on the way.
                    if shown.elapsed().as_millis() > 140 && video {
                        self.seeking = Some((at, Instant::now()));
                        self.start(ui.ctx(), at);
                    }
                }
            }
            if res.drag_stopped()
                && let Some((at, _)) = self.seeking.take()
            {
                self.start(ui.ctx(), at);
            }
        }
        ui.horizontal(|ui| {
            let button = |ui: &mut Ui, icon: &str, hint: &str| {
                ui.add(
                    Button::new(RichText::new(icon).size(18.))
                        .frame(false)
                        .min_size(vec2(32., 30.)),
                )
                .on_hover_text(hint)
                .clicked()
            };
            if self.list.len() > 1 && button(ui, "⏮", tr("Önceki (P)", "Previous (P)")) {
                self.go(-1);
            }
            let icon = if self.playing { "⏸" } else { "▶" };
            if button(
                ui,
                icon,
                tr("Oynat / duraklat (boşluk)", "Play / pause (space)"),
            ) {
                self.toggle(ui.ctx());
            }
            if self.list.len() > 1 && button(ui, "⏭", tr("Sonraki (N)", "Next (N)")) {
                self.go(1);
            }
            let length = if duration > 0. {
                format!(" / {}", clock(duration))
            } else {
                String::new()
            };
            ui.label(RichText::new(format!("{}{length}", clock(now))).monospace());
            if button(
                ui,
                if self.muted { "🔇" } else { "🔊" },
                tr("Sessiz (M)", "Mute (M)"),
            ) {
                self.muted = !self.muted;
                self.apply_volume();
            }
            let mut v = self.saved.volume;
            ui.spacing_mut().slider_width = 90.;
            if ui
                .add(Slider::new(&mut v, 0.0..=1.5).show_value(false))
                .changed()
            {
                self.set_volume(v);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "⛶", tr("Tam ekran (F)", "Full screen (F)")) {
                    self.set_full(ui.ctx(), !self.full);
                }
                ui.menu_button(RichText::new("⚙").size(18.), |ui| self.menu(ui));
                if self.list.len() > 1 && button(ui, "☰", tr("Liste", "List")) {
                    self.show_list = !self.show_list;
                }
                let (icon, hint, next) = match self.repeat {
                    Repeat::Off => ("🔁", tr("Yineleme kapalı", "No repeat"), Repeat::All),
                    Repeat::All => ("🔁", tr("Listeyi yinele", "Repeat the list"), Repeat::One),
                    Repeat::One => ("🔂", tr("Bunu yinele", "Repeat this one"), Repeat::Off),
                };
                let color = if self.repeat == Repeat::Off {
                    Color32::from_gray(120)
                } else {
                    Color32::from_rgb(140, 166, 255)
                };
                if ui
                    .add(Button::new(RichText::new(icon).size(17.).color(color)).frame(false))
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.repeat = next;
                }
                if self.speed != 1. {
                    ui.label(format!("{}×", self.speed));
                }
                let name = self
                    .film
                    .as_ref()
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
                ui.add(Label::new(RichText::new(name).weak()).truncate());
            });
        });
    }
}
/// The screen must not go dark during a film.
fn stay_awake(_on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Power::*;
        SetThreadExecutionState(if _on {
            ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        });
    }
}
impl eframe::App for Player {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.leave();
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.watch(ctx);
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
        self.open_all(dropped);
        self.keys(ctx);
        if ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_down()) {
            self.moved = Instant::now();
        }
        let shown = self.controls_shown();
        if self.full && !shown {
            ctx.set_cursor_icon(CursorIcon::None);
        }
        let frame = Frame::new()
            .fill(Color32::from_gray(24))
            .inner_margin(Margin::symmetric(14, 8));
        if self.film.is_some() && !self.full {
            TopBottomPanel::bottom("controls")
                .frame(frame)
                .show(ctx, |ui| self.controls(ui));
        }
        if self.show_list && !self.full && !self.list.is_empty() {
            SidePanel::right("list")
                .default_width(260.)
                .show(ctx, |ui| {
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        let mut wanted = None;
                        for (i, p) in self.list.iter().enumerate() {
                            let name = p.file_name().unwrap_or_default().to_string_lossy();
                            if ui
                                .add(Button::selectable(i == self.at, name).truncate())
                                .clicked()
                            {
                                wanted = Some(i);
                            }
                        }
                        if let Some(i) = wanted {
                            self.go(i as isize - self.at as isize);
                        }
                    });
                });
        }
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| self.stage(ui));
        if self.full && shown && self.film.is_some() {
            let width = ctx.screen_rect().width();
            Area::new(Id::new("over"))
                .anchor(Align2::CENTER_BOTTOM, Vec2::ZERO)
                .show(ctx, |ui| {
                    frame.fill(Color32::from_black_alpha(190)).show(ui, |ui| {
                        ui.set_width(width - 28.);
                        self.controls(ui);
                    });
                });
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if let Some(mut text) = self.address.take() {
            let (mut go, mut open) = (false, true);
            Window::new(tr("Yayın adresi", "Address of a stream"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let field = ui.add(
                        TextEdit::singleline(&mut text)
                            .hint_text("https://…")
                            .desired_width(380.),
                    );
                    field.request_focus();
                    go = ui.button(tr("Aç", "Open")).clicked()
                        || ui.input(|i| i.key_pressed(Key::Enter));
                });
            let text = text.trim().to_owned();
            if go
                && ["http://", "https://", "rtsp://", "rtmp://"]
                    .iter()
                    .any(|s| text.starts_with(s))
            {
                self.list.clear();
                self.wanted = Some(text);
            } else if open && !ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.address = Some(text);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_subtitles() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Merhaba</i>\r\n{\\an8}dünya\r\n\r\n2\r\n01:00:00,000 --> 01:00:01,000\r\n3 < 5\r\n";
        let lines = subtitles(srt);
        assert_eq!(
            lines[0],
            Line {
                from: 1.5,
                to: 3.,
                text: "Merhaba\ndünya".into()
            }
        );
        assert_eq!((lines[1].from, lines[1].text.as_str()), (3600., "3 < 5"));
        let vtt = "WEBVTT\n\n00:02.000 --> 00:03.000 align:start\nA &amp; B\n";
        assert_eq!(
            subtitles(vtt),
            [Line {
                from: 2.,
                to: 3.,
                text: "A & B".into()
            }]
        );
    }
    #[test]
    fn old_turkish_files() {
        assert_eq!(decode(b"\xde\xfd\xf0"), "Şığ");
        assert_eq!(decode("ğ".as_bytes()), "ğ");
    }
    #[test]
    fn episodes_in_order() {
        let mut names = ["Bölüm 10", "bölüm 2", "Bölüm 1"];
        names.sort_by_key(|n| natural(n));
        assert_eq!(names, ["Bölüm 1", "bölüm 2", "Bölüm 10"]);
    }
    #[test]
    fn places_worth_keeping() {
        let mut s = Saved::default();
        s.leave("a", 500., 3000.);
        s.leave("b", 5., 3000.);
        assert_eq!((s.place("a"), s.place("b")), (Some(500.), None));
        s.leave("a", 2990., 3000.);
        assert_eq!(s.place("a"), None);
    }
    #[test]
    fn slow_sound() {
        assert_eq!(tempo(0.25), "atempo=0.5,atempo=0.5");
        assert_eq!(tempo(4.), "atempo=4");
    }
}
