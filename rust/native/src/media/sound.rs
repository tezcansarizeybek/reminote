//! The loudspeaker, and the microphone for recordings.
use crate::common::Result;
use cpal::{
    FromSample, Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
    },
};

/// Sound on its way to the loudspeaker: stereo samples at the speaker's rate.
#[derive(Default)]
pub struct Queue {
    pub samples: Mutex<VecDeque<f32>>,
    /// Frames heard since the queue was made.
    pub played: AtomicU64,
    pub paused: AtomicBool,
    volume: AtomicU32,
}
impl Queue {
    pub fn set_volume(&self, v: f32) {
        self.volume.store(v.to_bits(), Relaxed);
    }
    /// Writes the next frames into what the sound card asks for.
    fn fill<T: SizedSample + FromSample<f32>>(&self, out: &mut [T], channels: usize) {
        out.fill(T::from_sample(0.));
        if self.paused.load(Relaxed) {
            return;
        }
        let volume = f32::from_bits(self.volume.load(Relaxed));
        let Ok(mut samples) = self.samples.lock() else {
            return;
        };
        let mut heard = 0;
        for frame in out.chunks_mut(channels) {
            if samples.len() < 2 {
                break;
            }
            let (l, r) = (
                samples.pop_front().unwrap_or_default() * volume,
                samples.pop_front().unwrap_or_default() * volume,
            );
            if channels == 1 {
                frame[0] = T::from_sample(((l + r) / 2.).clamp(-1., 1.));
            } else {
                frame[0] = T::from_sample(l.clamp(-1., 1.));
                frame[1] = T::from_sample(r.clamp(-1., 1.));
            }
            heard += 1;
        }
        self.played.fetch_add(heard, Relaxed);
    }
}
pub struct Speaker {
    pub rate: u32,
    queue: Arc<Mutex<Arc<Queue>>>,
    broken: Arc<AtomicBool>,
    _stream: cpal::Stream,
}
impl Speaker {
    pub fn open() -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No sound device")?;
        let config = device.default_output_config()?;
        let (format, config) = (config.sample_format(), config.config());
        let queue = Arc::new(Mutex::new(Arc::new(Queue::default())));
        let broken = Arc::new(AtomicBool::new(false));
        let (from, lost) = (queue.clone(), broken.clone());
        let stream = match format {
            SampleFormat::F32 => output::<f32>(&device, config, from, lost),
            SampleFormat::I16 => output::<i16>(&device, config, from, lost),
            SampleFormat::I32 => output::<i32>(&device, config, from, lost),
            SampleFormat::U8 => output::<u8>(&device, config, from, lost),
            other => Err(format!("Sound format {other}").into()),
        }?;
        stream.play()?;
        Ok(Self {
            rate: config.sample_rate,
            queue,
            broken,
            _stream: stream,
        })
    }
    /// The device is gone, as when headphones are pulled out.
    pub fn broken(&self) -> bool {
        self.broken.load(Relaxed)
    }
    /// Plays from this queue from now on.
    pub fn take(&self, queue: Arc<Queue>) {
        if let Ok(mut q) = self.queue.lock() {
            *q = queue;
        }
    }
}
fn fatal(e: &cpal::Error) -> bool {
    !matches!(
        e.kind(),
        cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied
    )
}
fn output<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    queue: Arc<Mutex<Arc<Queue>>>,
    broken: Arc<AtomicBool>,
) -> Result<cpal::Stream> {
    let channels = config.channels as usize;
    Ok(device.build_output_stream(
        config,
        move |out: &mut [T], _: &_| match queue.lock() {
            Ok(q) => q.fill(out, channels),
            Err(_) => out.fill(T::from_sample(0.)),
        },
        move |e| broken.store(broken.load(Relaxed) || fatal(&e), Relaxed),
        None,
    )?)
}

