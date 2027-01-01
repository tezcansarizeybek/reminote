//! Plays what one or two FFmpeg processes decode. To jump, a new one is made.
use super::{
    Tools,
    sound::{Queue, Speaker},
};
use crate::common::Result;
use eframe::egui;
use std::{
    ffi::OsString,
    io::Read,
    process::{Child, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
    time::{Duration, Instant},
};

/// What to decode: FFmpeg's arguments up to the output, which is added here.
pub struct Source {
    pub video: Option<Picture>,
    pub sound: Option<Vec<OsString>>,
}
pub struct Picture {
    pub arguments: Vec<OsString>,
    pub size: [u32; 2],
    /// Frames for each second of the film.
    pub fps: f64,
}
pub struct Frame {
    pub at: f64,
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
}
impl Frame {
    pub fn image(&self) -> egui::ColorImage {
        let [w, h] = self.size.map(|n| n as usize);
        egui::ColorImage::from_rgba_premultiplied([w, h], &self.pixels)
    }
}
/// Kills its process when it goes.
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub struct Playback {
    _processes: Vec<Process>,
    frames: Option<Receiver<Frame>>,
    next: Option<Frame>,
    queue: Option<Arc<Queue>>,
    rate: f64,
    /// All sound has been decoded.
    silent: Arc<AtomicBool>,
    gone: Arc<AtomicBool>,
    start: f64,
    speed: f64,
    time: f64,
    ticked: Instant,
    going: bool,
    pub playing: bool,
    /// The first frame is shown even while paused.
    shown: bool,
}
impl Drop for Playback {
    fn drop(&mut self) {
        self.gone.store(true, Relaxed);
    }
}
impl Playback {
    pub fn new(
        tools: &Tools,
        source: Source,
        speaker: Option<&Speaker>,
        start: f64,
        speed: f64,
        playing: bool,
    ) -> Result<Self> {
        let (gone, silent) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(true)),
        );
        let mut processes = vec![];
        let mut run = |arguments: Vec<OsString>, output: &[&str]| -> Result<_> {
            let mut child = tools
                .run()
                .args(["-loglevel", "error", "-nostdin"])
                .args(arguments)
                .args(output)
                .arg("pipe:1")
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            let out = child.stdout.take().ok_or("No pipe")?;
            processes.push(Process(child));
            Ok(out)
        };
        let frames = match source.video {
            Some(p) => {
                let mut out = run(
                    p.arguments,
                    &["-an", "-sn", "-f", "rawvideo", "-pix_fmt", "rgba"],
                )?;
                let (to, frames) = sync_channel(3);
                std::thread::spawn(move || {
                    let bytes = p.size[0] as usize * p.size[1] as usize * 4;
                    for n in 0u64.. {
                        let mut pixels = vec![0; bytes];
                        if out.read_exact(&mut pixels).is_err()
                            || to
                                .send(Frame {
                                    at: start + n as f64 / p.fps,
                                    size: p.size,
                                    pixels,
                                })
                                .is_err()
                        {
                            return;
                        }
                    }
                });
                Some(frames)
            }
            None => None,
        };
        let queue = match (source.sound, speaker) {
            (Some(arguments), Some(speaker)) => {
                let rate = speaker.rate.to_string();
                let mut out = run(
                    arguments,
                    &["-vn", "-sn", "-f", "f32le", "-ac", "2", "-ar", &rate],
                )?;
                let queue = Arc::new(Queue::default());
                queue.paused.store(true, Relaxed);
                queue.set_volume(1.);
                speaker.take(queue.clone());
                silent.store(false, Relaxed);
                let (to, gone, silent, most) = (
                    queue.clone(),
                    gone.clone(),
                    silent.clone(),
                    speaker.rate as usize,
                );
                std::thread::spawn(move || {
                    let mut block = [0u8; 8192];
                    while !gone.load(Relaxed) {
                        // Half a second ahead is enough.
                        if to.samples.lock().is_ok_and(|s| s.len() > most) {
                            std::thread::sleep(Duration::from_millis(8));
                            continue;
                        }
                        if out.read_exact(&mut block).is_err() {
                            break;
                        }
                        let Ok(mut samples) = to.samples.lock() else {
                            break;
                        };
                        samples.extend(
                            block
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                        );
                    }
                    silent.store(true, Relaxed);
                });
                Some(queue)
            }
            _ => None,
        };
        Ok(Self {
            _processes: processes,
            frames,
            next: None,
            queue,
            rate: speaker.map_or(1., |s| s.rate as f64),
            silent,
            gone,
            start,
            speed,
            time: start,
            ticked: Instant::now(),
            going: false,
            playing,
            shown: false,
        })
    }
    pub fn time(&self) -> f64 {
        self.time
    }
    pub fn set_volume(&self, v: f32) {
        if let Some(q) = &self.queue {
            q.set_volume(v);
        }
    }
    fn waiting(&self) -> usize {
        self.queue
            .as_ref()
            .and_then(|q| Some(q.samples.lock().ok()?.len()))
            .unwrap_or(0)
    }
    fn fetch(&mut self) {
        if self.next.is_none()
            && let Some(frames) = &self.frames
        {
            match frames.try_recv() {
                Ok(f) => self.next = Some(f),
                Err(TryRecvError::Disconnected) => self.frames = None,
                Err(TryRecvError::Empty) => {}
            }
        }
    }
    /// The next picture on its own, while paused.
    pub fn step(&mut self) -> Option<Frame> {
        self.fetch();
        let f = self.next.take()?;
        self.time = f.at;
        Some(f)
    }
    /// Moves the clock on and returns the picture that is due, if it is a new one.
    pub fn tick(&mut self, ctx: &egui::Context) -> Option<Frame> {
        let passed = self.ticked.elapsed().as_secs_f64();
        self.ticked = Instant::now();
        self.fetch();
        let heard = self.silent.load(Relaxed) || self.waiting() as f64 > self.rate * 0.1;
        if !self.shown {
            if self.next.is_none() && self.frames.is_some() {
                ctx.request_repaint_after(Duration::from_millis(8));
                return None;
            }
            self.shown = true;
            if let Some(f) = self.next.take() {
                ctx.request_repaint();
                return Some(f);
            }
        }
        // Picture and sound begin together.
        self.going = self.playing && (self.going || heard);
        if let Some(q) = &self.queue {
            q.paused.store(!self.going, Relaxed);
        }
        if !self.playing {
            return None;
        }
        ctx.request_repaint();
        if !self.going {
            return None;
        }
        self.time += passed.min(0.25) * self.speed;
        // The sound card's clock is the one that counts; the picture follows it gently.
        if let Some(q) = &self.queue
            && !(self.silent.load(Relaxed) && self.waiting() < 2)
        {
            let sound = self.start + q.played.load(Relaxed) as f64 / self.rate * self.speed;
            let off = sound - self.time;
            self.time += if off.abs() > 0.3 { off } else { off * 0.05 };
        }
        let mut due = None;
        loop {
            self.fetch();
            match &self.next {
                Some(f) if f.at <= self.time => due = self.next.take(),
                _ => break,
            }
        }
        due
    }
    /// Everything has been shown and heard.
    pub fn over(&self) -> bool {
        self.shown
            && self.frames.is_none()
            && self.next.is_none()
            && self.silent.load(Relaxed)
            && self.waiting() < 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plays_frames_in_time() {
        let Some(tools) = Tools::find() else { return };
        let source = Source {
            video: Some(Picture {
                arguments: ["-f", "lavfi", "-i", "testsrc=s=64x48:r=20:d=0.5"]
                    .map(Into::into)
                    .into(),
                size: [64, 48],
                fps: 20.,
            }),
            sound: None,
        };
        let mut p = Playback::new(&tools, source, None, 10., 1., true).unwrap();
        let (ctx, begun) = (egui::Context::default(), Instant::now());
        let mut times = vec![];
        while !p.over() && begun.elapsed().as_secs() < 20 {
            times.extend(p.tick(&ctx).map(|f| f.at));
            std::thread::sleep(Duration::from_millis(4));
        }
        assert!(p.over());
        assert_eq!(times.first(), Some(&10.));
        assert!((times.last().unwrap() - 10.45).abs() < 0.001, "{times:?}");
        assert!(times.is_sorted() && times.len() > 5);
    }
}
