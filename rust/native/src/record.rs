//! Screen recorder. FFmpeg takes the screen and the camera itself; the sound is mixed here and handed to it,
//! so that the microphone can be muted while it runs. Every stretch between two pauses is a file of its own,
//! in a format that survives a crash, and they are joined at the end.
use crate::{
    common::{self, Result, Screen, tr},
    media::{self, Gate, Tools, num, sound},
};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant},
};

const FILE: &str = "record.json";
const RED: Color32 = Color32::from_rgb(222, 58, 66);

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
struct Settings {
    screen: usize,
    /// Left, top, width and height on that screen in pixels; none for all of it.
    area: Option<[i32; 4]>,
    fps: u32,
    /// 0 small file, 1 balanced, 2 best picture.
    quality: usize,
    /// The most lines; 0 keeps the size.
    height: u32,
    pointer: bool,
    microphone: bool,
    device: Option<String>,
    computer: bool,
    camera: Option<String>,
    corner: usize,
    /// The camera's share of the width, in percent.
    camera_size: u32,
    countdown: u32,
    hardware: bool,
    folder: Option<PathBuf>,
    mkv: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            screen: 0,
            area: None,
            fps: 30,
            quality: 1,
            height: 0,
            pointer: true,
            microphone: false,
            device: None,
            computer: cfg!(not(target_os = "macos")),
            camera: None,
            corner: 3,
            camera_size: 20,
            countdown: 3,
            hardware: true,
            folder: None,
            mkv: false,
        }
    }
}
/// The area with even sides inside the screen.
fn fit(area: Option<[i32; 4]>, (w, h): (i32, i32)) -> [i32; 4] {
    let [x, y, aw, ah] = area.unwrap_or([0, 0, w, h]);
    let (x, y) = (x.clamp(0, (w - 32).max(0)), y.clamp(0, (h - 32).max(0)));
    [x, y, aw.clamp(32, w - x) & !1, ah.clamp(32, h - y) & !1]
}

// What FFmpeg is asked for

/// Stands for the address the sound comes from.
const SOUND: &str = "{sound}";

/// FFmpeg's arguments for one stretch, and the number of the input with the screen.
fn arguments(
    s: &Settings,
    (sx, sy, sw, sh): (i32, i32, i32, i32),
    encoder: &str,
    system: &str,
) -> (Vec<String>, usize) {
    let [x, y, w, h] = fit(s.area, (sw, sh));
    let fps = s.fps.to_string();
    let mut a: Vec<String> = vec![];
    let mut add = |list: &[&str]| a.extend(list.iter().map(|s| s.to_string()));
    // Each input counts from its own first picture or sample. What is slow to start comes before the screen,
    // so that they all begin at nearly the same moment.
    let mut screen = 0;
    if let Some(camera) = &s.camera {
        screen += 1;
        add(&["-thread_queue_size", "64"]);
        match system {
            "windows" => add(&[
                "-f",
                "dshow",
                "-rtbufsize",
                "128M",
                "-i",
                &format!("video={camera}"),
            ]),
            "macos" => add(&[
                "-f",
                "avfoundation",
                "-framerate",
                "30",
                "-i",
                &format!("{camera}:none"),
            ]),
            _ => add(&["-f", "v4l2", "-i", camera]),
        }
    }
    // Linux gives what the computer plays as a source of its own.
    let pulse = system == "linux" && s.computer;
    if pulse {
        add(&[
            "-thread_queue_size",
            "512",
            "-probesize",
            "32",
            "-analyzeduration",
            "0",
            "-f",
            "pulse",
            "-i",
            "@DEFAULT_MONITOR@",
        ]);
        screen += 1;
    }
    let inputs = screen + 1;
    let pointer = if s.pointer { "1" } else { "0" };
    let size = format!("{w}x{h}");
    add(&["-thread_queue_size", "64"]);
    match system {
        "windows" => add(&[
            "-f",
            "gdigrab",
            "-framerate",
            &fps,
            "-draw_mouse",
            pointer,
            "-offset_x",
            &(sx + x).to_string(),
            "-offset_y",
            &(sy + y).to_string(),
            "-video_size",
            &size,
            "-i",
            "desktop",
        ]),
        "macos" => add(&[
            "-f",
            "avfoundation",
            "-framerate",
            &fps,
            "-capture_cursor",
            pointer,
            "-i",
            &format!("Capture screen {}:none", s.screen),
        ]),
        _ => {
            let display = std::env::var("DISPLAY").unwrap_or(":0".into());
            add(&[
                "-f",
                "x11grab",
                "-framerate",
                &fps,
                "-draw_mouse",
                pointer,
                "-video_size",
                &size,
                "-i",
                &format!("{display}+{},{}", sx + x, sy + y),
            ])
        }
    }
    add(&[
        "-thread_queue_size",
        "1024",
        "-probesize",
        "32",
        "-analyzeduration",
        "0",
        "-f",
        "s16le",
        "-ar",
        "48000",
        "-ac",
        "2",
        "-i",
        SOUND,
    ]);
    let (mut rw, mut rh) = (w, h);
    if s.height > 0 && rh > s.height as i32 {
        rw = (rw as i64 * s.height as i64 / rh as i64) as i32 & !1;
        rh = s.height as i32 & !1;
    }
    let mut graph = format!("[{screen}:v]");
    if system == "macos" {
        graph += &format!("crop={w}:{h}:{x}:{y},");
    }
    graph += &format!("scale={rw}:{rh}");
    if s.camera.is_some() {
        let (cw, gap) = (
            (rw as u32 * s.camera_size / 100).max(64) & !1,
            (rh / 40).max(8),
        );
        let left = if s.corner.is_multiple_of(2) {
            gap.to_string()
        } else {
            format!("W-w-{gap}")
        };
        let top = if s.corner < 2 {
            gap.to_string()
        } else {
            format!("H-h-{gap}")
        };
        graph += &format!("[s];[0:v]scale={cw}:-2[c];[s][c]overlay={left}:{top}:eof_action=pass");
    }
    // An even pace, which editors need. (`-fps_mode` is not known to FFmpeg 4.)
    graph += &format!(",fps={fps},format=yuv420p[v]");
    if pulse {
        graph += &format!(
            ";[{inputs}:a][{}:a]amix=inputs=2:duration=first:normalize=0[a]",
            screen - 1
        );
    }
    let sound = if pulse {
        "[a]".into()
    } else {
        format!("{inputs}:a")
    };
    add(&["-filter_complex", &graph, "-map", "[v]", "-map", &sound]);
    add(&["-c:v", encoder]);
    let level = ["29", "23", "18"][s.quality.min(2)];
    match encoder {
        "h264_nvenc" => add(&["-preset", "p4", "-rc", "vbr", "-cq", level, "-b:v", "0"]),
        "h264_qsv" => add(&["-global_quality", level]),
        "h264_amf" => add(&["-rc", "cqp", "-qp_i", level, "-qp_p", level]),
        "h264_videotoolbox" => {
            let bits = rw as f64 * rh as f64 * s.fps as f64 * [0.05, 0.1, 0.2][s.quality.min(2)];
            add(&["-b:v", &num(bits)])
        }
        _ => add(&["-preset", "veryfast", "-crf", level]),
    }
    add(&[
        "-g",
        &(s.fps * 2).to_string(),
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-f",
        "matroska",
    ]);
    (a, screen)
}
/// The fastest encoder this computer has. Being listed is not enough, so each is tried.
fn encoder(tools: &Tools) -> &'static str {
    let list: &[&str] = if cfg!(windows) {
        &["h264_nvenc", "h264_qsv", "h264_amf"]
    } else if cfg!(target_os = "macos") {
        &["h264_videotoolbox"]
    } else {
        &[]
    };
    list.iter()
        .find(|e| {
            tools
                .run()
                .args([
                    "-loglevel",
                    "quiet",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=s=640x360:d=0.2",
                ])
                .args(["-pix_fmt", "yuv420p", "-c:v", e, "-f", "null", "-"])
                .status()
                .is_ok_and(|s| s.success())
        })
        .unwrap_or(&"libx264")
}
/// The names in FFmpeg's list of cameras.
fn cameras(tools: &Tools) -> Vec<String> {
    if cfg!(target_os = "linux") {
        return (0..8)
            .map(|n| format!("/dev/video{n}"))
            .filter(|p| Path::new(p).exists())
            .collect();
    }
    let from = if cfg!(windows) {
        ["-f", "dshow", "-list_devices", "true", "-i", "dummy"]
    } else {
        ["-f", "avfoundation", "-list_devices", "true", "-i", ""]
    };
    let said = tools.run().args(from).stderr(Stdio::piped()).output();
    said.map_or(vec![], |o| {
        camera_names(&String::from_utf8_lossy(&o.stderr))
    })
}
fn camera_names(said: &str) -> Vec<String> {
    let mut videos = true;
    let mut names = vec![];
    for line in said.lines() {
        if line.contains("audio devices") {
            videos = false;
        }
        // dshow: [dshow @ 0] "Name" (video)
        if let Some((_, rest)) = line.split_once("] \"")
            && let Some((name, kind)) = rest.split_once('"')
            && kind.contains("(video)")
        {
            names.push(name.to_owned());
        // avfoundation: [AVFoundation indev @ 0] [0] Name
        } else if videos
            && line.contains("AVFoundation")
            && let Some((_, rest)) = line.split_once("] [")
            && let Some((_, name)) = rest.split_once("] ")
            && !name.starts_with("Capture screen")
        {
            names.push(name.to_owned());
        }
    }
    names
}

