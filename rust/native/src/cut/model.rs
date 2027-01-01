//! A film being cut, and the FFmpeg filters it becomes. The preview and the finished file come from the same
//! filters, at different sizes.
use crate::{
    common::Result,
    ink::{self, Side, Writing},
    media::{self, num},
};
use serde::{Deserialize, Serialize};
use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};
use tiny_skia::{Pixmap, Stroke, Transform};

/// A stretch of a film or a picture in the main line.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Clip {
    pub path: PathBuf,
    pub still: bool,
    pub sound: bool,
    /// The length of the whole file.
    pub full: f64,
    /// What of it is used, in its own seconds.
    pub from: f64,
    pub to: f64,
    pub speed: f64,
    pub volume: f64,
    /// 0 black bars, 1 blurred bars, 2 fills the picture.
    pub fit: usize,
    pub turn: u32,
    pub mirror: bool,
    pub bright: f64,
    pub contrast: f64,
    pub colour: f64,
    pub look: usize,
    /// Seconds in which it takes over from the one before, and how.
    pub blend: f64,
    pub blend_kind: usize,
}
impl Default for Clip {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            still: false,
            sound: false,
            full: 0.,
            from: 0.,
            to: 0.,
            speed: 1.,
            volume: 1.,
            fit: 0,
            turn: 0,
            mirror: false,
            bright: 0.,
            contrast: 1.,
            colour: 1.,
            look: 0,
            blend: 0.,
            blend_kind: 0,
        }
    }
}
impl Clip {
    pub fn length(&self) -> f64 {
        ((self.to - self.from) / self.speed).max(0.04)
    }
}
pub const BLENDS: [&str; 8] = [
    "fade",
    "fadeblack",
    "dissolve",
    "wipeleft",
    "slideleft",
    "smoothup",
    "circleopen",
    "pixelize",
];
pub const LOOKS: [&str; 6] = [
    "",
    "hue=s=0",
    "colorbalance=rs=.12:gs=.03:bs=-.12",
    "colorbalance=rs=-.1:bs=.14",
    "curves=preset=vintage",
    "eq=contrast=1.25:saturation=1.35",
];

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Text {
    pub text: String,
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    /// Part of the picture's height.
    pub size: f32,
    pub side: Side,
    pub color: [u8; 4],
    pub edge: [u8; 4],
    pub edge_width: f32,
    pub back: [u8; 4],
}
impl Default for Text {
    fn default() -> Self {
        Self {
            text: String::new(),
            family: ink::OWN_FONT.into(),
            bold: true,
            italic: false,
            size: 0.09,
            side: Side::Middle,
            color: [255; 4],
            edge: [0, 0, 0, 255],
            edge_width: 0.06,
            back: [0; 4],
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub enum Kind {
    Text(Text),
    Picture,
    Film { sound: bool },
    Sound,
}
/// Something laid over the main line.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Item {
    pub kind: Kind,
    pub path: PathBuf,
    pub at: f64,
    pub length: f64,
    /// Where it begins in its file, and how long that is.
    pub from: f64,
    pub full: f64,
    pub volume: f64,
    /// Its middle and its width, as parts of the picture.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub opacity: f32,
    pub fade_in: f64,
    pub fade_out: f64,
}
impl Item {
    pub fn new(kind: Kind, at: f64, length: f64) -> Self {
        Self {
            kind,
            path: PathBuf::new(),
            at,
            length,
            from: 0.,
            full: 0.,
            volume: 1.,
            x: 0.5,
            y: 0.5,
            width: 0.35,
            opacity: 1.,
            fade_in: 0.,
            fade_out: 0.,
        }
    }
    pub fn end(&self) -> f64 {
        self.at + self.length
    }
    pub fn seen(&self) -> bool {
        self.kind != Kind::Sound
    }
    /// The most it can last.
    pub fn most(&self) -> f64 {
        match self.kind {
            Kind::Film { .. } | Kind::Sound => self.full - self.from,
            _ => f64::INFINITY,
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Project {
    pub size: [u32; 2],
    pub fps: u32,
    pub clips: Vec<Clip>,
    pub items: Vec<Item>,
}
impl Default for Project {
    fn default() -> Self {
        Self {
            size: [1920, 1080],
            fps: 30,
            clips: vec![],
            items: vec![],
        }
    }
}
/// What FFmpeg is given: its inputs, and the filters that end in [v] and in [a].
pub struct Recipe {
    pub inputs: Vec<String>,
    pub picture: String,
    pub sound: String,
}
impl Project {
    /// The seconds a clip shares with the one before it.
    pub fn blend(&self, i: usize) -> f64 {
        match i.checked_sub(1).and_then(|b| self.clips.get(b)) {
            Some(before) => self.clips[i]
                .blend
                .min(before.length() / 2.)
                .min(self.clips[i].length() / 2.),
            None => 0.,
        }
    }
    /// When each clip begins.
    pub fn starts(&self) -> Vec<f64> {
        let mut at = 0.;
        (0..self.clips.len())
            .map(|i| {
                let start = at - self.blend(i);
                at = start + self.clips[i].length();
                start
            })
            .collect()
    }
    /// The main line decides, when there is one.
    pub fn length(&self) -> f64 {
        match (self.starts().last(), self.clips.last()) {
            (Some(at), Some(c)) => at + c.length(),
            _ => self.items.iter().map(Item::end).fold(0., f64::max),
        }
    }
    /// The clip at a moment, and the moment inside it.
    pub fn clip_at(&self, t: f64) -> Option<(usize, f64)> {
        let starts = self.starts();
        let i = starts.iter().rposition(|s| *s <= t + 1e-6)?;
        let inside = t - starts[i];
        (inside < self.clips[i].length()).then_some((i, inside))
    }
    /// Cuts the clip at a moment in two.
    pub fn split(&mut self, t: f64) -> bool {
        let Some((i, inside)) = self.clip_at(t) else {
            return false;
        };
        let c = &mut self.clips[i];
        if inside < 0.1 || c.length() - inside < 0.1 {
            return false;
        }
        let mut second = c.clone();
        let middle = c.from + inside * c.speed;
        c.to = middle;
        second.from = middle;
        second.blend = 0.;
        self.clips.insert(i + 1, second);
        true
    }
    /// What is left from `t` on, and not much more than `most` seconds of it. Blends already under way
    /// begin anew, which only the preview shows.
    pub fn slice(&self, t: f64, most: f64) -> Project {
        let (starts, blends): (_, Vec<f64>) = (
            self.starts(),
            (0..self.clips.len()).map(|i| self.blend(i)).collect(),
        );
        let mut p = Project {
            size: self.size,
            fps: self.fps,
            ..Project::default()
        };
        for (i, c) in self.clips.iter().enumerate() {
            let (start, end) = (starts[i], starts[i] + c.length());
            if end - t < 0.04 || start > t + most {
                continue;
            }
            let mut c = c.clone();
            c.blend = blends[i];
            if start < t {
                c.from += (t - start) * c.speed;
                c.blend = (start + blends[i] - t).max(0.);
            }
            // A blend takes at most half of a clip, and the rest of the time has to stay right.
            let most = match p.clips.last() {
                Some(before) => (before.length() / 2.).min(c.length() / 2.),
                None => 0.,
            };
            if c.blend > most && !p.clips.is_empty() {
                c.from += (c.blend - most) * c.speed;
                c.blend = most.min(c.length() / 2.);
            }
            p.clips.push(c);
        }
        for item in &self.items {
            if item.end() - t < 0.04 || item.at > t + most {
                continue;
            }
            let mut item = item.clone();
            item.at -= t;
            if item.at < 0. {
                item.from -= item.at;
                item.length += item.at;
                item.fade_in = (item.fade_in + item.at).max(0.);
                item.at = 0.;
            }
            p.items.push(item);
        }
        p
    }
    /// The filters for a picture of this size. Texts are drawn into `dir` and come in as pictures.
    pub fn recipe(&self, [w, h]: [u32; 2], dir: &Path) -> Result<Recipe> {
        let (w, h, fps) = (w & !1, h & !1, self.fps);
        let length = self.length();
        let mut inputs: Vec<String> = vec![];
        let mut count = 0;
        let mut add = |before: &[String], path: &Path| {
            inputs.extend_from_slice(before);
            inputs.extend(["-i".into(), path.to_string_lossy().into()]);
            count += 1;
            count - 1
        };
        let still = |length: f64| -> Vec<String> {
            [
                "-loop",
                "1",
                "-framerate",
                &fps.to_string(),
                "-t",
                &num(length + 0.2),
            ]
            .map(Into::into)
            .into()
        };
        let part = |from: f64, length: f64| -> Vec<String> {
            ["-ss", &num(from), "-t", &num(length)]
                .map(Into::into)
                .into()
        };
        let (mut g, mut heard): (Vec<String>, Vec<String>) = (vec![], vec![]);
        for (i, c) in self.clips.iter().enumerate() {
            let len = num(c.length());
            let n = if c.still {
                add(&still(c.length()), &c.path)
            } else {
                add(&part(c.from, c.to - c.from + 0.2), &c.path)
            };
            let mut v = format!("[{n}:v:0]setpts=(PTS-STARTPTS)/{}", num(c.speed));
            v += match c.turn % 360 {
                90 => ",transpose=1",
                180 => ",hflip,vflip",
                270 => ",transpose=2",
                _ => "",
            };
            if c.mirror {
                v += ",hflip";
            }
            let (inner, outer) = (
                format!("scale={w}:{h}:force_original_aspect_ratio=decrease"),
                format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}"),
            );
            v += &match c.fit {
                1 => format!(
                    ",split[f{i}][b{i}];[b{i}]{outer},boxblur={}:2[c{i}];[f{i}]{inner}[d{i}];[c{i}][d{i}]overlay=(W-w)/2:(H-h)/2",
                    (h / 27).max(2)
                ),
                2 => format!(",{outer}"),
                _ => format!(",{inner},pad={w}:{h}:(ow-iw)/2:(oh-ih)/2"),
            };
            if c.bright != 0. || c.contrast != 1. || c.colour != 1. {
                v += &format!(
                    ",eq=brightness={}:contrast={}:saturation={}",
                    num(c.bright),
                    num(c.contrast),
                    num(c.colour)
                );
            }
            if let Some(look) = LOOKS.get(c.look).filter(|l| !l.is_empty()) {
                v += &format!(",{look}");
            }
            g.push(format!(
                "{v},setsar=1,fps={fps},format=yuv420p,tpad=stop_mode=clone:stop_duration=1,trim=duration={len},setpts=PTS-STARTPTS,settb=AVTB[v{i}]"
            ));
            heard.push(if c.sound && c.volume > 0. {
                format!(
                    "[{n}:a:0]asetpts=PTS-STARTPTS,{},volume={},aresample=48000:async=1:first_pts=0,aformat=sample_fmts=fltp:channel_layouts=stereo,apad,atrim=duration={len},asetpts=PTS-STARTPTS[a{i}]",
                    tempo(c.speed), num(c.volume)
                )
            } else {
                format!("anullsrc=r=48000:cl=stereo,atrim=duration={len},aformat=sample_fmts=fltp:channel_layouts=stereo[a{i}]")
            });
        }
        if self.clips.is_empty() {
            let len = num(length.max(0.1));
            g.push(format!(
                "color=black:s={w}x{h}:r={fps}:d={len},format=yuv420p,setsar=1,settb=AVTB[v0]"
            ));
            heard.push(format!("anullsrc=r=48000:cl=stereo,atrim=duration={len},aformat=sample_fmts=fltp:channel_layouts=stereo[a0]"));
        }
        // Clips without a blend go together first, then the blends follow.
        let (mut v, mut a, mut at) = (
            "v0".to_owned(),
            "a0".to_owned(),
            self.clips.first().map_or(length, Clip::length),
        );
        let mut i = 1;
        while i < self.clips.len() {
            let blend = self.blend(i);
            let to = format!("j{i}");
            if blend >= 0.05 {
                let kind = BLENDS[self.clips[i].blend_kind.min(BLENDS.len() - 1)];
                g.push(format!("[{v}][v{i}]xfade=transition={kind}:duration={}:offset={},fps={fps},settb=AVTB[v{to}]", num(blend), num(at - blend)));
                heard.push(format!(
                    "[{a}][a{i}]acrossfade=d={}:c1=tri:c2=tri[a{to}]",
                    num(blend)
                ));
                at += self.clips[i].length() - blend;
                i += 1;
            } else {
                let (mut vs, mut sounds) = (format!("[{v}]"), format!("[{a}]"));
                let mut n = 1;
                while i < self.clips.len() && self.blend(i) < 0.05 {
                    vs += &format!("[v{i}]");
                    sounds += &format!("[a{i}]");
                    at += self.clips[i].length();
                    n += 1;
                    i += 1;
                }
                g.push(format!("{vs}concat=n={n}:v=1:a=0[w{to}]"));
                heard.push(format!("{sounds}concat=n={n}:v=0:a=1[a{to}]"));
                g.push(format!("[w{to}]fps={fps},settb=AVTB[v{to}]"));
            }
            (v, a) = (format!("v{to}"), format!("a{to}"));
        }
        let mut sounds = vec![];
        for (i, item) in self.items.iter().enumerate() {
            if item.at >= length {
                continue;
            }
            let (from, end) = (num(item.at), num(item.end().min(length)));
            let drawn;
            let n = match &item.kind {
                Kind::Text(text) => {
                    let Some(path) = draw(text, h, dir)? else {
                        continue;
                    };
                    drawn = path;
                    add(&still(item.length), &drawn)
                }
                Kind::Picture => add(&still(item.length), &item.path),
                _ => add(&part(item.from, item.length), &item.path),
            };
            let fades = |name: &str, more: &str| {
                let mut f = String::new();
                if item.fade_in > 0. {
                    f += &format!(",{name}=t=in:st=0:d={}{more}", num(item.fade_in));
                }
                if item.fade_out > 0. {
                    f += &format!(
                        ",{name}=t=out:st={}:d={}{more}",
                        num((item.length - item.fade_out).max(0.)),
                        num(item.fade_out)
                    );
                }
                f
            };
            if item.seen() {
                let scale = match item.kind {
                    Kind::Text(_) => String::new(),
                    _ => format!(",scale={}:-1", ((w as f32 * item.width) as u32).max(2)),
                };
                let opacity = if item.opacity < 1. {
                    format!(",colorchannelmixer=aa={}", num(item.opacity as f64))
                } else {
                    String::new()
                };
                g.push(format!(
                    "[{n}:v:0]setpts=PTS-STARTPTS{scale},fps={fps},format=rgba{opacity}{},setpts=PTS+{from}/TB[o{i}]",
                    fades("fade", ":alpha=1")
                ));
                g.push(format!(
                    "[{v}][o{i}]overlay=x=W*{}-w/2:y=H*{}-h/2:eof_action=pass:enable='between(t,{from},{end})'[p{i}]",
                    num(item.x as f64), num(item.y as f64)
                ));
                v = format!("p{i}");
            }
            if matches!(item.kind, Kind::Sound | Kind::Film { sound: true }) && item.volume > 0. {
                let at = (item.at * 1000.).round();
                heard.push(format!("[{n}:a:0]asetpts=PTS-STARTPTS,aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,volume={}{},adelay={at}:all=1[s{i}]",
                    num(item.volume), fades("afade", "")
                ));
                sounds.push(format!("[s{i}]"));
            }
        }
        g.push(format!("[{v}]format=yuv420p[v]"));
        heard.push(if sounds.is_empty() {
            format!("[{a}]anull[a]")
        } else {
            format!(
                "[{a}]{}amix=inputs={}:duration=first:normalize=0,alimiter=limit=0.97:level=0[a]",
                sounds.concat(),
                sounds.len() + 1
            )
        });
        Ok(Recipe {
            inputs,
            picture: g.join(";"),
            sound: heard.join(";"),
        })
    }
}
fn tempo(speed: f64) -> String {
    let mut left = speed;
    let mut chain = vec![];
    while left < 0.5 {
        chain.push("atempo=0.5".to_owned());
        left /= 0.5;
    }
    while left > 2. {
        chain.push("atempo=2".to_owned());
        left /= 2.;
    }
    chain.push(format!("atempo={}", num(left)));
    chain.join(",")
}
/// The text for a picture of this height.
pub fn picture(t: &Text, height: u32) -> Option<Pixmap> {
    let size = t.size * height as f32;
    let (path, [w, h]) = ink::write(&Writing {
        text: &t.text,
        family: &t.family,
        bold: t.bold,
        italic: t.italic,
        size,
        side: t.side,
    });
    let path = path?;
    let edge = t.edge_width * size;
    let gap = edge.ceil() + size * 0.25;
    let mut map = Pixmap::new(
        (w + gap * 2.).ceil().min(8192.) as u32,
        (h + gap * 2.).ceil().min(8192.) as u32,
    )?;
    if t.back[3] > 0 {
        let [r, g, b, a] = t.back;
        map.fill(tiny_skia::Color::from_rgba8(r, g, b, a));
    }
    let at = Transform::from_translate(gap, gap);
    if edge > 0. && t.edge[3] > 0 {
        let stroke = Stroke {
            width: edge * 2.,
            line_join: tiny_skia::LineJoin::Round,
            ..Stroke::default()
        };
        map.stroke_path(&path, &ink::paint(t.edge), &stroke, at, None);
    }
    map.fill_path(
        &path,
        &ink::paint(t.color),
        tiny_skia::FillRule::Winding,
        at,
        None,
    );
    Some(map)
}
/// Writes the text's picture, once for each look.
fn draw(t: &Text, height: u32, dir: &Path) -> Result<Option<PathBuf>> {
    let mut hash = std::hash::DefaultHasher::new();
    (serde_json::to_string(t)?, height).hash(&mut hash);
    let path = dir.join(format!("text-{:016x}.png", hash.finish()));
    if !path.exists() {
        let Some(map) = picture(t, height) else {
            return Ok(None);
        };
        std::fs::write(&path, map.encode_png()?)?;
    }
    Ok(Some(path))
}
/// A clip of a file, or why there is none.
pub fn clip(tools: &media::Tools, path: &Path) -> Result<Clip> {
    let still = media::is(path, media::PICTURE);
    let info = media::probe(tools, &path.to_string_lossy())?;
    if !info.picture() {
        return Err("No picture".into());
    }
    let full = if still { 5. } else { info.duration };
    if full <= 0. {
        return Err("No length".into());
    }
    Ok(Clip {
        path: path.into(),
        still,
        sound: !still && !info.audio.is_empty(),
        full,
        to: full,
        ..Clip::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project(lengths: &[f64]) -> Project {
        Project {
            clips: lengths
                .iter()
                .map(|l| Clip {
                    to: *l,
                    full: *l,
                    ..Clip::default()
                })
                .collect(),
            ..Project::default()
        }
    }
    #[test]
    fn blends_overlap() {
        let mut p = project(&[4., 4., 1.]);
        p.clips[1].blend = 1.;
        p.clips[2].blend = 3.;
        assert_eq!(p.starts(), [0., 3., 6.5]);
        assert_eq!(p.length(), 7.5);
        p.clips[0].blend = 2.;
        assert_eq!(p.length(), 7.5);
    }
    #[test]
    fn splits_at_the_right_place() {
        let mut p = project(&[4., 4.]);
        p.clips[1].speed = 2.;
        assert!(p.split(5.));
        assert_eq!((p.clips[1].to, p.clips[2].from, p.length()), (2., 2., 6.));
        assert!(!p.split(4.02) && !p.split(50.));
    }
    #[test]
    fn slices() {
        let mut p = project(&[4., 4.]);
        p.clips[1].blend = 1.;
        p.items.push(Item {
            from: 1.,
            ..Item::new(Kind::Sound, 2., 3.)
        });
        let s = p.slice(3.5, 60.);
        assert!((s.length() - (p.length() - 3.5)).abs() < 1e-9);
        assert_eq!(
            (s.clips[0].from, s.clips[1].from, s.clips[1].blend),
            (3.5, 0.75, 0.25)
        );
        assert_eq!(
            (s.items[0].at, s.items[0].from, s.items[0].length),
            (0., 2.5, 1.5)
        );
        assert_eq!(p.slice(0., 1.).clips.len(), 1);
    }
    /// Renders a film with everything in it and looks at what came out.
    #[test]
    fn renders() -> Result<()> {
        let Some(tools) = media::Tools::find() else {
            return Ok(());
        };
        let dir = std::env::temp_dir().join(format!("reminote-cut-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let make = |args: &str, name: &str| -> Result<PathBuf> {
            let path = dir.join(name);
            assert!(
                tools
                    .run()
                    .args(["-loglevel", "error"])
                    .args(args.split(' '))
                    .arg(&path)
                    .status()?
                    .success()
            );
            Ok(path)
        };
        let film = make(
            "-f lavfi -i color=red:s=320x180:r=25:d=3 -f lavfi -i sine=d=3 -pix_fmt yuv420p",
            "a b's.mp4",
        )?;
        let picture = make("-f lavfi -i color=blue:s=100x200:d=1 -frames:v 1", "b.png")?;
        let song = make("-f lavfi -i sine=f=900:d=9", "c.wav")?;
        let mut p = Project {
            size: [320, 180],
            ..Project::default()
        };
        p.clips = vec![
            clip(&tools, &film)?,
            clip(&tools, &picture)?,
            clip(&tools, &film)?,
            clip(&tools, &film)?,
        ];
        p.clips[0].fit = 1;
        p.clips[0].look = 4;
        p.clips[1].blend = 1.;
        p.clips[1].fit = 2;
        p.clips[2].speed = 3.;
        p.clips[3].turn = 90;
        p.clips[3].bright = 0.1;
        p.items.push(Item {
            fade_in: 0.3,
            fade_out: 0.3,
            ..Item::new(
                Kind::Text(Text {
                    text: "Şöyle:\n'ğ' %{x}".into(),
                    back: [0, 255, 0, 255],
                    ..Text::default()
                }),
                1.,
                2.,
            )
        });
        p.items.push(Item {
            path: film.clone(),
            full: 3.,
            opacity: 0.5,
            ..Item::new(Kind::Film { sound: true }, 4., 2.)
        });
        p.items.push(Item {
            path: song,
            full: 9.,
            volume: 0.3,
            fade_out: 1.,
            ..Item::new(Kind::Sound, 0.5, 20.)
        });
        assert_eq!(p.length(), 11.);
        for (p, name) in [(p.slice(2.5, 60.), "part.mp4"), (p, "all.mp4")] {
            let r = p.recipe(p.size, &dir)?;
            let out = tools
                .run()
                .args(["-loglevel", "error"])
                .args(&r.inputs)
                .args([
                    "-filter_complex",
                    &format!("{};{}", r.picture, r.sound),
                    "-map",
                    "[v]",
                    "-map",
                    "[a]",
                ])
                .arg(dir.join(name))
                .stderr(std::process::Stdio::piped())
                .output()?;
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let info = media::probe(&tools, &dir.join(name).to_string_lossy())?;
            assert!(
                (info.duration - p.length()).abs() < 0.15,
                "{name}: {} {}",
                info.duration,
                p.length()
            );
            assert_eq!((info.width, info.height, info.audio.len()), (320, 180, 1));
        }
        let pixel = |at: &str| -> Result<Vec<u8>> {
            Ok(tools
                .run()
                .args(["-loglevel", "error", "-ss", at, "-i"])
                .arg(dir.join("all.mp4"))
                .args([
                    "-frames:v",
                    "1",
                    "-vf",
                    "crop=4:4:158:65,scale=1:1",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgb24",
                    "pipe:1",
                ])
                .output()?
                .stdout)
        };
        // The text's green ground at 1.5 s, the blue picture at 3.5 s.
        let (green, blue) = (pixel("1.9")?, pixel("3.6")?);
        assert!(green[1] > 150 && green[0] < 100, "{green:?}");
        assert!(blue[2] > 180 && blue[0] < 60, "{blue:?}");
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
