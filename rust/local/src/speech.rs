//! What was said, written down by OpenAI's Whisper (MIT) in the form k2-fsa/sherpa-onnx exports it.
use crate::cuts::{RATE, is_quiet};
use base64::{Engine, prelude::BASE64_STANDARD};
use rten::{Model, ValueOrView};
use rten_tensor::{NdTensor, Tensor, prelude::*};
use rustfft::{FftPlanner, num_complex::Complex};
use std::io::Cursor;

/// What the model hears at once.
const WINDOW: usize = 30 * RATE;
const HOP: usize = 160;
const FFT: usize = 400;
const BANDS: usize = 80;
const FRAMES: usize = WINDOW / HOP;
/// Longest text of one piece, and the room the model has for it.
const LONGEST: usize = 220;
const ROOM: usize = 448;

const END: usize = 50257;
const START: i32 = 50258;
const WRITE: i32 = 50359;
const SILENCE: usize = 50362;
const NO_TIMES: i32 = 50363;
/// In the order of the model's marks for them, from START + 1 on.
const LANGUAGES: &str = "en zh de es ru ko fr ja pt tr pl ca nl ar sv it id hi fi vi he uk el ms cs ro da hu ta no th ur hr bg lt la mi ml cy sk te fa lv bn sr az sl kn et mk br eu is hy ne mn bs kk sq sw gl mr pa";

pub struct Listener {
    encoder: Model,
    decoder: Model,
    words: Vec<Vec<u8>>,
    bands: Vec<Vec<f32>>,
}
impl Listener {
    pub fn new(encoder: Vec<u8>, decoder: Vec<u8>, words: &str) -> Result<Self, String> {
        let load = |bytes| Model::load(bytes).map_err(|e| e.to_string());
        let words = words
            .lines()
            .map(|l| {
                let word = l.split(' ').next().unwrap_or_default();
                BASE64_STANDARD.decode(word).unwrap_or_default()
            })
            .collect();
        Ok(Self {
            encoder: load(encoder)?,
            decoder: load(decoder)?,
            words,
            bands: bands(),
        })
    }
    /// At most half a minute of sound as text; empty when nobody speaks in it.
    pub fn write(&self, sound: &[f32], language: &str) -> Result<String, String> {
        if is_quiet(sound) {
            return Ok(String::new());
        }
        let heard = self.look(sound);
        let input = self.encoder.node_id("mel").map_err(|e| e.to_string())?;
        let out = |m: &Model, name: &str| m.node_id(name).map_err(|e| e.to_string());
        let mut sides = self
            .encoder
            .run(
                vec![(input, heard.view().into())],
                &[
                    out(&self.encoder, "n_layer_cross_k")?,
                    out(&self.encoder, "n_layer_cross_v")?,
                ],
                None,
            )
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|v| v.try_into().map_err(|_| "An unexpected answer".to_owned()));
        let mut next = || sides.next().unwrap_or(Err("No answer".into()));
        let (cross_k, cross_v): (Tensor<f32>, Tensor<f32>) = (next()?, next()?);
        let (layers, size) = (cross_k.size(0), cross_k.size(3));

