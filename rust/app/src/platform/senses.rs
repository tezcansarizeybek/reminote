//! The microphone, the camera and the models of this computer (rust/local).
use super::data_dir;
use crate::language::either;
use cpal::{
    FromSample, Sample, SampleFormat,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use image::{GrayImage, ImageFormat};
use nokhwa::{
    pixel_format::RgbFormat,
    utils::{CameraIndex, RequestedFormat, RequestedFormatType, Resolution},
};
use reminote_local::{
    fetch::{self, Package},
    pages::Document,
    picture::{self, FINDER, READER, Reader},
    speech::{self, Listener},
};
use std::{
    fs,
    io::Cursor,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

fn models() -> PathBuf {
    data_dir().join("models")
}
/// Megabytes that are fetched before the first use.
pub fn missing(speech: bool) -> u64 {
    fetch::missing(packages(speech), &models())
}
fn packages(speech: bool) -> &'static [Package] {
    if speech {
        fetch::SPEECH
    } else {
        fetch::PICTURE
    }
}
async fn ready(speech: bool, progress: impl Fn(f64)) -> Result<(), String> {
    if missing(speech) == 0 {
        return Ok(());
    }
    fetch::fetch(packages(speech), &models(), progress)
        .await
        .map_err(|e| {
            format!(
                "{} {e}",
                either("Model indirilemedi.", "The model could not be fetched.")
            )
        })
}
fn load<const N: usize>(names: [&str; N]) -> Result<[Vec<u8>; N], String> {
    let mut all = [const { vec![] }; N];
    for (to, name) in all.iter_mut().zip(names) {
        *to = fs::read(models().join(name)).map_err(|e| e.to_string())?;
    }
    Ok(all)
}
async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}
/// What a picture or a scanned PDF says.
pub async fn read_picture(bytes: Vec<u8>, progress: impl Fn(f64)) -> Result<String, String> {
    ready(false, progress).await?;
    // Small and quickly loaded: nothing of it stays in the memory.
    aside(move || {
        let [finder, reader] = load([FINDER, READER])?;
        let reader = Reader::new(finder, reader)?;
        if bytes.starts_with(b"%PDF") {
            return reader.pages(&Document::open(bytes).ok_or("PDF")?);
        }
        Ok(picture::text(reader.lines(&picture::open(&bytes)?)?))
    })
    .await
}
pub async fn sound_of(bytes: Vec<u8>, ending: String) -> Result<Vec<f32>, String> {
    aside(move || speech::open(bytes, &ending)).await
}
/// Loading it takes seconds, so it stays until [`forget_listener`].
static LISTENER: Mutex<Option<Arc<Listener>>> = Mutex::new(None);

pub async fn write_down(
    sound: Vec<f32>,
    language: String,
    progress: impl Fn(f64),
) -> Result<String, String> {
    ready(true, progress).await?;
    aside(move || {
        let listener = {
            let mut kept = LISTENER.lock().unwrap_or_else(|e| e.into_inner());
            if kept.is_none() {
                let names = [
                    "base-encoder.int8.onnx",
                    "base-decoder.int8.onnx",
                    "base-tokens.txt",
                ];
                let [encoder, decoder, words] = load(names)?;
                let words = String::from_utf8_lossy(&words);
                *kept = Some(Arc::new(Listener::new(encoder, decoder, &words)?));
            }
            kept.clone().ok_or("No model")?
        };
        listener.write(&sound, &language)
    })
    .await
}
pub fn forget_listener() {
    *LISTENER.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn no_microphone() -> String {
    either(
        "Mikrofon açılamadı. Bağlı olduğunu ve uygulamaya izin verildiğini kontrol et.",
        "The microphone could not be opened. Check that it is connected and that the app may use it.",
    )
}
/// What the computer hears, for as long as it is kept.
pub struct Microphone {
    heard: Receiver<Vec<f32>>,
    _open: Sender<()>,
}
impl Microphone {
    pub async fn start() -> Result<Self, String> {
        let (open, closed) = channel::<()>();
        let (told, answer) = channel();
        let (to, heard) = channel();
        // The stream cannot leave the thread it was made on.
        std::thread::spawn(move || {
            let stream = listen(to);
            let _ = told.send(stream.is_some());
            if stream.is_some() {
                let _ = closed.recv();
            }
        });
        let works = aside(move || answer.recv().map_err(|e| e.to_string())).await;
        if works == Ok(true) {
            Ok(Self { heard, _open: open })
        } else {
            Err(no_microphone())
        }
    }
    /// What was heard since the last time, as the model wants it.
    pub fn take(&mut self) -> Vec<f32> {
        self.heard.try_iter().flatten().collect()
    }
}
fn listen(to: Sender<Vec<f32>>) -> Option<cpal::Stream> {
    let device = cpal::default_host().default_input_device()?;
    let config = device.default_input_config().ok()?;
    let (channels, rate) = (config.channels() as usize, config.sample_rate() as usize);
    let format = config.sample_format();
    let config = config.config();
    fn open<T: cpal::SizedSample>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        (channels, rate): (usize, usize),
        to: Sender<Vec<f32>>,
    ) -> Option<cpal::Stream>
    where
        f32: FromSample<T>,
    {
        // Gathered for a fifth of a second: a few samples at a time cannot be brought to another rate well.
        let mut gathered = vec![];
        let hear = move |data: &[T], _: &_| {
            gathered.extend(data.iter().map(|s| f32::from_sample(*s)));
            if gathered.len() >= rate * channels / 5 {
                let sound = std::mem::take(&mut gathered);
                let _ = to.send(speech::resample(&sound, channels, rate));
            }
        };
        device.build_input_stream(config, hear, |_| {}, None).ok()
    }
    let shape = (channels, rate);
    let stream = match format {
        SampleFormat::F32 => open::<f32>(&device, config, shape, to),
        SampleFormat::I16 => open::<i16>(&device, config, shape, to),
        SampleFormat::I32 => open::<i32>(&device, config, shape, to),
        SampleFormat::U16 => open::<u16>(&device, config, shape, to),
        SampleFormat::U8 => open::<u8>(&device, config, shape, to),
        _ => None,
    }?;
    stream.play().ok()?;
    Some(stream)
}

