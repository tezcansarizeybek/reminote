//! Finding FFmpeg, asking it about a file and running it.
use crate::common::Result;
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Clone)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}
impl Tools {
    pub fn find() -> Option<Self> {
        let find = |name: &str| {
            let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
            let usual: &[&str] = if cfg!(target_os = "macos") {
                &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"]
            } else {
                &[]
            };
            std::env::var_os("REMINOTE_FFMPEG_DIR")
                .map(PathBuf::from)
                .into_iter()
                .chain(
                    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                        .filter(|p| p.is_absolute()),
                )
                .chain(usual.iter().map(PathBuf::from))
                .map(|dir| dir.join(&name))
                .find(|p| p.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
        };
        Some(Self {
            ffmpeg: find("ffmpeg")?,
            ffprobe: find("ffprobe")?,
        })
    }
    /// FFmpeg with the options every call has.
    pub fn run(&self) -> Command {
        let mut c = command(&self.ffmpeg);
        c.args(["-hide_banner", "-y"]);
        c
    }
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// There is a moving picture, and not only an album's cover.
    pub video: bool,
    pub cover: bool,
    /// The name of each sound track.
    pub audio: Vec<String>,
    /// The name of each subtitle track, and whether it is text.
    pub subtitles: Vec<(String, bool)>,
    pub title: Option<String>,
}
impl Info {
    pub fn picture(&self) -> bool {
        self.video || self.cover
    }
}
pub fn probe(tools: &Tools, source: &str) -> Result<Info> {
    let out = command(&tools.ffprobe)
        .args([
            "-v",
            "error",
            "-of",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(source)
        .stderr(Stdio::piped())
        .output()?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(said.lines().last().unwrap_or("ffprobe").to_owned().into());
    }
    let info = parse(&serde_json::from_slice(&out.stdout)?);
    if !info.picture() && info.audio.is_empty() {
        return Err("No sound or video".into());
    }
    Ok(info)
}
fn number(v: &Value) -> f64 {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n: &f64| n.is_finite())
        .unwrap_or(0.)
}
fn parse(json: &Value) -> Info {
    let mut info = Info {
        duration: number(&json["format"]["duration"]).max(0.),
        title: json["format"]["tags"]["title"].as_str().map(str::to_owned),
        ..Info::default()
    };
    for s in json["streams"].as_array().into_iter().flatten() {
        let name = || {
            let tags = &s["tags"];
            [&tags["title"], &tags["language"], &s["codec_name"]]
                .into_iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(" · ")
        };
        match s["codec_type"].as_str() {
            Some("video") if !info.video => {
                let cover = s["disposition"]["attached_pic"] == 1;
                if cover && info.cover {
                    continue;
                }
                info.cover = cover;
                info.video = !cover;
                info.width = number(&s["width"]) as u32;
                info.height = number(&s["height"]) as u32;
                // Pixels that are not square.
                if let Some((a, b)) = s["sample_aspect_ratio"]
                    .as_str()
                    .and_then(|r| r.split_once(':'))
                    .and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?)))
                    .filter(|(a, b)| *a > 0. && *b > 0. && a != b)
                {
                    info.width = (info.width as f64 * a / b).round() as u32;
                }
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
                info.fps = ["avg_frame_rate", "r_frame_rate"]
                    .iter()
                    .filter_map(|k| s[k].as_str()?.split_once('/'))
                    .filter_map(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
                    .find(|f| f.is_finite() && (1. ..=240.).contains(f))
                    .unwrap_or(25.);
            }
            Some("audio") => info.audio.push(name()),
            Some("subtitle") => {
                let text = !matches!(
                    s["codec_name"].as_str(),
                    Some("hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub") | None
                );
                info.subtitles.push((name(), text));
            }
            _ => {}
        }
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reads_what_ffprobe_says() {
        let info = parse(&json!({
            "format": {"duration": "12.5"},
            "streams": [
                {"codec_type": "video", "width": 1920, "height": 1080, "avg_frame_rate": "30000/1001",
                 "side_data_list": [{"rotation": -90}]},
                {"codec_type": "audio", "codec_name": "aac", "tags": {"language": "tur"}},
                {"codec_type": "subtitle", "codec_name": "subrip"},
                {"codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle"}
            ]
        }));
        assert_eq!((info.width, info.height, info.duration), (1080, 1920, 12.5));
        assert!((info.fps - 29.97).abs() < 0.01);
        assert_eq!(info.audio, ["tur · aac"]);
        assert_eq!(
            info.subtitles.iter().map(|s| s.1).collect::<Vec<_>>(),
            [true, false]
        );
    }
    #[test]
    fn a_cover_is_not_a_film() {
        let info = parse(&json!({"streams": [
            {"codec_type": "audio", "codec_name": "mp3"},
            {"codec_type": "video", "width": 500, "height": 500, "disposition": {"attached_pic": 1}}
        ]}));
        assert!(!info.video && info.cover);
    }
}
