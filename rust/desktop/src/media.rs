//! Sound and video of the file island, worked on by FFmpeg: on disk, next to the original, however
//! large it is. The operations follow Nashi's MediaEngine (MIT, see THIRD-PARTY-NOTICES.txt).
//! FFmpeg itself is not shipped: it is found on the computer or fetched from its publisher, checked
//! against the hash below, when the user agrees to it.
use super::{Result, err};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

struct Package {
    url: &'static str,
    sha256: &'static str,
    size: u64,
    files: &'static [&'static str],
}
const PACKAGES: &[Package] = if cfg!(windows) {
    &[Package {
        url: "https://github.com/GyanD/codexffmpeg/releases/download/9.0.2/ffmpeg-9.0.2-essentials_build.zip",
        sha256: "60f467265b1e312373dbcd92200c2618a74850f98d3d078e94296bb3fa2047ba",
        size: 114_768_076,
        files: &["ffmpeg.exe", "ffprobe.exe"],
    }]
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    &[
        Package {
            url: "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-darwin-arm64.gz",
            sha256: "8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa",
            size: 19_246_198,
            files: &["ffmpeg"],
        },
        Package {
            url: "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffprobe-darwin-arm64.gz",
            sha256: "d986a8ec7b030899fe66a8a288ed809a3543338705a3ce178cfb85869c5d80be",
            size: 19_207_077,
            files: &["ffprobe"],
        },
    ]
} else {
    // Elsewhere the system's own package is the safer one.
    &[]
};
const EXE: &str = std::env::consts::EXE_SUFFIX;

#[derive(Default)]
pub struct Work {
    pub stop: AtomicBool,
    child: Mutex<Option<Child>>,
}
impl Work {
    pub fn cancel(&self) {
        self.stop.store(true, Relaxed);
        if let Ok(mut child) = self.child.lock()
            && let Some(c) = child.as_mut()
        {
            let _ = c.kill();
        }
    }
    fn check(&self) -> Result<()> {
        if self.stop.load(Relaxed) {
            Err("cancelled".into())
        } else {
            Ok(())
        }
    }
}

#[derive(Clone)]
pub struct Tools {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
}
fn tool(name: &str, own: &Path) -> Option<PathBuf> {
    let name = format!("{name}{EXE}");
    let usual = if cfg!(target_os = "macos") {
        vec!["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"]
    } else {
        vec![]
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    [own.to_owned()]
        .into_iter()
        .chain(std::env::split_paths(&path).filter(|p| p.is_absolute()))
        .chain(usual.into_iter().map(PathBuf::from))
        .map(|dir| dir.join(&name))
        .find(|p| p.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
}
impl Tools {
    pub fn find(own: &Path) -> Option<Self> {
        Some(Self {
            ffmpeg: tool("ffmpeg", own)?,
            ffprobe: tool("ffprobe", own)?,
        })
    }
}
/// Megabytes to fetch, or nothing where the user has to install FFmpeg themselves.
pub fn download_size() -> Option<u64> {
    (!PACKAGES.is_empty()).then(|| PACKAGES.iter().map(|p| p.size).sum::<u64>() / 1_000_000)
}

/// A program without a console window of its own.
pub fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.stdin(Stdio::null());
    c
}

/// Windows and macOS both bring a tar that reads ZIP files.
pub fn tar() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into()))
            .join("System32\\tar.exe")
    } else if Path::new("/usr/bin/bsdtar").exists() {
        "/usr/bin/bsdtar".into()
    } else {
        "/usr/bin/tar".into()
    }
}