/// What the camera sees: the picture to look for a code in, and a small one to aim by, as its address.
pub type Seen = (GrayImage, String);
pub struct Camera {
    seen: Arc<Mutex<Option<Seen>>>,
    _open: Sender<()>,
}
impl Camera {
    pub async fn start() -> Result<Self, String> {
        let (open, closed) = channel::<()>();
        let (told, answer) = channel();
        let seen = Arc::new(Mutex::new(None));
        let to = seen.clone();
        std::thread::spawn(move || {
            let camera = camera();
            let _ = told.send(camera.is_some());
            let Some(mut camera) = camera else { return };
            let mut last = Instant::now();
            while closed.try_recv() != Err(std::sync::mpsc::TryRecvError::Disconnected) {
                // Every frame is taken, or the next one would be an old one; four a second are enough to look at.
                let Ok(frame) = camera.frame() else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                if last.elapsed() < Duration::from_millis(250) {
                    continue;
                }
                last = Instant::now();
                let Some(picture) = frame
                    .decode_image::<RgbFormat>()
                    .ok()
                    .and_then(|p| {
                        let (w, h) = p.dimensions();
                        image::RgbImage::from_raw(w, h, p.into_raw())
                    })
                    .map(image::DynamicImage::from)
                else {
                    continue;
                };
                let small = address(&picture.thumbnail(360, 360));
                *to.lock().unwrap_or_else(|e| e.into_inner()) =
                    small.map(|s| (picture.into_luma8(), s));
            }
            let _ = camera.stop_stream();
        });
        let works = aside(move || answer.recv().map_err(|e| e.to_string())).await;
        if works == Ok(true) {
            Ok(Self { seen, _open: open })
        } else {
            Err(either(
                "Kamera açılamadı. Bağlı olduğunu ve uygulamaya izin verildiğini kontrol et.",
                "The camera could not be opened. Check that it is connected and that the app may use it.",
            ))
        }
    }
    /// The newest picture, once.
    pub fn look(&mut self) -> Option<Seen> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}
fn camera() -> Option<nokhwa::Camera> {
    let near = RequestedFormat::new::<RgbFormat>(RequestedFormatType::HighestResolution(
        Resolution::new(1280, 720),
    ));
    let any = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
    let mut camera = nokhwa::Camera::new(CameraIndex::Index(0), near)
        .or_else(|_| nokhwa::Camera::new(CameraIndex::Index(0), any))
        .ok()?;
    camera.open_stream().ok()?;
    Some(camera)
}
fn address(picture: &image::DynamicImage) -> Option<String> {
    use base64::{Engine, prelude::BASE64_STANDARD};
    let mut out = Cursor::new(vec![]);
    picture.write_to(&mut out, ImageFormat::Jpeg).ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        BASE64_STANDARD.encode(out.into_inner())
    ))
}