        let d = |name| out(&self.decoder, name);
        let ids = [
            "tokens",
            "in_n_layer_self_k_cache",
            "in_n_layer_self_v_cache",
            "n_layer_cross_k",
            "n_layer_cross_v",
            "offset",
        ];
        let mut inputs = vec![];
        for id in ids {
            inputs.push(d(id)?);
        }
        let outputs = [
            d("logits")?,
            d("out_n_layer_self_k_cache")?,
            d("out_n_layer_self_v_cache")?,
        ];
        let mark = LANGUAGES
            .split(' ')
            .position(|l| l == language)
            .unwrap_or(0) as i32;
        let mut tokens = vec![START, START + 1 + mark, WRITE, NO_TIMES];
        let (mut k, mut v) = (
            Tensor::<f32>::zeros(&[layers, 1, ROOM, size]),
            Tensor::<f32>::zeros(&[layers, 1, ROOM, size]),
        );
        let (mut said, mut offset, mut sure): (Vec<usize>, usize, f32) = (vec![], 0, 0.);
        let mut silent = 0.;
        loop {
            let count = tokens.len();
            let asked = NdTensor::from_data([1, count], std::mem::take(&mut tokens));
            let at = NdTensor::from_data([1], vec![offset as i32]);
            let given: Vec<ValueOrView> = vec![
                asked.into(),
                k.into(),
                v.into(),
                cross_k.view().into(),
                cross_v.view().into(),
                at.into(),
            ];
            let mut answer = self
                .decoder
                .run(inputs.iter().copied().zip(given).collect(), &outputs, None)
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|v| Tensor::<f32>::try_from(v).map_err(|_| "An unexpected answer".to_owned()));
            let mut next = || answer.next().unwrap_or(Err("No answer".into()));
            let logits = next()?;
            (k, v) = (next()?, next()?);
            let all = logits.to_vec();
            let classes = logits.size(2);
            if offset == 0 {
                // After the first mark the model says whether anybody speaks at all.
                silent = chances(&all[..classes])[SILENCE];
            }
            offset += count;
            let row = chances(&all[(count - 1) * classes..]);
            // No marks but the end, no silence in the middle, and no phrase over and over.
            let banned = repeated(&said);
            let best = (0..=END)
                .filter(|t| !banned.contains(t) && !(said.is_empty() && matches!(*t, END | 220)))
                .max_by(|a, b| row[*a].total_cmp(&row[*b]))
                .unwrap_or(END);
            if best == END || said.len() >= LONGEST || offset >= ROOM - 1 {
                break;
            }
            sure += row[best].max(1e-9).ln();
            said.push(best);
            tokens = vec![best as i32];
        }
        if said.is_empty() || (silent > 0.6 && sure / (said.len() as f32) < -1.) {
            return Ok(String::new());
        }
        let bytes: Vec<u8> = said
            .iter()
            .filter_map(|t| self.words.get(*t))
            .flatten()
            .copied()
            .collect();
        Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
    }
    /// How loud each band of tones is in each hundredth of a second, the way the model was taught.
    fn look(&self, sound: &[f32]) -> NdTensor<f32, 3> {
        let fft = FftPlanner::new().plan_fft_forward(FFT);
        let window: Vec<f32> = (0..FFT)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos())
            .collect();
        // Mirrored at the start; silence after the end.
        let sample = |i: isize| sound.get(i.unsigned_abs()).copied().unwrap_or(0.);
        let mut out = vec![0f32; BANDS * FRAMES];
        let mut buffer = vec![Complex::default(); FFT];
        for frame in 0..FRAMES {
            let start = (frame * HOP) as isize - (FFT / 2) as isize;
            for (i, b) in buffer.iter_mut().enumerate() {
                *b = Complex::new(sample(start + i as isize) * window[i], 0.);
            }
            fft.process(&mut buffer);
            for (band, weights) in self.bands.iter().enumerate() {
                let power: f32 = weights
                    .iter()
                    .zip(&buffer)
                    .map(|(w, c)| w * c.norm_sqr())
                    .sum();
                out[band * FRAMES + frame] = power.max(1e-10).log10();
            }
        }
        let loudest = out.iter().copied().fold(f32::MIN, f32::max);
        out.iter_mut()
            .for_each(|x| *x = (x.max(loudest - 8.) + 4.) / 4.);
        NdTensor::from_data([1, BANDS, FRAMES], out)
    }
}
fn chances(logits: &[f32]) -> Vec<f32> {
    let most = logits.iter().copied().fold(f32::MIN, f32::max);
    let e: Vec<f32> = logits.iter().map(|l| (l - most).exp()).collect();
    let sum: f32 = e.iter().sum();
    e.into_iter().map(|x| x / sum).collect()
}
/// What would repeat four words already said.
fn repeated(said: &[usize]) -> Vec<usize> {
    let Some(last) = said.len().checked_sub(3).map(|n| &said[n..]) else {
        return vec![];
    };
    said.windows(4)
        .filter(|w| w[..3] == *last)
        .map(|w| w[3])
        .collect()
}
/// Slaney's mel scale: even steps up to 1000 Hz, even ratios above.
fn bands() -> Vec<Vec<f32>> {
    let (step, knee, ratio) = (200. / 3., 1000., (6.4f32).ln() / 27.);
    let mel = |hz: f32| {
        if hz < knee {
            hz / step
        } else {
            knee / step + (hz / knee).ln() / ratio
        }
    };
    let hz = |mel: f32| {
        if mel < knee / step {
            mel * step
        } else {
            knee * ((mel - knee / step) * ratio).exp()
        }
    };
    let top = mel(RATE as f32 / 2.);
    let edge: Vec<f32> = (0..BANDS + 2)
        .map(|i| hz(top * i as f32 / (BANDS + 1) as f32))
        .collect();
    (0..BANDS)
        .map(|b| {
            let (low, middle, high) = (edge[b], edge[b + 1], edge[b + 2]);
            (0..=FFT / 2)
                .map(|i| {
                    let f = (i * RATE) as f32 / FFT as f32;
                    ((f - low) / (middle - low))
                        .min((high - f) / (high - middle))
                        .max(0.)
                        * 2.
                        / (high - low)
                })
                .collect()
        })
        .collect()
}
/// One voice at the rate the model knows, from what a microphone or a file has.
pub fn resample(sound: &[f32], channels: usize, rate: usize) -> Vec<f32> {
    let channels = channels.max(1);
    let one: Vec<f32> = sound
        .chunks(channels)
        .map(|c| c.iter().sum::<f32>() / channels as f32)
        .collect();
    if rate == RATE || rate == 0 {
        return one;
    }
    let ratio = rate as f64 / RATE as f64;
    let length = (one.len() as f64 / ratio) as usize;
    (0..length)
        .map(|i| {
            let (from, to) = (i as f64 * ratio, (i + 1) as f64 * ratio);
            if ratio > 1. {
                // The mean of all it covers keeps higher tones from coming back as lower ones.
                let (a, b) = (from as usize, (to.ceil() as usize).min(one.len()));
                one[a..b].iter().sum::<f32>() / (b - a).max(1) as f32
            } else {
                let (a, part) = (from as usize, from.fract() as f32);
                let next = one.get(a + 1).copied().unwrap_or(one[a]);
                one[a] * (1. - part) + next * part
            }
        })
        .collect()
}
/// The sound of a file: MP3, M4A, WAV, FLAC, OGG (Vorbis) and what of these an MP4 or MKV film has.
pub fn open(bytes: Vec<u8>, ending: &str) -> Result<Vec<f32>, String> {
    use symphonia::core::{
        audio::SampleBuffer, codecs::CODEC_TYPE_NULL, errors::Error, formats::FormatOptions,
        io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
    };
    let mut hint = Hint::new();
    hint.with_extension(ending);
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let gapless = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let found = symphonia::default::get_probe()
        .format(&hint, source, &gapless, &MetadataOptions::default())
        .map_err(|e| e.to_string())?;
    let mut format = found.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some())
        .ok_or("No sound")?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &Default::default())
        .map_err(|e| e.to_string())?;
    let (mut all, mut shape) = (vec![], (1, RATE));
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(sound) => {
                shape = (sound.spec().channels.count(), sound.spec().rate as usize);
                let mut buffer = SampleBuffer::<f32>::new(sound.capacity() as u64, *sound.spec());
                buffer.copy_interleaved_ref(sound);
                // To one voice right away: an hour in stereo is a gigabyte.
                all.extend(resample(buffer.samples(), shape.0, RATE));
                if all.len() > 4 * 3600 * shape.1 {
                    return Err("Longer than four hours".into());
                }
            }
            // One broken moment does not end a recording.
            Err(Error::DecodeError(_)) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    if all.is_empty() {
        return Err("No sound".into());
    }
    Ok(resample(&all, 1, shape.1))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_voice_at_one_rate() {
        assert_eq!(resample(&[0., 1., 0., 1.], 2, RATE), [0.5, 0.5]);
        assert_eq!(resample(&[0.5; 48_000], 1, 48_000).len(), RATE);
        assert_eq!(resample(&[0., 1.], 1, RATE / 2), [0., 0.5, 1., 1.]);
    }
    #[test]
    fn no_phrase_over_and_over() {
        assert_eq!(repeated(&[1, 2, 3, 4, 1, 2, 3]), [4]);
        assert!(repeated(&[1, 2]).is_empty());
    }
}