pub async fn install(own: &Path, work: &Work, progress: impl Fn(f64)) -> Result<()> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(err)?;
    let parent = own.parent().ok_or("No folder")?;
    std::fs::create_dir_all(parent).map_err(err)?;
    let stage = tempfile::tempdir_in(parent).map_err(err)?;
    let total: u64 = PACKAGES.iter().map(|p| p.size).sum();
    let mut done = 0;
    for (i, p) in PACKAGES.iter().enumerate() {
        let archive = stage.path().join(format!("{i}.zip"));
        let mut res = client.get(p.url).send().await.map_err(err)?;
        if !res.status().is_success() {
            return Err(format!("download: {}", res.status().as_u16()));
        }
        let (mut hash, mut file) = (Sha256::new(), std::fs::File::create(&archive).map_err(err)?);
        while let Some(chunk) = res.chunk().await.map_err(err)? {
            work.check()?;
            hash.update(&chunk);
            file.write_all(&chunk).map_err(err)?;
            done += chunk.len() as u64;
            if done > total * 3 {
                return Err("download: too large".into());
            }
            progress((done as f64 / total as f64).min(0.97));
        }
        drop(file);
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if found != p.sha256 {
            return Err("download: checksum".into());
        }
        let out = stage.path().join(format!("{i}"));
        std::fs::create_dir(&out).map_err(err)?;
        let ok = if p.url.ends_with(".gz") {
            // The program alone, packed.
            let packed = out.join(format!("{}.gz", p.files[0]));
            std::fs::rename(&archive, &packed).map_err(err)?;
            command(Path::new("/usr/bin/gunzip")).arg(&packed).status()
        } else {
            command(&tar())
                .arg("-xf")
                .arg(&archive)
                .arg("-C")
                .arg(&out)
                .status()
        }
        .map_err(err)?;
        if !ok.success() {
            return Err("download: archive".into());
        }
        for name in p.files {
            let from = find_file(&out, name, 4).ok_or("download: incomplete")?;
            std::fs::create_dir_all(own).map_err(err)?;
            let to = own.join(name);
            let _ = std::fs::remove_file(&to);
            std::fs::rename(from, &to).map_err(err)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755))
                    .map_err(err)?;
            }
        }
        if let Some(licence) = find_file(&out, "LICENSE", 3) {
            let _ = std::fs::copy(licence, own.join("FFmpeg-LICENSE.txt"));
        }
    }
    let tools = Tools::find(own).ok_or("download: incomplete")?;
    let works = command(&tools.ffmpeg)
        .arg("-version")
        .stdout(Stdio::null())
        .status();
    if !works.is_ok_and(|s| s.success()) {
        return Err("download: does not start".into());
    }
    progress(1.);
    Ok(())
}
fn find_file(dir: &Path, name: &str, depth: u8) -> Option<PathBuf> {
    let list: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    list.iter()
        .find(|e| e.file_name() == name && e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .or_else(|| {
            (depth > 0).then_some(())?;
            list.iter()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .find_map(|e| find_file(&e.path(), name, depth - 1))
        })
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Info {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video: Option<String>,
    pub audio: Option<String>,
    pub channels: u32,
    #[serde(skip)]
    rate: u32,
    #[serde(skip)]
    bits: u32,
    #[serde(skip)]
    float: bool,
    #[serde(skip)]
    pixels: String,
    /// The stream with the album's picture.
    #[serde(skip)]
    cover: Option<u64>,
    #[serde(skip)]
    ogg_tags: bool,
    #[serde(skip)]
    bytes: u64,
}
fn number(v: &Value) -> f64 {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n: &f64| n.is_finite())
        .unwrap_or(0.)
}
fn parse_info(json: &Value) -> Info {
    let mut info = Info {
        duration: number(&json["format"]["duration"]).max(0.),
        ..Info::default()
    };
    let ogg = json["format"]["format_name"]
        .as_str()
        .is_some_and(|f| f.split(',').any(|f| f == "ogg"));
    for s in json["streams"].as_array().into_iter().flatten() {
        let codec = s["codec_name"].as_str().unwrap_or_default().to_owned();
        match s["codec_type"].as_str() {
            Some("video") if s["disposition"]["attached_pic"] == 1 => {
                if matches!(codec.as_str(), "mjpeg" | "png") {
                    info.cover = info.cover.or(s["index"].as_u64());
                }
            }
            Some("video") if info.video.is_none() => {
                info.video = Some(codec);
                (info.width, info.height) =
                    (number(&s["width"]) as u32, number(&s["height"]) as u32);
                info.pixels = s["pix_fmt"].as_str().unwrap_or_default().into();
                let turned = s["side_data_list"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|d| number(&d["rotation"]))
                    .find(|r| *r != 0.)
                    .unwrap_or_else(|| number(&s["tags"]["rotate"]));
                // FFmpeg turns the frames before any filter sees them.
                if (turned.abs() % 180. - 90.).abs() < 0.01 {
                    std::mem::swap(&mut info.width, &mut info.height);
                }
                let rate = s["avg_frame_rate"].as_str().unwrap_or_default();
                info.fps = rate
                    .split_once('/')
                    .and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
                    .filter(|f| f.is_finite() && *f >= 1.)
                    .unwrap_or(30.);
            }
            Some("audio") if info.audio.is_none() => {
                info.float = codec.contains("pcm_f");
                info.audio = Some(codec);
                info.channels = number(&s["channels"]) as u32;
                info.rate = number(&s["sample_rate"]) as u32;
                info.bits =
                    number(&s["bits_per_raw_sample"]).max(number(&s["bits_per_sample"])) as u32;
                info.ogg_tags = ogg && s["tags"].is_object();
            }
            _ => {}
        }
    }
    info
}

#[derive(Debug, Clone, Deserialize)]
pub struct Area {
    /// Parts of the picture, 0 to 1.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub start: Option<f64>,
    pub end: Option<f64>,
}
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Job {
    pub op: String,
    pub to: String,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub speed: Option<f64>,
    pub height: Option<u32>,
    pub megabytes: Option<f64>,
    pub parts: Option<u32>,
    /// solid, blur or pixels for pictures; beep or mute for sound.
    pub mode: String,
    pub areas: Vec<Area>,
    pub ranges: Vec<(f64, f64)>,
}

const EVEN: &str = "pad=ceil(iw/2)*2:ceil(ih/2)*2";
const VIDEO: &[&str] = &["mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv"];
pub fn is_video(ext: &str) -> bool {
    VIDEO.contains(&ext)
}
fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}
/// A number as FFmpeg reads it, whatever the system's language.
fn n(v: f64) -> String {
    let s = format!("{v:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
fn even(ext: &str) -> &'static str {
    if matches!(ext, "webm" | "avi") {
        "null"
    } else {
        EVEN
    }
}

fn audio_codec(ext: &str, i: &Info) -> Result<Vec<String>> {
    let pcm = |end: &str| {
        let kind = if i.float {
            "f32"
        } else if i.bits > 24 {
            "s32"
        } else if i.bits > 16 {
            "s24"
        } else {
            "s16"
        };
        strings(&["-c:a", &format!("pcm_{kind}{end}")])
    };
    Ok(match ext {
        "mp3" => strings(&["-c:a", "libmp3lame", "-b:a", "256k"]),
        "m4a" | "aac" => strings(&["-c:a", "aac", "-b:a", "256k"]),
        "wav" => pcm("le"),
        "aiff" => pcm("be"),
        "flac" => strings(&["-c:a", "flac", "-compression_level", "8"]),
        "ogg" => strings(&["-c:a", "libvorbis", "-q:a", "7"]),
        "opus" => opus(i, "192k"),
        // It stores two channels and 48 kHz at most.
        "wma" => {
            let mut a = strings(&["-c:a", "wmav2", "-b:a", "256k"]);
            if i.channels > 2 {
                a.extend(strings(&["-ac", "2"]));
            }
            if i.rate > 48000 {
                a.extend(strings(&["-ar", "48000"]));
            }
            a
        }
        _ => return Err("format".into()),
    })
}
/// libopus refuses surround layouts in another order than its own.
fn opus(i: &Info, rate: &str) -> Vec<String> {
    let layout = match i.channels {
        3 => "3.0",
        4 => "quad",
        5 => "5.0",
        6 => "5.1",
        7 => "6.1",
        8 => "7.1",
        _ => "",
    };
    let mut a = strings(&["-c:a", "libopus", "-b:a", rate]);
    if !layout.is_empty() {
        a.extend(strings(&["-ch_layout", layout]));
    }
    a
}
fn video_codec(ext: &str, i: &Info) -> Vec<String> {
    match ext {
        "webm" => {
            let mut a = strings(&[
                "-c:v",
                "libvpx-vp9",
                "-crf",
                "31",
                "-b:v",
                "0",
                "-row-mt",
                "1",
                "-deadline",
                "good",
                "-cpu-used",
                "4",
                "-pix_fmt",
                "yuv420p",
            ]);
            a.extend(opus(i, "160k"));
            a
        }
        "avi" => strings(&[
            "-c:v",
            "mpeg4",
            "-q:v",
            "4",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "192k",
        ]),
        "wmv" => {
            let mut a = strings(&["-c:v", "wmv2", "-q:v", "4"]);
            a.extend(audio_codec("wma", i).unwrap_or_default());
            a
        }
        _ => strings(&[
            "-c:v", "libx264", "-preset", "fast", "-crf", "19", "-pix_fmt", "yuv420p", "-c:a",
            "aac", "-b:a", "192k",
        ]),
    }
}
/// MP4, MOV and MKV can hold the same streams: then nothing is encoded again, and nothing is lost.
fn copies(ext: &str, i: &Info) -> bool {
    let video = i.video.as_deref().unwrap_or_default();
    let audio = i.audio.as_deref().unwrap_or("aac");
    match ext {
        "mkv" => matches!(video, "h264" | "hevc" | "av1" | "vp9" | "mpeg4"),
        "mp4" | "mov" | "m4v" => {
            i.pixels == "yuv420p" && video == "h264" && matches!(audio, "aac" | "mp3")
        }
        "webm" => matches!(video, "vp8" | "vp9") && matches!(audio, "opus" | "vorbis"),
        _ => false,
    }
}
fn span(start: Option<f64>, end: Option<f64>, i: &Info) -> Result<(f64, f64)> {
    let (a, b) = (start.unwrap_or(0.), end.unwrap_or(i.duration));
    if !(a.is_finite() && b.is_finite()) || a < 0. || b - a < 0.05 || b > i.duration + 0.5 {
        return Err("range".into());
    }
    Ok((a, b.min(i.duration.max(a + 0.05))))
}
/// Whole pixels inside the picture.
fn pixels(a: &Area, i: &Info) -> Result<(u32, u32, u32, u32)> {
    let side = |at: f64, size: f64, whole: u32| {
        let from = (at.clamp(0., 1.) * whole as f64).floor() as u32;
        let to = ((at + size).clamp(0., 1.) * whole as f64).ceil() as u32;
        (from, to.saturating_sub(from))
    };
    let ((x, w), (y, h)) = (side(a.x, a.width, i.width), side(a.y, a.height, i.height));
    if ![a.x, a.y, a.width, a.height].iter().all(|v| v.is_finite()) || w < 2 || h < 2 {
        return Err("area".into());
    }
    Ok((x, y, w, h))
}
fn tempo(mut speed: f64) -> String {
    let mut parts = vec![];
    while speed > 2. {
        parts.push("atempo=2".to_owned());
        speed /= 2.;
    }
    while speed < 0.5 {
        parts.push("atempo=0.5".to_owned());
        speed *= 2.;
    }
    parts.push(format!("atempo={}", n(speed)));
    parts.join(",")
}
/// The filter graph that hides areas; the last label is `[out]`.
fn hide_areas(job: &Job, i: &Info, ext: &str) -> Result<String> {
    if job.areas.is_empty() {
        return Err("area".into());
    }
    let (mut graph, mut last) = (vec![], "0:v:0".to_owned());
    for (k, area) in job.areas.iter().enumerate() {
        let (mut x, mut y, mut w, mut h) = pixels(area, i)?;
        let (from, to) = span(area.start, area.end, i)?;
        let when = if area.start.is_none() && area.end.is_none() {
            String::new()
        } else {
            format!(":enable='between(t,{},{})'", n(from), n(to))
        };
        if job.mode == "blur" || job.mode == "pixels" {
            // The patch is laid on whole colour samples, two by two pixels.
            (w, h) = (w + x % 2, h + y % 2);
            (x, y) = (x / 2 * 2, y / 2 * 2);
            // Coarse enough that nothing can be read back from it.
            let block = (w.min(h) / 6).max(12);
            let small = format!(
                "scale={}:{}:flags=area",
                (w / block).max(1),
                (h / block).max(1)
            );
            let large = if job.mode == "blur" {
                "bicubic"
            } else {
                "neighbor"
            };
            graph.push(format!(
                "[{last}]split[a{k}][b{k}];[b{k}]crop={w}:{h}:{x}:{y}:exact=1,{small},scale={w}:{h}:flags={large},format=yuv420p[c{k}];[a{k}][c{k}]overlay={x}:{y}{when}[r{k}]"
            ));
        } else {
            graph.push(format!(
                "[{last}]drawbox=x={x}:y={y}:w={w}:h={h}:color=black:t=fill{when}[r{k}]"
            ));
        }
        last = format!("r{k}");
    }
    graph.push(format!("[{last}]{}[out]", even(ext)));
    Ok(graph.join(";"))
}
fn hide_sound(job: &Job, i: &Info) -> Result<String> {
    if job.ranges.is_empty() {
        return Err("range".into());
    }
    let when: Result<Vec<_>> = job
        .ranges
        .iter()
        .map(|(a, b)| {
            let (a, b) = span(Some(*a), Some(*b), i)?;
            Ok(format!("between(t,{},{})", n(a), n(b)))
        })
        .collect();
    let instead = if job.mode == "mute" {
        "0"
    } else {
        "0.16*sin(2*PI*1000*t)"
    };
    Ok(format!(
        "aeval=exprs='if({},{instead},val(ch))':c=same",
        when?.join("+")
    ))
}

/// The format a changed copy is written in: the file's own when it can be written.
pub fn own_format(ext: &str) -> &str {
    match ext {
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "wmv" | "mp3" | "m4a" | "wav" | "flac"
        | "ogg" | "opus" | "aiff" | "wma" | "aac" => ext,
        "aif" => "aiff",
        "gif" | "ts" | "mts" | "m2ts" | "mpg" | "mpeg" | "3gp" | "flv" | "vob" | "ogv" => "mp4",
        _ => "m4a",
    }
}

/// What FFmpeg is asked for, between the input and the output, and how long the result will be.
fn arguments(job: &Job, i: &Info, ext: &str) -> Result<(Vec<String>, f64)> {
    let need = |has: bool, what: &str| if has { Ok(()) } else { Err(what.to_owned()) };
    let (film, sound) = (i.video.is_some(), i.audio.is_some());
    let mut a: Vec<String> = vec![];
    let mut seconds = i.duration;
    let both = ["-map", "0:v:0", "-map", "0:a:0?"];
    let add = |a: &mut Vec<String>, list: &[&str]| a.extend(strings(list));
    match job.op.as_str() {
        "convert" if ext == "gif" => {
            need(film, "no picture")?;
            add(
                &mut a,
                &[
                    "-filter_complex",
                    "[0:v:0]fps=15,scale=iw*sar:ih,setsar=1,scale='min(720,iw)':-1,split[p][q];[p]palettegen=stats_mode=diff[c];[q][c]paletteuse=dither=sierra2_4a",
                    "-an",
                    "-loop",
                    "0",
                ],
            );
        }
        "convert" if is_video(ext) => {
            need(film, "no picture")?;
            add(&mut a, &both);
            if copies(ext, i) {
                add(&mut a, &["-c", "copy"]);
            } else {
                add(&mut a, &["-vf", even(ext)]);
                a.extend(video_codec(ext, i));
            }
        }
        "convert" => {
            need(sound, "no sound")?;
            add(&mut a, &["-map", "0:a:0"]);
            match i.cover {
                Some(k) if matches!(ext, "mp3" | "m4a" | "flac") => {
                    add(
                        &mut a,
                        &[
                            "-map",
                            &format!("0:{k}"),
                            "-c:v",
                            "copy",
                            "-disposition:v:0",
                            "attached_pic",
                        ],
                    );
                }
                _ => add(&mut a, &["-vn"]),
            }
            a.extend(audio_codec(ext, i)?);
        }
        "mute" => {
            need(film, "no picture")?;
            add(&mut a, &["-map", "0:v:0", "-c:v", "copy", "-an"]);
        }
        "strip" => {
            add(
                &mut a,
                &[
                    "-map",
                    "0",
                    "-map",
                    "-0:d?",
                    "-map",
                    "-0:t?",
                    "-c",
                    "copy",
                    "-map_chapters",
                    "-1",
                    "-fflags",
                    "+bitexact",
                ],
            );
            if let Some(k) = i.cover {
                add(&mut a, &["-map", &format!("-0:{k}")]);
            }
        }
        "trim" => {
            let (from, to) = span(job.start, job.end, i)?;
            seconds = to - from;
            add(&mut a, &["-ss", &n(from), "-t", &n(seconds)]);
            if film {
                add(&mut a, &both);
                add(&mut a, &["-vf", even(ext)]);
                a.extend(video_codec(ext, i));
            } else {
                add(&mut a, &["-map", "0:a:0", "-vn"]);
                a.extend(audio_codec(ext, i)?);
            }
        }
        "crop" | "rotate" | "resize" => {
            need(film, "no picture")?;
            let filter = match job.op.as_str() {
                "crop" => {
                    let (x, y, w, h) = pixels(job.areas.first().ok_or("area")?, i)?;
                    format!("crop={w}:{h}:{x}:{y}:exact=1,{EVEN}")
                }
                "rotate" => format!("transpose=1,{}", even(ext)),
                _ => format!(
                    "scale=-2:'min({},ih)':flags=lanczos,{EVEN}",
                    job.height.unwrap_or(720).clamp(64, 8192)
                ),
            };
            add(&mut a, &both);
            add(&mut a, &["-vf", &filter]);
            a.extend(video_codec(ext, i));
        }
        "speed" => {
            let speed = job
                .speed
                .filter(|s| (0.1..=16.).contains(s))
                .ok_or("speed")?;
            seconds = i.duration / speed;
            if film {
                add(&mut a, &both);
                add(
                    &mut a,
                    &[
                        "-vf",
                        &format!("setpts=(PTS-STARTPTS)/{},{}", n(speed), even(ext)),
                    ],
                );
            } else {
                add(&mut a, &["-map", "0:a:0", "-vn"]);
            }
            if sound {
                add(&mut a, &["-af", &tempo(speed)]);
            }
            a.extend(if film {
                video_codec(ext, i)
            } else {
                audio_codec(ext, i)?
            });
        }
        "mono" => {
            need(sound, "no sound")?;
            add(&mut a, &["-map", "0:a:0", "-vn", "-ac", "1"]);
            a.extend(audio_codec(
                ext,
                &Info {
                    channels: 1,
                    ..i.clone()
                },
            )?);
        }
        "redact" => {
            need(film, "no picture")?;
            add(
                &mut a,
                &[
                    "-filter_complex",
                    &hide_areas(job, i, ext)?,
                    "-map",
                    "[out]",
                    "-map",
                    "0:a:0?",
                ],
            );
            a.extend(video_codec(ext, i));
        }
        "bleep" => {
            need(sound, "no sound")?;
            let filter = hide_sound(job, i)?;
            if film {
                add(&mut a, &["-map", "0:v:0", "-map", "0:a:0", "-af", &filter]);
                a.extend(video_codec(ext, i));
                // Only the sound changes. The later of two options wins.
                add(&mut a, &["-c:v", "copy"]);
            } else {
                add(&mut a, &["-map", "0:a:0", "-vn", "-af", &filter]);
                a.extend(audio_codec(ext, i)?);
            }
        }
        _ => return Err("Unknown action".into()),
    }
    if job.op == "strip" || job.op == "redact" || job.op == "bleep" {
        // What is hidden must not live on in a description.
        add(&mut a, &["-map_metadata", "-1", "-map_metadata:s", "-1"]);
    } else {
        add(
            &mut a,
            &["-map_metadata", if i.ogg_tags { "0:s:a:0" } else { "0" }],
        );
    }
    if matches!(ext, "mp4" | "mov" | "m4v" | "m4a") {
        add(&mut a, &["-movflags", "+faststart"]);
    }
    if ext == "mp4" && i.video.as_deref() == Some("hevc") && a.iter().any(|s| s == "copy") {
        add(&mut a, &["-tag:v", "hvc1"]);
    }
    Ok((a, seconds))
}

pub struct Engine<'a> {
    pub tools: Tools,
    pub work: &'a Work,
    pub progress: &'a dyn Fn(f64),
}
impl Engine<'_> {
    pub fn info(&self, path: &Path) -> Result<Info> {
        let out = command(&self.tools.ffprobe)
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe,crypto,data",
                "-show_format",
                "-show_streams",
                "-of",
                "json",
            ])
            .arg(path)
            .output()
            .map_err(err)?;
        let json: Value = serde_json::from_slice(&out.stdout).map_err(|_| "unreadable")?;
        let mut info = parse_info(&json);
        if info.video.is_none() && info.audio.is_none() {
            return Err("unreadable".into());
        }
        info.bytes = path.metadata().map_err(err)?.len();
        // Recordings that were cut off, and raw AAC, do not say how long they are.
        if info.duration < 0.01 {
            info.duration = self.measure(path)?;
        }
        Ok(info)
    }
    fn measure(&self, path: &Path) -> Result<f64> {
        let last = Mutex::new(0.);
        let args = strings(&["-map", "0", "-c", "copy", "-f", "null"]);
        self.run(path, &args, None, 0., &|t| {
            if let Ok(mut l) = last.lock() {
                *l = t;
            }
        })?;
        last.into_inner().map_err(err)
    }
    /// Runs FFmpeg to the end; `out` none throws the result away. The callback gets seconds done.
    fn run(
        &self,
        input: &Path,
        args: &[String],
        out: Option<&Path>,
        _seconds: f64,
        at: &dyn Fn(f64),
    ) -> Result<String> {
        let mut all: Vec<std::ffi::OsString> =
            ["-protocol_whitelist", "file,pipe,crypto,data", "-i"]
                .iter()
                .map(Into::into)
                .collect();
        all.push(input.into());
        all.extend(args.iter().map(Into::into));
        self.run_raw(&all, out, at)
    }
    fn run_raw(
        &self,
        args: &[std::ffi::OsString],
        out: Option<&Path>,
        at: &dyn Fn(f64),
    ) -> Result<String> {
        self.work.check()?;
        let nowhere = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
        let mut child = command(&self.tools.ffmpeg)
            .args([
                "-hide_banner",
                "-nostdin",
                "-y",
                "-nostats",
                "-stats_period",
                "0.2",
                "-progress",
                "pipe:1",
                "-v",
                "info",
            ])
            .args(args)
            .arg(out.unwrap_or(nowhere))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(err)?;
        let (stdout, mut stderr) = (
            child.stdout.take().ok_or("pipe")?,
            child.stderr.take().ok_or("pipe")?,
        );
        *self.work.child.lock().map_err(err)? = Some(child);
        // Cancelled between the check above and the child being there to be stopped.
        if self.work.stop.load(Relaxed) {
            self.work.cancel();
        }
        let log = std::thread::spawn(move || {
            let (mut tail, mut buffer) = (Vec::new(), [0; 8192]);
            while let Ok(n @ 1..) = stderr.read(&mut buffer) {
                tail.extend_from_slice(&buffer[..n]);
                if tail.len() > 131_072 {
                    tail.drain(..65_536);
                }
            }
            String::from_utf8_lossy(&tail).into_owned()
        });
        for line in BufReader::new(stdout)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Some(t) = line
                .strip_prefix("out_time_us=")
                .and_then(|t| t.parse::<f64>().ok())
            {
                at((t / 1e6).max(0.));
            }
        }
        let log = log.join().unwrap_or_default();
        let child = self.work.child.lock().map_err(err)?.take();
        let status = child.ok_or("stopped")?.wait().map_err(err)?;
        self.work.check()?;
        if status.success() {
            return Ok(log);
        }
        let said = log
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("Conversion failed"));
        Err(format!("ffmpeg: {}", said.unwrap_or("failed")))
    }
    /// Reports a share of the whole.
    fn share(&self, seconds: f64, from: f64, size: f64) -> impl Fn(f64) + '_ {
        move |t| {
            (self.progress)(if seconds > 0. {
                from + (t / seconds).min(1.) * size
            } else {
                from
            })
        }
    }

    /// One job for one file, written to `out`; its extension decides the format.
    pub fn apply(&self, job: &Job, path: &Path, out: &Path) -> Result<()> {
        let info = self.info(path)?;
        let ext = out
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        match job.op.as_str() {
            "normalize" => self.normalize(path, &info, &ext, out)?,
            "compress" => self.compress(path, &info, None, out)?,
            "fit" => self.compress(
                path,
                &info,
                Some((job.megabytes.filter(|m| *m >= 0.1).ok_or("size")? * 1e6) as u64),
                out,
            )?,
            _ => {
                let (args, seconds) = arguments(job, &info, &ext)?;
                self.run(
                    path,
                    &args,
                    Some(out),
                    seconds,
                    &self.share(seconds, 0., 1.),
                )?;
            }
        }
        if out.metadata().is_ok_and(|m| m.len() > 0) {
            Ok(())
        } else {
            Err("ffmpeg: no output".into())
        }
    }
    /// Measures first, so that quiet and loud parts keep their distance.
    fn normalize(&self, path: &Path, i: &Info, ext: &str, out: &Path) -> Result<()> {
        if i.audio.is_none() {
            return Err("no sound".into());
        }
        let mut filter = "loudnorm=I=-16:LRA=11:TP=-1.5".to_owned();
        let args = strings(&[
            "-map",
            "0:a:0",
            "-af",
            &format!("{filter}:print_format=json"),
            "-f",
            "null",
        ]);
        let log = self.run(
            path,
            &args,
            None,
            i.duration,
            &self.share(i.duration, 0., 0.45),
        )?;
        let found = log
            .rfind('{')
            .zip(log.rfind('}'))
            .filter(|(a, b)| a < b)
            .and_then(|(a, b)| serde_json::from_str::<Value>(&log[a..=b]).ok());
        if let Some(v) = found {
            let fields = [
                ("input_i", "measured_I"),
                ("input_tp", "measured_TP"),
                ("input_lra", "measured_LRA"),
                ("input_thresh", "measured_thresh"),
                ("target_offset", "offset"),
            ];
            let values: Option<Vec<String>> = fields
                .iter()
                .map(|(from, to)| {
                    let x: f64 = v[from].as_str()?.parse().ok()?;
                    x.is_finite().then(|| format!(":{to}={}", n(x)))
                })
                .collect();
            // A silent file has nothing to measure.
            if let Some(values) = values {
                filter += &values.concat();
                filter += ":linear=true";
            }
        }
        // The filter works at 192 kHz.
        let rate = match ext {
            "opus" => None,
            "mp3" | "m4a" | "aac" | "wma" | "mp4" | "mov" | "m4v" | "mkv" | "avi" | "wmv" => {
                Some(i.rate.min(48000))
            }
            "webm" => None,
            _ => Some(i.rate),
        };
        let mut args = strings(&["-map", "0:a:0", "-af", &filter]);
        if let Some(rate) = rate.filter(|r| *r > 0) {
            args.extend(strings(&["-ar", &rate.to_string()]));
        }
        if i.video.is_some() && is_video(ext) {
            args.extend(strings(&["-map", "0:v:0"]));
            args.extend(video_codec(ext, i));
            args.extend(strings(&["-c:v", "copy"]));
        } else {
            args.push("-vn".into());
            args.extend(audio_codec(ext, i)?);
        }
        self.run(
            path,
            &args,
            Some(out),
            i.duration,
            &self.share(i.duration, 0.45, 0.55),
        )
        .map(drop)
    }
    /// To `target` bytes; without one, as small as still looks good.
    fn compress(&self, path: &Path, i: &Info, target: Option<u64>, out: &Path) -> Result<()> {
        if i.duration <= 0. {
            return Err("duration".into());
        }
        let film = i.video.is_some();
        if target.is_none() {
            let mut args = strings(&["-map_metadata", "0"]);
            if film {
                args.extend(strings(&[
                    "-map",
                    "0:v:0",
                    "-map",
                    "0:a:0?",
                    "-vf",
                    &format!("scale=-2:'min(1080,ih)',{EVEN}"),
                    "-c:v",
                    "libx264",
                    "-preset",
                    "medium",
                    "-crf",
                    "27",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "128k",
                    "-movflags",
                    "+faststart",
                ]));
            } else {
                args.extend(strings(&[
                    "-map", "0:a:0", "-vn", "-c:a", "aac", "-b:a", "128k",
                ]));
            }
            self.run(
                path,
                &args,
                Some(out),
                i.duration,
                &self.share(i.duration, 0., 0.9),
            )?;
            if out.metadata().map_err(err)?.len() * 10 < i.bytes * 9 {
                return Ok(());
            }
        }
        let target = target.unwrap_or(i.bytes * 6 / 10);
        if target >= i.bytes {
            return Err("small already".into());
        }
        let mut budget = target as f64 * 0.95;
        let log = tempfile::tempdir().map_err(err)?;
        for _ in 0..5 {
            let total = budget * 8. / i.duration;
            let sound = if i.audio.is_none() {
                0.
            } else if film {
                (total * 0.15).clamp(24_000., 128_000.)
            } else {
                total.clamp(12_000., 256_000.)
            };
            // Below this the picture falls apart; a smaller one holds together.
            let picture = total - sound;
            if film && picture < 20_000. || !film && total < 10_000. {
                return Err("size".into());
            }
            let height = match picture as u64 {
                0..250_000 => 240,
                250_000..700_000 => 480,
                700_000..2_500_000 => 720,
                _ => 1080,
            };
            if film {
                let pass = log.path().join("pass").to_string_lossy().into_owned();
                let mut args = strings(&[
                    "-map",
                    "0:v:0",
                    "-vf",
                    &format!("scale=-2:'min({height},ih)',{EVEN}"),
                    "-c:v",
                    "libx264",
                    "-preset",
                    "medium",
                    "-b:v",
                    &n(picture.round()),
                    "-pix_fmt",
                    "yuv420p",
                    "-passlogfile",
                    &pass,
                ]);
                let mut first = args.clone();
                first.extend(strings(&["-an", "-pass", "1", "-f", "null"]));
                self.run(
                    path,
                    &first,
                    None,
                    i.duration,
                    &self.share(i.duration, 0., 0.45),
                )?;
                args.extend(strings(&[
                    "-map",
                    "0:a:0?",
                    "-pass",
                    "2",
                    "-c:a",
                    "aac",
                    "-b:a",
                    &n(sound.round()),
                    "-map_metadata",
                    "0",
                    "-movflags",
                    "+faststart",
                ]));
                self.run(
                    path,
                    &args,
                    Some(out),
                    i.duration,
                    &self.share(i.duration, 0.45, 0.55),
                )?;
            } else {
                let args = strings(&[
                    "-map",
                    "0:a:0",
                    "-vn",
                    "-c:a",
                    "aac",
                    "-b:a",
                    &n(sound.round()),
                    "-map_metadata",
                    "0",
                ]);
                self.run(
                    path,
                    &args,
                    Some(out),
                    i.duration,
                    &self.share(i.duration, 0., 1.),
                )?;
            }
            let size = out.metadata().map_err(err)?.len();
            if size <= target {
                return Ok(());
            }
            budget *= (target as f64 / size as f64 * 0.93).clamp(0.3, 0.95);
        }
        Err("size".into())
    }
    /// Cuts into equal parts: `out` gives each one's name.
    pub fn split(
        &self,
        path: &Path,
        parts: u32,
        out: &dyn Fn(u32) -> PathBuf,
    ) -> Result<Vec<PathBuf>> {
        let info = self.info(path)?;
        if !(2..=100).contains(&parts) || info.duration / (parts as f64) < 0.1 {
            return Err("range".into());
        }
        let step = info.duration / parts as f64;
        let mut made = vec![];
        for k in 0..parts {
            let to = out(k + 1);
            let ext = to
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let job = Job {
                op: "trim".into(),
                start: Some(step * k as f64),
                end: Some(step * (k + 1) as f64),
                ..Job::default()
            };
            let (args, seconds) = arguments(&job, &info, &ext)?;
            made.push(to.clone());
            if let Err(e) = self.run(
                path,
                &args,
                Some(&to),
                seconds,
                &self.share(seconds, k as f64 / parts as f64, 1. / parts as f64),
            ) {
                made.iter().for_each(|p| drop(std::fs::remove_file(p)));
                return Err(e);
            }
        }
        Ok(made)
    }
    /// One after another, fitted into the first one's shape.
    pub fn join(&self, paths: &[PathBuf], out: &Path) -> Result<()> {
        if paths.len() < 2 {
            return Err("range".into());
        }
        let infos = paths
            .iter()
            .map(|p| self.info(p))
            .collect::<Result<Vec<_>>>()?;
        let film = infos.iter().all(|i| i.video.is_some());
        let sound = infos.iter().any(|i| i.audio.is_some());
        if !film && infos.iter().any(|i| i.audio.is_none()) {
            return Err("no sound".into());
        }
        let (w, h) = (infos[0].width / 2 * 2, infos[0].height / 2 * 2);
        let fps = n(infos[0].fps.min(60.));
        let mut args: Vec<std::ffi::OsString> = vec![];
        for p in paths {
            args.extend(
                ["-protocol_whitelist", "file,pipe,crypto,data", "-i"]
                    .iter()
                    .map(Into::into),
            );
            args.push(p.into());
        }
        let (mut graph, mut chain) = (String::new(), String::new());
        for (k, i) in infos.iter().enumerate() {
            if film {
                graph += &format!(
                    "[{k}:v:0]scale=iw*sar:ih,setsar=1,scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps},format=yuv420p,setpts=PTS-STARTPTS[v{k}];"
                );
                chain += &format!("[v{k}]");
            }
            if sound {
                graph += &if i.audio.is_some() {
                    format!(
                        "[{k}:a:0]aformat=sample_rates=48000:channel_layouts=stereo,apad,atrim=0:{0},asetpts=PTS-STARTPTS[s{k}];",
                        n(i.duration)
                    )
                } else {
                    format!(
                        "anullsrc=r=48000:cl=stereo,atrim=0:{}[s{k}];",
                        n(i.duration)
                    )
                };
                chain += &format!("[s{k}]");
            }
        }
        graph += &format!(
            "{chain}concat=n={}:v={}:a={}{}{}",
            paths.len(),
            film as u8,
            sound as u8,
            if film { "[v]" } else { "" },
            if sound { "[s]" } else { "" }
        );
        let ext = out
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let stereo = Info {
            channels: 2,
            rate: 48000,
            ..Info::default()
        };
        let mut rest = strings(&["-filter_complex", &graph]);
        if film {
            rest.extend(strings(&["-map", "[v]"]));
        }
        if sound {
            rest.extend(strings(&["-map", "[s]"]));
        }
        rest.extend(if film {
            video_codec(&ext, &stereo)
        } else {
            audio_codec(&ext, &stereo)?
        });
        args.extend(rest.iter().map(Into::into));
        let seconds = infos.iter().map(|i| i.duration).sum();
        self.run_raw(&args, Some(out), &self.share(seconds, 0., 1.))
            .map(drop)
    }
    /// The picture at a moment, as JPEG; the last one when nothing comes after it.
    pub fn frame(&self, path: &Path, at: f64, out: &Path) -> Result<()> {
        for from in [at, at - 0.5, at - 3., 0.] {
            let mut args: Vec<std::ffi::OsString> = vec![
                "-ss".into(),
                n(from.max(0.)).into(),
                "-protocol_whitelist".into(),
                "file,pipe,crypto,data".into(),
                "-i".into(),
                path.into(),
            ];
            args.extend(
                [
                    "-map",
                    "0:v:0",
                    "-frames:v",
                    "1",
                    "-update",
                    "1",
                    "-vf",
                    "scale=iw*sar:ih,setsar=1,scale='min(1920,iw)':-1",
                    "-q:v",
                    "3",
                ]
                .iter()
                .map(Into::into),
            );
            let _ = self.run_raw(&args, Some(out), &|_| {});
            self.work.check()?;
            if out.metadata().is_ok_and(|m| m.len() > 0) {
                return Ok(());
            }
        }
        Err("unreadable".into())
    }
    /// A small copy every web view can play, to edit with.
    pub fn preview(&self, path: &Path, out: &Path) -> Result<()> {
        let info = self.info(path)?;
        let args = if info.video.is_some() {
            strings(&[
                "-map",
                "0:v:0",
                "-map",
                "0:a:0?",
                "-vf",
                "scale=-2:'min(540,ih)',pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "28",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-ac",
                "2",
                "-b:a",
                "96k",
                "-movflags",
                "+faststart",
            ])
        } else {
            strings(&[
                "-map", "0:a:0", "-vn", "-c:a", "aac", "-ac", "2", "-b:a", "128k",
            ])
        };
        self.run(
            path,
            &args,
            Some(out),
            info.duration,
            &self.share(info.duration, 0., 1.),
        )
        .map(drop)
    }
    /// Pictures the web view cannot open (TIFF, some HEIC and AVIF), as PNG.
    pub fn picture(&self, path: &Path, out: &Path) -> Result<()> {
        let args = strings(&["-frames:v", "1", "-update", "1"]);
        self.run(path, &args, Some(out), 0., &|_| {}).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn film() -> Info {
        Info {
            duration: 10.,
            width: 641,
            height: 361,
            fps: 30.,
            video: Some("h264".into()),
            audio: Some("aac".into()),
            channels: 2,
            rate: 44100,
            pixels: "yuv420p".into(),
            bytes: 1_000_000,
            ..Info::default()
        }
    }
    fn job(op: &str) -> Job {
        Job {
            op: op.into(),
            ..Job::default()
        }
    }
    fn text(job: &Job, i: &Info, ext: &str) -> String {
        arguments(job, i, ext).unwrap().0.join(" ")
    }
    #[test]
    fn the_same_streams_are_only_repacked() {
        assert!(text(&job("convert"), &film(), "mkv").contains("-c copy"));
        assert!(text(&job("convert"), &film(), "mov").contains("-c copy"));
        // Ten bit video does not play in many places.
        let deep = Info {
            pixels: "yuv420p10le".into(),
            ..film()
        };
        assert!(text(&job("convert"), &deep, "mp4").contains("libx264"));
        assert!(text(&job("convert"), &film(), "webm").contains("libvpx-vp9"));
    }
    #[test]
    fn areas_cover_whole_pixels() {
        let area = Area {
            x: 0.1,
            y: 0.1,
            width: 0.2,
            height: 0.2,
            start: None,
            end: None,
        };
        assert_eq!(pixels(&area, &film()).unwrap(), (64, 36, 129, 73));
        let outside = Area {
            x: 0.95,
            width: 0.5,
            ..area.clone()
        };
        let (x, _, w, _) = pixels(&outside, &film()).unwrap();
        assert_eq!(x + w, 641);
        assert!(
            pixels(
                &Area {
                    width: 0.,
                    ..area.clone()
                },
                &film()
            )
            .is_err()
        );
        assert!(
            pixels(
                &Area {
                    x: f64::NAN,
                    ..area
                },
                &film()
            )
            .is_err()
        );
    }
    #[test]
    fn hidden_parts_leave_no_description() {
        let hide = Job {
            areas: vec![Area {
                x: 0.,
                y: 0.,
                width: 0.5,
                height: 0.5,
                start: Some(1.),
                end: Some(2.),
            }],
            ..job("redact")
        };
        let args = text(&hide, &film(), "mp4");
        assert!(
            args.contains("drawbox=x=0:y=0:w=321:h=181:color=black:t=fill:enable='between(t,1,2)'")
        );
        assert!(args.contains("-map_metadata -1"));
        assert!(arguments(&job("redact"), &film(), "mp4").is_err());
        let sound = Job {
            ranges: vec![(1., 2.), (4., 5.)],
            ..job("bleep")
        };
        assert!(text(&sound, &film(), "mp4").contains("between(t,1,2)+between(t,4,5)"));
        assert!(
            arguments(
                &Job {
                    ranges: vec![(8., 20.)],
                    ..job("bleep")
                },
                &film(),
                "mp3"
            )
            .is_err()
        );
    }
    #[test]
    fn numbers_and_speeds() {
        assert_eq!(
            [n(1.), n(0.5), n(1. / 3.), n(100.)],
            ["1", "0.5", "0.333333", "100"]
        );
        assert_eq!(tempo(4.5), "atempo=2,atempo=2,atempo=1.125");
        assert_eq!(tempo(0.25), "atempo=0.5,atempo=0.5");
    }
    #[test]
    fn a_turned_phone_video_has_its_shown_size() {
        let i = parse_info(
            &serde_json::json!({"format": {"duration": "3.5"}, "streams": [
            {"index": 0, "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080, "avg_frame_rate": "30000/1001", "side_data_list": [{"rotation": -90}]},
            {"index": 1, "codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}}]}),
        );
        assert_eq!(
            (i.width, i.height, i.cover, i.duration),
            (1080, 1920, Some(1), 3.5)
        );
    }

    /// Every conversion and tool on real files. REMINOTE_TEST_FFMPEG names FFmpeg's folder, or is `fetch`.
    #[test]
    fn real_files() {
        let Some(mut dir) = std::env::var_os("REMINOTE_TEST_FFMPEG")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
        else {
            return;
        };
        let fetched = tempfile::tempdir().unwrap();
        // As the app does it: the pinned download, its hash and the unpacking.
        if dir == Path::new("fetch") {
            dir = fetched.path().join("tools");
            let done = tauri::async_runtime::block_on(install(&dir, &Work::default(), |_| {}));
            done.expect("install");
        }
        let tools = Tools::find(Path::new(&dir)).expect("ffmpeg");
        let (work, tmp) = (Work::default(), tempfile::tempdir().unwrap());
        let e = Engine {
            tools,
            work: &work,
            progress: &|p| assert!((0. ..=1.).contains(&p)),
        };
        let at = |name: &str| tmp.path().join(name);
        let make = |args: &[&str], out: &Path| {
            let ok = command(&e.tools.ffmpeg)
                .args(["-v", "error", "-y"])
                .args(args)
                .arg(out)
                .status()
                .unwrap();
            assert!(ok.success(), "{}", out.display());
        };
        // An odd size, as screen recordings have, spaces and Turkish letters.
        let film = at("ekran görüntüsü 1.mp4");
        make(
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=640x360:r=25:d=4",
                "-f",
                "lavfi",
                "-i",
                "sine=440:d=4",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-metadata",
                "title=gizli",
                "-shortest",
            ],
            &film,
        );
        let odd = at("tek.mkv");
        make(
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=641x361:r=25:d=2",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv444p",
            ],
            &odd,
        );
        let song = at("şarkı.flac");
        make(
            &[
                "-f",
                "lavfi",
                "-i",
                "sine=440:d=3:r=96000",
                "-af",
                "aformat=channel_layouts=5.1,volume=0.05",
                "-c:a",
                "flac",
                "-metadata",
                "title=gizli",
            ],
            &song,
        );
        for to in [
            "mp4", "mov", "mkv", "webm", "avi", "wmv", "gif", "mp3", "m4a", "wav", "flac", "ogg",
            "opus", "aiff", "wma",
        ] {
            for from in [&film, &odd, &song] {
                let i = e.info(from).unwrap();
                let fits = if is_video(to) || to == "gif" {
                    i.video.is_some()
                } else {
                    i.audio.is_some()
                };
                let out = at(&format!(
                    "{}-{}.{to}",
                    from.file_stem().unwrap().to_string_lossy(),
                    from.extension().unwrap().to_string_lossy()
                ));
                let done = e.apply(&job("convert"), from, &out);
                assert_eq!(done.is_ok(), fits, "{} -> {to}: {done:?}", from.display());
                if fits {
                    let o = e.info(&out).unwrap();
                    assert!(
                        (o.duration - i.duration).abs() < 0.35,
                        "{to}: {} / {}",
                        o.duration,
                        i.duration
                    );
                }
            }
        }
        // And back from the formats web views do not read.
        for from in ["avi", "wmv", "mov", "webm", "gif"] {
            let from = at(&format!("ekran görüntüsü 1-mp4.{from}"));
            e.apply(&job("convert"), &from, &at("geri.mp4")).unwrap();
            e.preview(&from, &at("bakis.mp4")).unwrap();
        }
        let area = Area {
            x: 0.25,
            y: 0.25,
            width: 0.5,
            height: 0.5,
            start: None,
            end: None,
        };
        let whole = |op: &str| Job {
            areas: vec![area.clone()],
            ranges: vec![(1., 2.)],
            start: Some(1.),
            end: Some(3.),
            speed: Some(2.),
            height: Some(180),
            megabytes: Some(0.2),
            ..job(op)
        };
        for ext in ["mp4", "webm", "avi", "wmv", "mov"] {
            let from = at(&format!("ekran görüntüsü 1-mp4.{ext}"));
            for op in [
                "trim",
                "crop",
                "rotate",
                "resize",
                "speed",
                "mute",
                "strip",
                "redact",
                "bleep",
                "normalize",
            ] {
                let out = at(&format!("{op}.{ext}"));
                e.apply(&whole(op), &from, &out)
                    .unwrap_or_else(|x| panic!("{op} {ext}: {x}"));
                let o = e.info(&out).unwrap();
                let seconds = if matches!(op, "trim" | "speed") {
                    2.
                } else {
                    4.
                };
                assert!(
                    (o.duration - seconds).abs() < 0.35,
                    "{op} {ext}: {}",
                    o.duration
                );
                match op {
                    "crop" => assert_eq!((o.width, o.height), (320, 180)),
                    "rotate" => assert_eq!((o.width, o.height), (360, 640)),
                    "resize" => assert_eq!((o.width, o.height), (320, 180)),
                    "mute" => assert!(o.audio.is_none()),
                    _ => assert!(o.audio.is_some(), "{op} {ext}"),
                }
            }
        }
        // The middle is black for as long as it was asked, and the corner is not.
        let busy = at("desen.mp4");
        make(
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=640x360:r=25:d=4,noise=alls=90:allf=t",
                "-c:v",
                "libx264",
                "-crf",
                "10",
                "-pix_fmt",
                "yuv420p",
            ],
            &busy,
        );
        for mode in ["solid", "blur", "pixels"] {
            let out = at(&format!("gizli-{mode}.mp4"));
            let hide = Job {
                mode: mode.into(),
                areas: vec![Area {
                    start: Some(1.),
                    end: Some(2.),
                    ..area.clone()
                }],
                ..job("redact")
            };
            e.apply(&hide, &busy, &out).unwrap();
            let look = |file: &Path, t: f64, at_: &str| {
                let o = command(&e.tools.ffmpeg)
                    .args(["-v", "error", "-ss", &n(t), "-i"])
                    .arg(file)
                    .args([
                        "-frames:v",
                        "1",
                        "-vf",
                        &format!("crop=120:80:{at_}"),
                        "-pix_fmt",
                        "gray",
                        "-f",
                        "rawvideo",
                        "-",
                    ])
                    .output()
                    .unwrap()
                    .stdout;
                assert_eq!(o.len(), 9600);
                o
            };
            let far = |a: &[u8], b: &[u8]| {
                a.iter()
                    .zip(b)
                    .map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs() as f64)
                    .sum::<f64>()
                    / a.len() as f64
            };
            let changed = far(&look(&out, 1.5, "260:140"), &look(&busy, 1.5, "260:140"));
            assert!(changed > 14., "{mode}: {changed}");
            assert!(
                far(&look(&out, 3., "260:140"), &look(&busy, 3., "260:140")) < 10.,
                "{mode} later"
            );
            assert!(
                far(&look(&out, 1.5, "0:0"), &look(&busy, 1.5, "0:0")) < 10.,
                "{mode} corner"
            );
            if mode == "solid" {
                assert!(look(&out, 1.5, "260:140").iter().all(|p| *p < 24));
            }
        }
        // Sound: every tool, and what is cut out is silent.
        for op in ["trim", "speed", "mono", "strip", "bleep", "normalize"] {
            for ext in ["flac", "mp3", "ogg", "opus"] {
                let from = if ext == "flac" {
                    song.clone()
                } else {
                    at(&format!("şarkı-flac.{ext}"))
                };
                let ranged = Job {
                    end: Some(2.5),
                    mode: "mute".into(),
                    ..whole(op)
                };
                e.apply(&ranged, &from, &at(&format!("ses-{op}.{ext}")))
                    .unwrap_or_else(|x| panic!("{op} {ext}: {x}"));
            }
        }
        let level = |file: &Path, from: &str| {
            let o = command(&e.tools.ffmpeg)
                .args(["-hide_banner", "-ss", from, "-t", "0.6", "-i"])
                .arg(file)
                .args(["-af", "volumedetect", "-f", "null", "-"])
                .output()
                .unwrap();
            let log = String::from_utf8_lossy(&o.stderr).into_owned();
            log.split("max_volume: ")
                .nth(1)
                .and_then(|s| s.split(' ').next()?.parse::<f64>().ok())
                .unwrap_or(-999.)
        };
        assert!(
            level(&at("ses-bleep.flac"), "1.2") < -80.
                && level(&at("ses-bleep.flac"), "0.2") > -60.
        );
        assert!(level(&at("ses-normalize.flac"), "1") > level(&song, "1") + 6.);
        // Sizes that were asked for.
        let big = at("büyük.mp4");
        make(
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=1280x720:r=30:d=6,noise=alls=20:allf=t",
                "-f",
                "lavfi",
                "-i",
                "sine=440:d=6",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "12",
                "-pix_fmt",
                "yuv420p",
            ],
            &big,
        );
        let size = |p: &Path| p.metadata().unwrap().len();
        e.apply(
            &Job {
                megabytes: Some(0.8),
                ..job("fit")
            },
            &big,
            &at("sığan.mp4"),
        )
        .unwrap();
        assert!(size(&at("sığan.mp4")) <= 800_000);
        e.apply(&job("compress"), &big, &at("küçük.mp4")).unwrap();
        assert!(size(&at("küçük.mp4")) * 10 < size(&big) * 9);
        assert!(
            e.apply(
                &Job {
                    megabytes: Some(900.),
                    ..job("fit")
                },
                &big,
                &at("x.mp4")
            )
            .is_err()
        );
        // Parts and one whole again, from different shapes.
        let parts = e
            .split(&film, 3, &|k| at(&format!("parça {k}.mp4")))
            .unwrap();
        assert_eq!(parts.len(), 3);
        e.join(
            &[parts[0].clone(), odd.clone(), film.clone()],
            &at("birleşik.mp4"),
        )
        .unwrap();
        let o = e.info(&at("birleşik.mp4")).unwrap();
        assert!(
            (o.duration - 7.33).abs() < 0.4 && (o.width, o.height) == (640, 360),
            "{o:?}"
        );
        e.join(&[song.clone(), at("şarkı-flac.mp3")], &at("birleşik.mp3"))
            .unwrap();
        // The very end has a picture too.
        for t in [0., 2., 4., 99.] {
            let out = at(&format!("kare{t}.jpg"));
            e.frame(&film, t, &out).unwrap();
        }
        let tiff = at("resim.tiff");
        make(
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=64x64:d=1",
                "-frames:v",
                "1",
            ],
            &tiff,
        );
        e.picture(&tiff, &at("resim.png")).unwrap();
        // Nothing of the title is left.
        for f in [at("strip.mp4"), at("redact.mp4"), at("ses-strip.flac")] {
            assert!(
                !std::fs::read(&f).unwrap().windows(5).any(|w| w == b"gizli"),
                "{}",
                f.display()
            );
        }
        std::fs::write(at("bozuk.mp4"), b"not a film").unwrap();
        assert!(e.info(&at("bozuk.mp4")).is_err());
        // Stopping ends the program and says so.
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(400));
                work.cancel();
            });
            assert_eq!(
                e.apply(&job("convert"), &big, &at("dur.webm")).unwrap_err(),
                "cancelled"
            );
        });
    }
}