/// What a recording hears: a microphone, or on Windows everything the computer plays.
pub struct Ear {
    heard: Arc<Mutex<Heard>>,
    _stream: cpal::Stream,
}
#[derive(Default)]
struct Heard {
    /// Stereo at 48 kHz.
    samples: VecDeque<f32>,
    level: f32,
    /// Where between two incoming frames the next outgoing one lies.
    at: f64,
    last: [f32; 2],
    /// Enough has gathered to be read without gaps.
    flowing: bool,
}
pub const RATE: u32 = 48_000;
impl Heard {
    fn push(&mut self, l: f32, r: f32, step: f64) {
        // Linear between the frames: plain, and enough for a voice and for 44.1 against 48 kHz.
        while self.at < 1. {
            let t = self.at as f32;
            self.samples
                .push_back(self.last[0] + (l - self.last[0]) * t);
            self.samples
                .push_back(self.last[1] + (r - self.last[1]) * t);
            self.at += step;
        }
        self.at -= 1.;
        self.last = [l, r];
        self.level = self.level.max(l.abs()).max(r.abs());
        // Nobody reads, or the two clocks differ: the newest sound counts.
        if self.samples.len() > RATE as usize {
            self.samples.drain(..RATE as usize * 4 / 5);
        }
    }
}
/// The names of the microphones.
pub fn microphones() -> Vec<String> {
    cpal::default_host()
        .input_devices()
        .into_iter()
        .flatten()
        .filter_map(|d| Some(d.description().ok()?.name().to_owned()))
        .collect()
}
impl Ear {
    /// The microphone of this name, or the usual one.
    pub fn microphone(name: Option<&str>) -> Result<Self> {
        let host = cpal::default_host();
        let wanted = name.and_then(|name| {
            host.input_devices()
                .ok()?
                .find(|d| d.description().is_ok_and(|d| d.name() == name))
        });
        let device = wanted
            .or_else(|| host.default_input_device())
            .ok_or("No microphone")?;
        let config = device.default_input_config()?;
        Self::open(&device, config)
    }
    /// What the computer plays. Windows gives it when a loudspeaker is opened as an input.
    #[cfg(windows)]
    pub fn computer() -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No sound device")?;
        let config = device.default_output_config()?;
        Self::open(&device, config)
    }
    fn open(device: &cpal::Device, config: cpal::SupportedStreamConfig) -> Result<Self> {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let (format, config, to) = (config.sample_format(), config.config(), heard.clone());
        let stream = match format {
            SampleFormat::F32 => input::<f32>(device, config, to),
            SampleFormat::I16 => input::<i16>(device, config, to),
            SampleFormat::I32 => input::<i32>(device, config, to),
            SampleFormat::U8 => input::<u8>(device, config, to),
            other => Err(format!("Sound format {other}").into()),
        }?;
        stream.play()?;
        Ok(Self {
            heard,
            _stream: stream,
        })
    }
    pub fn reader(&self) -> Reader {
        Reader(self.heard.clone())
    }
    /// The loudest sample since the last call.
    pub fn level(&self) -> f32 {
        self.heard
            .lock()
            .map_or(0., |mut h| std::mem::take(&mut h.level))
    }
}
/// The side of an [`Ear`] that may live in another thread.
pub struct Reader(Arc<Mutex<Heard>>);
impl Reader {
    /// Forgets what was said before the recording began.
    pub fn clear(&self) {
        if let Ok(mut h) = self.0.lock() {
            h.samples.clear();
            h.flowing = false;
        }
    }
    /// Adds the next samples to `out`; silence where there are none yet.
    pub fn mix(&self, out: &mut [f32]) {
        let Ok(mut h) = self.0.lock() else { return };
        // 50 ms in hand carry over the card's irregular deliveries.
        if !h.flowing {
            h.flowing = h.samples.len() >= out.len() + RATE as usize / 10;
        }
        if h.flowing && h.samples.len() < out.len() {
            h.flowing = false;
        }
        if h.flowing {
            let count = out.len();
            out.iter_mut()
                .zip(h.samples.drain(..count))
                .for_each(|(o, s)| *o += s);
        }
    }
}
fn input<T: SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    to: Arc<Mutex<Heard>>,
) -> Result<cpal::Stream>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let step = config.sample_rate as f64 / RATE as f64;
    Ok(device.build_input_stream(
        config,
        move |data: &[T], _: &_| {
            let Ok(mut h) = to.lock() else { return };
            for frame in data.chunks(channels) {
                let l = f32::from_sample(frame[0]);
                let r = frame.get(1).map_or(l, |r| f32::from_sample(*r));
                h.push(l, r, step);
            }
        },
        |e| eprintln!("sound: {e}"),
        None,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_are_brought_to_48k() {
        for rate in [44_100u32, 48_000, 96_000] {
            let mut h = Heard::default();
            (0..rate / 4).for_each(|_| h.push(0.5, -0.5, rate as f64 / RATE as f64));
            let frames = h.samples.len() as f64 / 2.;
            assert!((frames - 12_000.).abs() < 3., "{rate}: {frames}");
            assert_eq!(h.samples[2000], 0.5);
        }
    }
    #[test]
    fn pause_and_volume() {
        let q = Queue::default();
        q.set_volume(0.5);
        q.samples.lock().unwrap().extend([1.0f32, 1., 0.5, 0.5]);
        q.paused.store(true, Relaxed);
        let mut out = [9.0f32; 6];
        q.fill(&mut out, 2);
        assert_eq!((out, q.played.load(Relaxed)), ([0.; 6], 0));
        q.paused.store(false, Relaxed);
        q.fill(&mut out, 2);
        assert_eq!(
            (out, q.played.load(Relaxed)),
            ([0.5, 0.5, 0.25, 0.25, 0., 0.], 2)
        );
    }
}