// Recording

/// One stretch between two pauses.
struct Take {
    child: Child,
    /// Where FFmpeg listens for its keys.
    keys: ChildStdin,
    begun: Arc<Mutex<Option<Instant>>>,
    said: Arc<Mutex<String>>,
}
impl Take {
    fn start(
        tools: &Tools,
        arguments: &[String],
        screen: usize,
        to: &Path,
        ears: Vec<(Arc<AtomicBool>, sound::Reader)>,
    ) -> Result<Self> {
        // Standard input is needed to end FFmpeg, so the sound takes another way. Nothing leaves the computer.
        let door = TcpListener::bind(("127.0.0.1", 0))?;
        let address = format!("tcp://127.0.0.1:{}", door.local_addr()?.port());
        let mut child = tools
            .run()
            .args(
                arguments
                    .iter()
                    .map(|a| if a == SOUND { &address } else { a }),
            )
            .arg(to)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let keys = child.stdin.take().ok_or("No pipe")?;
        let mut stderr = child.stderr.take().ok_or("No pipe")?;
        let (begun, said) = (
            Arc::new(Mutex::new(None)),
            Arc::new(Mutex::new(String::new())),
        );
        let (to_begun, to_said) = (begun.clone(), said.clone());
        std::thread::spawn(move || {
            let opened = format!("Input #{screen}");
            let mut block = [0u8; 2048];
            while let Ok(n @ 1..) = stderr.read(&mut block) {
                let Ok(mut said) = to_said.lock() else { return };
                said.push_str(&String::from_utf8_lossy(&block[..n]));
                if let Ok(mut begun) = to_begun.lock()
                    && begun.is_none()
                    && said.contains(&opened)
                {
                    *begun = Some(Instant::now());
                }
                // The last words tell what went wrong.
                if said.len() > 16_000 {
                    let mut from = said.len() - 4000;
                    while !said.is_char_boundary(from) {
                        from += 1;
                    }
                    *said = said.split_off(from);
                }
            }
        });
        let since = begun.clone();
        std::thread::spawn(move || {
            // FFmpeg opens the sound last, right after the screen.
            let Ok(mut to) = accept(&door) else { return };
            let begun = since
                .lock()
                .ok()
                .and_then(|b| *b)
                .unwrap_or_else(Instant::now);
            ears.iter().for_each(|(_, e)| e.clear());
            let mut sent = 0u64;
            let (mut mixed, mut heard, mut bytes) = (vec![], vec![], vec![]);
            // As much sound as time has passed, so that it stays with the picture.
            loop {
                let due = (begun.elapsed().as_secs_f64() * sound::RATE as f64) as u64;
                let count = (due - sent).min(sound::RATE as u64 / 10) as usize * 2;
                mixed.clear();
                mixed.resize(count, 0f32);
                for (on, ear) in &ears {
                    heard.clear();
                    heard.resize(count, 0f32);
                    ear.mix(&mut heard);
                    if on.load(Relaxed) {
                        mixed.iter_mut().zip(&heard).for_each(|(m, h)| *m += h);
                    }
                }
                bytes.clear();
                bytes.extend(
                    mixed
                        .iter()
                        .flat_map(|s| ((s.clamp(-1., 1.) * 32767.) as i16).to_le_bytes()),
                );
                if to.write_all(&bytes).is_err() {
                    // FFmpeg has ended.
                    return;
                }
                sent += count as u64 / 2;
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        Ok(Self {
            child,
            keys,
            begun,
            said,
        })
    }
    fn length(&self) -> Duration {
        self.begun
            .lock()
            .ok()
            .and_then(|b| *b)
            .map_or(Duration::ZERO, |b| b.elapsed())
    }
    /// The last line FFmpeg wrote, which is where its errors stand.
    fn complaint(&self) -> String {
        let said = self.said.lock().map(|s| s.clone()).unwrap_or_default();
        said.lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("FFmpeg")
            .trim()
            .into()
    }
    /// Waits until the file is complete.
    fn finish(mut self) -> Result<()> {
        let _ = self.keys.write_all(b"q").and_then(|()| self.keys.flush());
        let since = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(self.complaint().into())
                };
            }
            if since.elapsed() > Duration::from_secs(20) {
                // The file is whole up to here.
                self.child.kill()?;
                self.child.wait()?;
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
impl Drop for Take {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
/// Waits for FFmpeg to fetch the sound. It never does when it fails before that.
fn accept(door: &TcpListener) -> std::io::Result<TcpStream> {
    door.set_nonblocking(true)?;
    let since = Instant::now();
    loop {
        match door.accept() {
            Ok((to, _)) => {
                to.set_nonblocking(false)?;
                to.set_nodelay(true)?;
                return Ok(to);
            }
            Err(e) if e.kind() != std::io::ErrorKind::WouldBlock => return Err(e),
            Err(e) if since.elapsed() > Duration::from_secs(30) => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(3)),
        }
    }
}
/// Puts the stretches into one file. They are only deleted when that has worked.
fn join(tools: &Tools, parts: &[PathBuf], to: &Path) -> Result<()> {
    let list = to.with_extension("list.txt");
    let mut run = tools.run();
    run.args(["-loglevel", "error"]);
    if let [one] = parts {
        run.arg("-i").arg(one);
    } else {
        let lines: String = parts
            .iter()
            .map(|p| {
                format!(
                    "file 'file:{}'\n",
                    p.to_string_lossy().replace('\'', r"'\''")
                )
            })
            .collect();
        std::fs::write(&list, lines)?;
        run.args(["-f", "concat", "-safe", "0", "-i"]).arg(&list);
    }
    let out = run
        .args(["-map", "0", "-c", "copy", "-movflags", "+faststart"])
        .arg(to)
        .stderr(Stdio::piped())
        .output()?;
    let _ = std::fs::remove_file(list);
    if !out.status.success() {
        let _ = std::fs::remove_file(to);
        return Err(String::from_utf8_lossy(&out.stderr)
            .trim()
            .to_owned()
            .into());
    }
    parts.iter().for_each(|p| drop(std::fs::remove_file(p)));
    Ok(())
}
/// A recording from Start to Stop.
struct Session {
    to: PathBuf,
    parts: Vec<PathBuf>,
    take: Option<Take>,
    before: Duration,
    /// Fixed for all stretches, because they are joined as they are.
    arguments: Vec<String>,
    screen: usize,
}
impl Session {
    fn resume(&mut self, tools: &Tools, ears: Vec<(Arc<AtomicBool>, sound::Reader)>) -> Result<()> {
        let part = self
            .to
            .with_extension(format!("part{}.mkv", self.parts.len() + 1));
        self.take = Some(Take::start(
            tools,
            &self.arguments,
            self.screen,
            &part,
            ears,
        )?);
        self.parts.push(part);
        Ok(())
    }
    fn length(&self) -> Duration {
        self.before + self.take.as_ref().map_or(Duration::ZERO, Take::length)
    }
}
enum State {
    Idle,
    Counting(Instant),
    Running(Session),
    /// The picture is being completed; the next stretch may begin after that.
    Pausing(Session, Receiver<std::result::Result<(), String>>),
    Saving(Receiver<std::result::Result<PathBuf, String>>),
}

// The window

struct Recorder {
    gate: Gate,
    orders: Receiver<String>,
    s: Settings,
    saved: Settings,
    screens: Vec<(i32, i32, i32, i32)>,
    microphones: Vec<String>,
    cameras: Arc<Mutex<Option<Vec<String>>>>,
    encoder: Arc<Mutex<Option<&'static str>>>,
    asked: bool,
    state: State,
    /// The microphone and the computer's sound, and whether each is on.
    microphone: Option<sound::Ear>,
    computer: Option<sound::Ear>,
    on: [Arc<AtomicBool>; 2],
    level: [f32; 2],
    preview: Option<TextureHandle>,
    pictures: Receiver<(usize, Screen)>,
    look: Arc<Mutex<Option<(usize, i32, i32)>>>,
    drag: Option<Pos2>,
    last: Option<PathBuf>,
    error: Option<String>,
    minimized: bool,
}
pub fn open() -> Result<()> {
    let title = tr("Ekran kaydı", "Screen recorder");
    let Some(_lock) = common::only_one("record", title)? else {
        return Ok(());
    };
    let window = common::window(title, [1020., 660.]).with_min_inner_size([760., 520.]);
    common::show(window, |cc| {
        cc.egui_ctx.set_theme(Theme::Dark);
        let s: Settings = common::load(FILE).unwrap_or_default();
        let look = Arc::new(Mutex::new(None));
        let (to, pictures) = channel();
        let (wanted, ctx) = (look.clone(), cc.egui_ctx.clone());
        // Pictures of the screen for the preview, as long as somebody looks at it.
        std::thread::spawn(move || {
            loop {
                if let Some((n, x, y)) = wanted
                    .lock()
                    .ok()
                    .and_then(|mut w: std::sync::MutexGuard<Option<_>>| w.take())
                    && let Ok(mut screen) = common::capture(Some((x, y)))
                {
                    let (w, h) = screen.picture.dimensions();
                    let small = (w / 960).max(1);
                    screen.picture =
                        image::imageops::thumbnail(&screen.picture, w / small, h / small);
                    if to.send((n, screen)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
        Recorder {
            gate: Gate::default(),
            orders: common::orders(&cc.egui_ctx),
            saved: s.clone(),
            screens: common::screens(),
            microphones: sound::microphones(),
            cameras: Default::default(),
            encoder: Default::default(),
            asked: false,
            state: State::Idle,
            microphone: None,
            computer: None,
            on: [
                Arc::new(AtomicBool::new(s.microphone)),
                Arc::new(AtomicBool::new(s.computer)),
            ],
            level: [0.; 2],
            preview: None,
            pictures,
            look,
            drag: None,
            last: None,
            error: None,
            minimized: false,
            s,
        }
    })
}
impl Recorder {
    fn recording(&self) -> bool {
        !matches!(self.state, State::Idle)
    }
    fn screen(&self) -> Option<(i32, i32, i32, i32)> {
        self.screens
            .get(self.s.screen)
            .or(self.screens.first())
            .copied()
    }
    fn ears(&self) -> Vec<(Arc<AtomicBool>, sound::Reader)> {
        [&self.microphone, &self.computer]
            .into_iter()
            .zip(&self.on)
            .filter_map(|(ear, on)| Some((on.clone(), ear.as_ref()?.reader())))
            .collect()
    }
    /// Opens the sound that is switched on and closes the rest.
    fn listen(&mut self) {
        self.on[0].store(self.s.microphone, Relaxed);
        self.on[1].store(self.s.computer, Relaxed);
        if self.s.microphone && self.microphone.is_none() {
            match sound::Ear::microphone(self.s.device.as_deref()) {
                Ok(ear) => self.microphone = Some(ear),
                Err(e) => {
                    self.error = Some(format!(
                        "{}: {e}",
                        tr("Mikrofon açılamadı", "No microphone")
                    ));
                    self.s.microphone = false;
                }
            }
        }
        #[cfg(windows)]
        if self.s.computer && self.computer.is_none() {
            match sound::Ear::computer() {
                Ok(ear) => self.computer = Some(ear),
                Err(e) => {
                    self.error = Some(format!(
                        "{}: {e}",
                        tr("Bilgisayarın sesi alınamıyor", "No computer sound")
                    ));
                    self.s.computer = false;
                }
            }
        }
        if !self.recording() {
            if !self.s.microphone {
                self.microphone = None;
            }
            if !self.s.computer {
                self.computer = None;
            }
        }
    }
    fn start(&mut self, ctx: &Context) {
        let Some((tools, screen)) = self.gate.tools().zip(self.screen()) else {
            self.state = State::Idle;
            return;
        };
        let dir = self.s.folder.clone().unwrap_or_else(media::videos_dir);
        let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
        let ext = if self.s.mkv { "mkv" } else { "mp4" };
        let encoder = match self.encoder.lock() {
            Ok(e) if self.s.hardware => e.unwrap_or("libx264"),
            _ => "libx264",
        };
        let (arguments, index) = arguments(&self.s, screen, encoder, std::env::consts::OS);
        let mut session = Session {
            to: media::free(&dir, &format!("Reminote {stamp}"), ext),
            parts: vec![],
            take: None,
            before: Duration::ZERO,
            arguments,
            screen: index,
        };
        self.error = None;
        self.last = None;
        self.state = match session.resume(&tools, self.ears()) {
            Ok(()) => State::Running(session),
            Err(e) => {
                self.error = Some(e.to_string());
                State::Idle
            }
        };
        // Windows leaves this window out of the picture; elsewhere it must go.
        if cfg!(not(windows)) && self.recording() {
            self.minimized = true;
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }
    fn pause(&mut self, ctx: &Context) {
        if let State::Running(mut session) = std::mem::replace(&mut self.state, State::Idle) {
            session.before = session.length();
            let (to, done) = channel();
            if let Some(take) = session.take.take() {
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = to.send(take.finish().map_err(|e| e.to_string()));
                    ctx.request_repaint();
                });
            }
            self.state = State::Pausing(session, done);
        }
    }
    fn stop(&mut self, ctx: &Context) {
        let Some(tools) = self.gate.tools() else {
            return;
        };
        let (mut session, pausing) = match std::mem::replace(&mut self.state, State::Idle) {
            State::Running(s) => (s, None),
            State::Pausing(s, done) => (s, Some(done)),
            other => {
                // The countdown is called off; saving goes on.
                if matches!(other, State::Saving(_)) {
                    self.state = other;
                }
                return;
            }
        };
        let (to, done) = channel();
        let again = ctx.clone();
        std::thread::spawn(move || {
            let last = match (session.take.take(), pausing) {
                (Some(take), _) => take.finish().map_err(|e| e.to_string()),
                (None, Some(done)) => done.recv().unwrap_or(Ok(())),
                _ => Ok(()),
            };
            // A stretch that failed leaves the ones before it.
            session
                .parts
                .retain(|p| p.metadata().is_ok_and(|m| m.len() > 0));
            let result = if session.parts.is_empty() {
                Err(last.err().unwrap_or("FFmpeg".into()))
            } else {
                join(&tools, &session.parts, &session.to)
                    .map(|()| session.to.clone())
                    .map_err(|e| e.to_string())
            };
            let _ = to.send(result);
            again.request_repaint();
        });
        self.state = State::Saving(done);
        if self.minimized {
            self.minimized = false;
            common::to_front(ctx);
        }
    }
    fn toggle(&mut self, ctx: &Context) {
        match &self.state {
            State::Idle if self.s.countdown > 0 => self.state = State::Counting(Instant::now()),
            State::Idle => self.start(ctx),
            State::Counting(_) => self.state = State::Idle,
            _ => self.stop(ctx),
        }
    }
    /// What happens without a click.
    fn watch(&mut self, ctx: &Context) {
        while let Ok(line) = self.orders.try_recv() {
            match line.as_str() {
                "toggle" if self.gate.tools().is_some() => self.toggle(ctx),
                "front" => common::to_front(ctx),
                other => self.gate.hear(other),
            }
        }
        match &mut self.state {
            State::Counting(since) => {
                if since.elapsed().as_secs() >= self.s.countdown as u64 {
                    self.start(ctx);
                }
                ctx.request_repaint_after(Duration::from_millis(60));
            }
            State::Running(session) => {
                // It should only end when it is told to.
                if let Some(take) = &mut session.take
                    && let Ok(Some(_)) = take.child.try_wait()
                {
                    self.error = Some(take.complaint());
                    self.stop(ctx);
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            State::Pausing(session, done) => {
                if let Ok(Err(e)) = done.try_recv() {
                    self.error = Some(e);
                    session.parts.pop();
                }
            }
            State::Saving(done) => {
                match done.try_recv() {
                    Ok(Ok(path)) => {
                        self.last = Some(path);
                        self.state = State::Idle;
                    }
                    Ok(Err(e)) => {
                        self.error.get_or_insert(e);
                        self.state = State::Idle;
                    }
                    Err(_) => {}
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            State::Idle => {}
        }
        if let Some(tools) = self.gate.tools()
            && !self.asked
        {
            self.asked = true;
            let (cameras_, encoder_, ctx) =
                (self.cameras.clone(), self.encoder.clone(), ctx.clone());
            std::thread::spawn(move || {
                let list = cameras(&tools);
                if let Ok(mut c) = cameras_.lock() {
                    *c = Some(list);
                }
                let best = encoder(&tools);
                if let Ok(mut e) = encoder_.lock() {
                    *e = Some(best);
                }
                ctx.request_repaint();
            });
        }
        self.listen();
        for (level, ear) in self
            .level
            .iter_mut()
            .zip([&self.microphone, &self.computer])
        {
            *level = (*level * 0.85).max(ear.as_ref().map_or(0., |e| e.level()));
            if ear.is_some() {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
        while let Ok((n, screen)) = self.pictures.try_recv() {
            if n == self.s.screen {
                let (w, h) = screen.picture.dimensions();
                let image =
                    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &screen.picture);
                match &mut self.preview {
                    Some(t) => t.set(image, TextureOptions::LINEAR),
                    None => {
                        self.preview =
                            Some(ctx.load_texture("screen", image, TextureOptions::LINEAR))
                    }
                }
            }
        }
        if !self.recording()
            && !ctx.input(|i| i.viewport().minimized == Some(true))
            && let Some((x, y, ..)) = self.screen()
            && let Ok(mut look) = self.look.lock()
        {
            *look = Some((self.s.screen, x + 1, y + 1));
        }
        if self.s != self.saved {
            self.saved = self.s.clone();
            if let Err(e) = common::save(FILE, &self.s) {
                self.error = Some(e.to_string());
            }
        }
    }
    /// The screen, on which the area can be drawn.
    fn stage(&mut self, ui: &mut Ui) {
        let Some((_, _, sw, sh)) = self.screen() else {
            ui.centered_and_justified(|ui| ui.label(tr("Ekran bulunamadı.", "No screen found.")));
            return;
        };
        let (whole, res) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let scale = (whole.width() / sw as f32).min(whole.height() / sh as f32);
        let r = Rect::from_center_size(whole.center(), vec2(sw as f32, sh as f32) * scale);
        let p = ui.painter_at(whole);
        p.rect_filled(r, 6., Color32::from_gray(18));
        if let Some(t) = &self.preview {
            p.image(
                t.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        let pixel = |p: Pos2| {
            ((p - r.min) / scale)
                .to_pos2()
                .clamp(Pos2::ZERO, pos2(sw as f32, sh as f32))
        };
        if !self.recording() {
            if res.drag_started() {
                self.drag = res.interact_pointer_pos().map(pixel);
            }
            if let Some((from, to)) = self.drag.zip(res.interact_pointer_pos().map(pixel)) {
                let a = Rect::from_two_pos(from, to);
                if a.width() > 40. && a.height() > 40. {
                    self.s.area = Some(fit(
                        Some([
                            a.min.x as i32,
                            a.min.y as i32,
                            a.width() as i32,
                            a.height() as i32,
                        ]),
                        (sw, sh),
                    ));
                }
            }
            if res.drag_stopped() {
                self.drag = None;
            }
            if res.double_clicked() {
                self.s.area = None;
            }
        }
        let [x, y, w, h] = fit(self.s.area, (sw, sh));
        let area = Rect::from_min_size(
            r.min + vec2(x as f32, y as f32) * scale,
            vec2(w as f32, h as f32) * scale,
        );
        if self.s.area.is_some() {
            let shade = Color32::from_black_alpha(150);
            for dark in [
                Rect::from_min_max(r.min, pos2(r.max.x, area.min.y)),
                Rect::from_min_max(pos2(r.min.x, area.max.y), r.max),
                Rect::from_min_max(pos2(r.min.x, area.min.y), pos2(area.min.x, area.max.y)),
                Rect::from_min_max(pos2(area.max.x, area.min.y), pos2(r.max.x, area.max.y)),
            ] {
                p.rect_filled(dark, 0., shade);
            }
        }
        let edge = if self.recording() {
            RED
        } else {
            Color32::from_rgb(120, 150, 255)
        };
        p.rect_stroke(area, 0., Stroke::new(2_f32, edge), StrokeKind::Inside);
        if self.s.camera.is_some() {
            let size = vec2(1., 9. / 16.) * area.width() * self.s.camera_size as f32 / 100.;
            let gap = area.height() / 40.;
            let at = pos2(
                if self.s.corner.is_multiple_of(2) {
                    area.min.x + gap
                } else {
                    area.max.x - gap - size.x
                },
                if self.s.corner < 2 {
                    area.min.y + gap
                } else {
                    area.max.y - gap - size.y
                },
            );
            let camera = Rect::from_min_size(at, size);
            p.rect_filled(camera, 3., Color32::from_rgb(52, 60, 84));
            p.text(
                camera.center(),
                Align2::CENTER_CENTER,
                "📷",
                FontId::proportional(18.),
                Color32::WHITE,
            );
        }
        if let State::Counting(since) = &self.state {
            let left = (self.s.countdown as f32 - since.elapsed().as_secs_f32())
                .max(0.)
                .ceil();
            p.rect_filled(whole, 0., Color32::from_black_alpha(130));
            p.text(
                whole.center(),
                Align2::CENTER_CENTER,
                left,
                FontId::proportional(96.),
                Color32::WHITE,
            );
        }
    }
    fn options(&mut self, ui: &mut Ui) {
        let free = !self.recording();
        ui.add_enabled_ui(free, |ui| {
            ui.strong(tr("Görüntü", "Picture"));
            if self.screens.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    for (i, (_, _, w, h)) in self.screens.iter().enumerate() {
                        let name = format!("{} {} · {w}×{h}", tr("Ekran", "Screen"), i + 1);
                        if ui.selectable_label(self.s.screen == i, name).clicked() {
                            self.s.screen = i;
                            self.s.area = None;
                            self.preview = None;
                        }
                    }
                });
            }
            if let Some((_, _, sw, sh)) = self.screen() {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.s.area.is_none(), tr("Tüm ekran", "Whole screen"))
                        .clicked()
                    {
                        self.s.area = None;
                    }
                    if ui
                        .selectable_label(self.s.area.is_some(), tr("Bölge", "Area"))
                        .clicked()
                        && self.s.area.is_none()
                    {
                        self.s.area = Some(fit(Some([sw / 4, sh / 4, sw / 2, sh / 2]), (sw, sh)));
                    }
                });
                if let Some([x, y, w, h]) = &mut self.s.area {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        ui.add(DragValue::new(x).range(0..=sw - 32));
                        ui.add(DragValue::new(y).range(0..=sh - 32));
                        ui.label("·");
                        ui.add(DragValue::new(w).range(32..=sw));
                        ui.label("×");
                        ui.add(DragValue::new(h).range(32..=sh));
                    });
                    self.s.area = Some(fit(self.s.area, (sw, sh)));
                }
                ui.small(tr(
                    "Önizlemede sürükleyerek de bölge çizebilirsin.",
                    "You can also draw the area in the preview.",
                ));
            }
            Grid::new("picture").num_columns(2).show(ui, |ui| {
                ui.label(tr("Kare hızı", "Frame rate"));
                ui.horizontal(|ui| {
                    for fps in [24, 30, 60] {
                        ui.selectable_value(&mut self.s.fps, fps, fps.to_string());
                    }
                });
                ui.end_row();
                ui.label(tr("Boyut", "Size"));
                ui.horizontal(|ui| {
                    for (h, name) in [(0, tr("Aynı", "Same")), (1080, "1080p"), (720, "720p")] {
                        ui.selectable_value(&mut self.s.height, h, name);
                    }
                });
                ui.end_row();
                ui.label(tr("Kalite", "Quality"));
                ui.horizontal(|ui| {
                    for (i, name) in [
                        tr("Küçük", "Small"),
                        tr("Dengeli", "Balanced"),
                        tr("En iyi", "Best"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.selectable_value(&mut self.s.quality, i, name);
                    }
                });
                ui.end_row();
                ui.label(tr("Geri sayım", "Countdown"));
                ui.horizontal(|ui| {
                    for n in [0, 3, 5, 10] {
                        ui.selectable_value(&mut self.s.countdown, n, n.to_string());
                    }
                });
                ui.end_row();
                ui.label(tr("Dosya", "File"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.s.mkv, false, "MP4");
                    ui.selectable_value(&mut self.s.mkv, true, "MKV");
                });
                ui.end_row();
            });
            ui.checkbox(
                &mut self.s.pointer,
                tr("Fare imlecini göster", "Show the pointer"),
            );
            let best = self.encoder.lock().ok().and_then(|e| *e);
            if let Some(name) = best.filter(|e| *e != "libx264") {
                ui.checkbox(
                    &mut self.s.hardware,
                    tr("Ekran kartıyla kodla", "Encode on the graphics card"),
                )
                .on_hover_text(name);
            }
        });
        ui.separator();
        ui.strong(tr("Ses", "Sound"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.s.microphone, tr("Mikrofon", "Microphone"));
            if self.s.microphone {
                meter(ui, self.level[0]);
            }
        });
        ui.add_enabled_ui(free && self.s.microphone, |ui| {
            let name = self
                .s
                .device
                .clone()
                .unwrap_or(tr("Varsayılan", "Default").into());
            let before = self.s.device.clone();
            ComboBox::from_id_salt("microphone")
                .width(ui.available_width())
                .truncate()
                .selected_text(name)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.s.device, None, tr("Varsayılan", "Default"));
                    for m in &self.microphones {
                        ui.selectable_value(&mut self.s.device, Some(m.clone()), m);
                    }
                });
            if before != self.s.device {
                self.microphone = None;
            }
        });
        // FFmpeg records it on Linux, where it cannot be changed on the way.
        if cfg!(windows) || cfg!(target_os = "linux") {
            ui.add_enabled_ui(free || cfg!(windows), |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(
                        &mut self.s.computer,
                        tr("Bilgisayarın sesi", "Computer sound"),
                    );
                    if self.s.computer && cfg!(windows) {
                        meter(ui, self.level[1]);
                    }
                });
            });
        } else {
            ui.small(tr(
                "macOS’ta bilgisayarın sesi kaydedilemiyor.",
                "On macOS the computer’s own sound cannot be recorded.",
            ));
        }
        ui.separator();
        ui.add_enabled_ui(free, |ui| {
            ui.strong(tr("Kamera", "Camera"));
            let list = self.cameras.lock().ok().and_then(|c| c.clone());
            let chosen = self.s.camera.clone().unwrap_or(tr("Kapalı", "Off").into());
            ComboBox::from_id_salt("camera")
                .width(ui.available_width())
                .truncate()
                .selected_text(chosen)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.s.camera, None, tr("Kapalı", "Off"));
                    for c in list.iter().flatten() {
                        ui.selectable_value(&mut self.s.camera, Some(c.clone()), c);
                    }
                });
            if self.s.camera.is_some() {
                ui.horizontal(|ui| {
                    for (i, name) in ["↖", "↗", "↙", "↘"].into_iter().enumerate() {
                        ui.selectable_value(&mut self.s.corner, i, name);
                    }
                    ui.add(Slider::new(&mut self.s.camera_size, 10..=45).suffix("%"));
                });
            }
            ui.separator();
            let dir = self.s.folder.clone().unwrap_or_else(media::videos_dir);
            ui.horizontal(|ui| {
                if ui.button(tr("Klasör…", "Folder…")).clicked()
                    && let Some(d) = rfd::FileDialog::new().set_directory(&dir).pick_folder()
                {
                    self.s.folder = Some(d);
                }
                ui.add(Label::new(RichText::new(dir.to_string_lossy()).small()).truncate());
            });
        });
    }
    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding = vec2(18., 10.);
            let big = |text: &str, fill: Color32| {
                Button::new(RichText::new(text).size(16.).color(Color32::WHITE)).fill(fill)
            };
            let length = match &self.state {
                State::Running(s) | State::Pausing(s, _) => Some(s.length()),
                _ => None,
            };
            match &self.state {
                State::Idle | State::Counting(_) => {
                    let text = if self.recording() {
                        tr("Vazgeç", "Cancel")
                    } else {
                        tr("⏺ Kaydı başlat", "⏺ Start recording")
                    };
                    if ui.add(big(text, RED)).clicked() {
                        self.toggle(ui.ctx());
                    }
                }
                State::Running(_) => {
                    if ui.add(big(tr("⏹ Bitir", "⏹ Stop"), RED)).clicked() {
                        self.stop(ui.ctx());
                    } else if ui
                        .add(big(tr("⏸ Duraklat", "⏸ Pause"), Color32::from_gray(70)))
                        .clicked()
                    {
                        self.pause(ui.ctx());
                    }
                }
                State::Pausing(_, done) => {
                    // Nothing more can come from it once the stretch is complete.
                    let ready = matches!(
                        done.try_recv(),
                        Err(std::sync::mpsc::TryRecvError::Disconnected)
                    );
                    if ui.add(big(tr("⏹ Bitir", "⏹ Stop"), RED)).clicked() {
                        self.stop(ui.ctx());
                    } else if ui
                        .add_enabled(
                            ready,
                            big(tr("⏺ Sürdür", "⏺ Resume"), Color32::from_gray(70)),
                        )
                        .clicked()
                        && let Some(tools) = self.gate.tools()
                    {
                        let ears = self.ears();
                        if let State::Pausing(mut s, _) =
                            std::mem::replace(&mut self.state, State::Idle)
                        {
                            match s.resume(&tools, ears) {
                                Ok(()) => self.state = State::Running(s),
                                Err(e) => {
                                    self.error = Some(e.to_string());
                                    self.state = State::Running(s);
                                    self.stop(ui.ctx());
                                }
                            }
                        }
                    }
                }
                State::Saving(_) => {
                    ui.spinner();
                    ui.label(tr("Kaydediliyor…", "Saving…"));
                }
            }
            if let Some(length) = length {
                ui.label(
                    RichText::new(media::clock(length.as_secs_f64()))
                        .size(22.)
                        .monospace(),
                );
                if matches!(self.state, State::Running(_)) {
                    let on = ui.input(|i| i.time).fract() < 0.6;
                    ui.label(RichText::new("⏺").color(if on { RED } else { Color32::TRANSPARENT }));
                }
            }
            if let Some(path) = self.last.clone() {
                ui.spacing_mut().button_padding = vec2(10., 6.);
                ui.label(format!(
                    "✔ {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ));
                let mut done = Ok(());
                if ui.button(tr("İzle", "Play")).clicked() {
                    done = common::open_with("player", &path);
                }
                if ui.button(tr("Düzenle", "Edit")).clicked() {
                    done = common::open_with("cut", &path);
                }
                if ui.button(tr("Klasörde göster", "Show in folder")).clicked() {
                    done = common::reveal(&path);
                }
                if let Err(e) = done {
                    self.error = Some(e.to_string());
                }
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }
}
fn meter(ui: &mut Ui, level: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 3., Color32::from_gray(60));
    // In decibels, as the ear hears it: -50 to 0.
    let part = (1. + 20. * level.max(1e-4).log10() / 50.).clamp(0., 1.);
    let color = if part > 0.95 {
        RED
    } else {
        Color32::from_rgb(86, 190, 120)
    };
    p.rect_filled(r.with_max_x(r.min.x + r.width() * part), 3., color);
}
impl eframe::App for Recorder {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        #[cfg(windows)]
        if ctx.cumulative_frame_nr() == 2
            && let Some(window) = common::own_window()
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
            };
            unsafe { SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) };
        }
        self.watch(ctx);
        if self.gate.tools().is_none() {
            CentralPanel::default().show(ctx, |ui| self.gate.ask(ui));
            return;
        }
        // Closing in the middle keeps what has been recorded.
        if ctx.input(|i| i.viewport().close_requested()) && self.recording() {
            self.stop(ctx);
            if self.recording() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
        TopBottomPanel::bottom("controls")
            .frame(Frame::side_top_panel(&ctx.style()).inner_margin(14.))
            .show(ctx, |ui| self.controls(ui));
        SidePanel::right("options")
            .exact_width(286.)
            .resizable(false)
            .frame(Frame::side_top_panel(&ctx.style()).inner_margin(12.))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.options(ui))
            });
        CentralPanel::default().show(ctx, |ui| self.stage(ui));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn areas_stay_on_the_screen() {
        assert_eq!(fit(None, (1367, 769)), [0, 0, 1366, 768]);
        assert_eq!(
            fit(Some([1900, -5, 500, 101]), (1920, 1080)),
            [1888, 0, 32, 100]
        );
    }
    #[test]
    fn arguments_for_each_system() {
        let s = Settings {
            area: Some([10, 20, 400, 300]),
            camera: Some("C".into()),
            computer: true,
            ..Settings::default()
        };
        let (a, screen) = arguments(&s, (-1920, 0, 1920, 1080), "libx264", "windows");
        let a = a.join(" ");
        assert_eq!(screen, 1);
        assert!(
            a.contains("-offset_x -1910 -offset_y 20 -video_size 400x300 -i desktop"),
            "{a}"
        );
        assert!(
            a.contains("-i video=C")
                && a.contains("[s][c]overlay=W-w-8:H-h-8")
                && a.contains("-map 2:a"),
            "{a}"
        );
        let (a, _) = arguments(&s, (0, 0, 1920, 1080), "h264_videotoolbox", "macos");
        assert!(a.join(" ").contains("crop=400:300:10:20"));
        let (a, _) = arguments(&s, (0, 0, 1920, 1080), "libx264", "linux");
        assert!(a.join(" ").contains("[3:a][1:a]amix"));
    }
    #[test]
    fn lists_of_cameras() {
        let windows = "[dshow @ 01] \"HD Webcam\" (video)\n[dshow @ 01]   Alternative name \"@device\"\n[dshow @ 01] \"Mic\" (audio)";
        assert_eq!(camera_names(windows), ["HD Webcam"]);
        let mac = "[AVFoundation indev @ 0x1] AVFoundation video devices:\n[AVFoundation indev @ 0x1] [0] FaceTime HD\n[AVFoundation indev @ 0x1] [1] Capture screen 0\n[AVFoundation indev @ 0x1] AVFoundation audio devices:\n[AVFoundation indev @ 0x1] [0] Mic";
        assert_eq!(camera_names(mac), ["FaceTime HD"]);
    }
    /// Records this computer's screen the way the window does. Only where a screen is known to be there.
    #[test]
    fn records_the_screen() -> Result<()> {
        if std::env::var_os("REMINOTE_TEST_SCREEN").is_none() {
            return Ok(());
        }
        let tools = Tools::find().ok_or("no FFmpeg")?;
        let screen = *common::screens().first().ok_or("no screen")?;
        let settings = Settings {
            computer: false,
            height: 480,
            ..Settings::default()
        };
        let encoder = encoder(&tools);
        let (arguments, screen) = arguments(&settings, screen, encoder, std::env::consts::OS);
        let to = std::env::temp_dir().join(format!("reminote-screen-{}.mp4", std::process::id()));
        let mut s = Session {
            to,
            parts: vec![],
            take: None,
            before: Duration::ZERO,
            arguments,
            screen,
        };
        s.resume(&tools, vec![])?;
        let since = Instant::now();
        while s.length() < Duration::from_secs(3) {
            if since.elapsed().as_secs() > 30 {
                return Err(s.take.take().ok_or("no take")?.complaint().into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        s.take.take().ok_or("no take")?.finish()?;
        join(&tools, &s.parts, &s.to)?;
        let info = media::probe(&tools, &s.to.to_string_lossy())?;
        println!("{encoder} {info:?}");
        assert!(info.duration > 2. && info.height == 480 && info.audio.len() == 1);
        std::fs::remove_file(&s.to)?;
        Ok(())
    }
    /// Takes two stretches of a test picture with silence and joins them.
    #[test]
    fn records_and_joins() -> Result<()> {
        let Some(tools) = Tools::find() else {
            return Ok(());
        };
        let dir = std::env::temp_dir().join(format!("reminote it's {}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let arguments: Vec<String> = "-re -f lavfi -i testsrc=s=128x96:r=30 -probesize 32 -f s16le -ar 48000 -ac 2 -i {sound} -map 0:v -map 1:a -c:v libx264 -pix_fmt yuv420p -c:a aac -f matroska"
            .split(' ').map(Into::into).collect();
        let mut s = Session {
            to: dir.join("a.mp4"),
            parts: vec![],
            take: None,
            before: Duration::ZERO,
            arguments,
            screen: 0,
        };
        for _ in 0..2 {
            s.resume(&tools, vec![])?;
            let since = Instant::now();
            while s.length() < Duration::from_millis(1000) && since.elapsed().as_secs() < 20 {
                std::thread::sleep(Duration::from_millis(5));
            }
            s.take.take().ok_or("no take")?.finish()?;
        }
        join(&tools, &s.parts, &s.to)?;
        let info = media::probe(&tools, &s.to.to_string_lossy())?;
        // Newer versions hand out the first half second of a test picture at once, in both stretches.
        assert!((1.7..3.6).contains(&info.duration), "{info:?}");
        assert!(info.video && info.audio.len() == 1);
        assert_eq!(std::fs::read_dir(&dir)?.count(), 1);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
