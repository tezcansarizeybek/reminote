//! A picture made of layers, how it is drawn and how it becomes SVG.
use crate::{
    common::Result,
    ink::{self, Side, Writing},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use image::RgbaImage;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::{
    collections::HashMap,
    fmt::Write,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LinearGradient, Path, PathBuilder,
    PathSegment, Pixmap, PixmapPaint, Point, SpreadMode, Stroke, Transform,
};

/// The pixels of an image layer. Every change gives them a new number, by which the cache knows them.
#[derive(Clone)]
pub struct Pic {
    pub image: RgbaImage,
    pub version: u64,
}
impl Pic {
    pub fn new(image: RgbaImage) -> Arc<Self> {
        Arc::new(Self {
            image,
            version: fresh(),
        })
    }
}
fn fresh() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Relaxed)
}
impl PartialEq for Pic {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
    }
}
impl Serialize for Pic {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let png = png(&self.image).map_err(serde::ser::Error::custom)?;
        s.serialize_str(&BASE64_STANDARD.encode(png))
    }
}
impl<'de> Deserialize<'de> for Pic {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let bytes = BASE64_STANDARD
            .decode(String::deserialize(d)?)
            .map_err(D::Error::custom)?;
        let image = image::load_from_memory(&bytes).map_err(D::Error::custom)?;
        Ok(Self {
            image: image.into_rgba8(),
            version: fresh(),
        })
    }
}
pub fn png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut bytes = std::io::Cursor::new(vec![]);
    image.write_to(&mut bytes, image::ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Adjust {
    /// All from -1 to 1, with 0 for the picture as it is.
    pub light: f32,
    pub contrast: f32,
    pub colour: f32,
    pub warmth: f32,
    pub tint: f32,
    /// 0 to 1
    pub vignette: f32,
    /// In pixels of the image.
    pub blur: f32,
    pub sharpen: f32,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub struct Node {
    /// In parts of the layer's box.
    pub at: [f32; 2],
    /// The handles, as steps from there. Both zero for a corner.
    pub before: [f32; 2],
    pub after: [f32; 2],
}
impl Node {
    pub fn corner(at: [f32; 2]) -> Self {
        Self {
            at,
            before: [0.; 2],
            after: [0.; 2],
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub enum Form {
    Rect {
        round: f32,
    },
    Ellipse,
    Polygon {
        sides: u32,
    },
    Star {
        points: u32,
        inner: f32,
    },
    /// From the left middle to the right middle of its box.
    Line,
    Arrow,
    Free {
        nodes: Vec<Node>,
        closed: bool,
    },
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Shape {
    pub form: Form,
    pub fill: [u8; 4],
    /// A second colour makes a gradient, in this direction in degrees.
    pub second: Option<[u8; 4]>,
    pub direction: f32,
    pub stroke: [u8; 4],
    pub width: f32,
    pub dashed: bool,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Text {
    pub text: String,
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub size: f32,
    pub side: Side,
    pub color: [u8; 4],
    pub edge: [u8; 4],
    pub edge_width: f32,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub enum Body {
    Image { pic: Arc<Pic>, adjust: Adjust },
    Shape(Shape),
    Text(Text),
}
pub const BLENDS: [(BlendMode, &str); 8] = [
    (BlendMode::SourceOver, "normal"),
    (BlendMode::Multiply, "multiply"),
    (BlendMode::Screen, "screen"),
    (BlendMode::Overlay, "overlay"),
    (BlendMode::Darken, "darken"),
    (BlendMode::Lighten, "lighten"),
    (BlendMode::SoftLight, "soft-light"),
    (BlendMode::Difference, "difference"),
];
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: f32,
    pub blend: usize,
    /// The middle and the size of its box in the picture's pixels, and how far it is turned in degrees.
    pub at: [f32; 2],
    pub size: [f32; 2],
    pub angle: f32,
    pub mirror: [bool; 2],
    pub body: Body,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub size: [u32; 2],
    pub back: [u8; 4],
    /// The lowest first.
    pub layers: Vec<Layer>,
}
impl Default for Doc {
    fn default() -> Self {
        Self {
            size: [1600, 1000],
            back: [255; 4],
            layers: vec![],
        }
    }
}
impl Layer {
    pub fn new(name: &str, at: [f32; 2], size: [f32; 2], body: Body) -> Self {
        Self {
            name: name.into(),
            visible: true,
            locked: false,
            opacity: 1.,
            blend: 0,
            at,
            size,
            angle: 0.,
            mirror: [false; 2],
            body,
        }
    }
    /// From its own box, with the corner at 0, to the picture.
    pub fn place(&self) -> Transform {
        let [w, h] = self.size;
        let m = self.mirror.map(|m| if m { -1. } else { 1. });
        Transform::from_translate(-w / 2., -h / 2.)
            .post_scale(m[0], m[1])
            .post_concat(Transform::from_rotate(self.angle))
            .post_translate(self.at[0], self.at[1])
    }
    /// A point of the picture in the layer's box, from 0 to its size.
    pub fn inside(&self, p: [f32; 2]) -> [f32; 2] {
        let mut p = Point::from_xy(p[0], p[1]);
        if let Some(back) = self.place().invert() {
            back.map_point(&mut p);
        }
        [p.x, p.y]
    }
    pub fn outside(&self, p: [f32; 2]) -> [f32; 2] {
        let mut p = Point::from_xy(p[0], p[1]);
        self.place().map_point(&mut p);
        [p.x, p.y]
    }
    pub fn hit(&self, p: [f32; 2], slack: f32) -> bool {
        let q = self.inside(p);
        (0..2).all(|i| (-slack..=self.size[i] + slack).contains(&q[i]))
    }
    /// The box follows the writing.
    pub fn measure(&mut self) {
        if let Body::Text(t) = &self.body {
            let (_, [w, h]) = ink::write(&t.writing());
            self.size = [w.max(4.), h.max(4.)];
        }
    }
    /// The outline in its own box.
    pub fn outline(&self) -> Option<Path> {
        match &self.body {
            Body::Image { .. } => None,
            Body::Text(t) => ink::write(&t.writing()).0,
            Body::Shape(s) => outline(s, self.size),
        }
    }
}
impl Text {
    pub fn writing(&self) -> Writing<'_> {
        Writing {
            text: &self.text,
            family: &self.family,
            bold: self.bold,
            italic: self.italic,
            size: self.size,
            side: self.side,
        }
    }
}
fn outline(s: &Shape, [w, h]: [f32; 2]) -> Option<Path> {
    let mut p = PathBuilder::new();
    let round = |n: u32, inner: Option<f32>| {
        let count = if inner.is_some() { n * 2 } else { n };
        let mut p = PathBuilder::new();
        for i in 0..count {
            let a = i as f32 / count as f32 * std::f32::consts::TAU;
            let r = if i % 2 == 1 { inner.unwrap_or(1.) } else { 1. } / 2.;
            let (x, y) = (w * (0.5 + r * a.sin()), h * (0.5 - r * a.cos()));
            if i == 0 {
                p.move_to(x, y)
            } else {
                p.line_to(x, y)
            }
        }
        p.close();
        p.finish()
    };
    match &s.form {
        Form::Rect { round } => {
            let r = (round * w.min(h) / 2.).max(0.);
            // How far the handles of a quarter circle reach.
            let k = r * 0.5523;
            p.move_to(r, 0.);
            p.line_to(w - r, 0.);
            p.cubic_to(w - r + k, 0., w, r - k, w, r);
            p.line_to(w, h - r);
            p.cubic_to(w, h - r + k, w - r + k, h, w - r, h);
            p.line_to(r, h);
            p.cubic_to(r - k, h, 0., h - r + k, 0., h - r);
            p.line_to(0., r);
            p.cubic_to(0., r - k, r - k, 0., r, 0.);
            p.close();
        }
        Form::Ellipse => p.push_oval(tiny_skia::Rect::from_xywh(0., 0., w, h)?),
        Form::Polygon { sides } => return round(*sides, None),
        Form::Star { points, inner } => return round(*points, Some(*inner)),
        Form::Line => {
            p.move_to(0., h / 2.);
            p.line_to(w, h / 2.);
        }
        Form::Arrow => {
            let head = (s.width * 4.).max(10.).min(w * 0.6);
            p.move_to(0., h / 2.);
            p.line_to(w, h / 2.);
            p.move_to(w - head, h / 2. - head * 0.6);
            p.line_to(w, h / 2.);
            p.line_to(w - head, h / 2. + head * 0.6);
        }
        Form::Free { nodes, closed } => {
            let at = |p: [f32; 2], d: [f32; 2]| ((p[0] + d[0]) * w, (p[1] + d[1]) * h);
            let first = nodes.first()?;
            let (x, y) = at(first.at, [0.; 2]);
            p.move_to(x, y);
            let last = if *closed {
                nodes.len()
            } else {
                nodes.len() - 1
            };
            for i in 0..last {
                let (a, b) = (&nodes[i], &nodes[(i + 1) % nodes.len()]);
                let ((x1, y1), (x2, y2), (x, y)) =
                    (at(a.at, a.after), at(b.at, b.before), at(b.at, [0.; 2]));
                if a.after == [0.; 2] && b.before == [0.; 2] {
                    p.line_to(x, y);
                } else {
                    p.cubic_to(x1, y1, x2, y2, x, y);
                }
            }
            if *closed {
                p.close();
            }
        }
    }
    p.finish()
}
/// Gives a free shape a box that fits its nodes again, after they were moved.
pub fn refit(layer: &mut Layer) {
    let outer = layer.clone();
    let Body::Shape(Shape {
        form: Form::Free { nodes, .. },
        ..
    }) = &mut layer.body
    else {
        return;
    };
    let [w, h] = outer.size;
    // Everything in the picture's own places, so that turning and mirroring end up in the nodes.
    let real: Vec<[[f32; 2]; 3]> = nodes
        .iter()
        .map(|n| {
            let p = |d: [f32; 2]| outer.outside([(n.at[0] + d[0]) * w, (n.at[1] + d[1]) * h]);
            [p([0.; 2]), p(n.before), p(n.after)]
        })
        .collect();
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in &real {
        for i in 0..2 {
            low[i] = low[i].min(p[0][i]);
            high[i] = high[i].max(p[0][i]);
        }
    }
    let size = [(high[0] - low[0]).max(1.), (high[1] - low[1]).max(1.)];
    for (n, [at, before, after]) in nodes.iter_mut().zip(real) {
        for i in 0..2 {
            n.at[i] = (at[i] - low[i]) / size[i];
            n.before[i] = (before[i] - at[i]) / size[i];
            n.after[i] = (after[i] - at[i]) / size[i];
        }
    }
    layer.size = size;
    layer.at = [low[0] + size[0] / 2., low[1] + size[1] / 2.];
    (layer.angle, layer.mirror) = (0., [false; 2]);
}
/// The nodes of an outline that is one piece.
pub fn nodes_of(path: &Path, [w, h]: [f32; 2]) -> Option<(Vec<Node>, bool)> {
    let at = |p: Point| [p.x / w, p.y / h];
    let off = |a: [f32; 2], b: [f32; 2]| [a[0] - b[0], a[1] - b[1]];
    let (mut nodes, mut closed): (Vec<Node>, _) = (vec![], false);
    for s in path.segments() {
        match s {
            PathSegment::MoveTo(p) if nodes.is_empty() => nodes.push(Node::corner(at(p))),
            PathSegment::MoveTo(_) => return None,
            PathSegment::LineTo(p) => nodes.push(Node::corner(at(p))),
            PathSegment::QuadTo(c, p) => {
                let last = nodes.last_mut()?;
                let (c, p) = (at(c), at(p));
                last.after = off(c, last.at).map(|v| v * 2. / 3.);
                nodes.push(Node {
                    at: p,
                    before: off(c, p).map(|v| v * 2. / 3.),
                    after: [0.; 2],
                });
            }
            PathSegment::CubicTo(a, b, p) => {
                let last = nodes.last_mut()?;
                last.after = off(at(a), last.at);
                let p = at(p);
                nodes.push(Node {
                    at: p,
                    before: off(at(b), p),
                    after: [0.; 2],
                });
            }
            PathSegment::Close => closed = true,
        }
    }
    // A closed outline comes back to its first node.
    if closed && nodes.len() > 2 {
        let (first, last) = (nodes[0], nodes[nodes.len() - 1]);
        if (0..2).all(|i| (first.at[i] - last.at[i]).abs() < 1e-3) {
            nodes.pop();
            nodes[0].before = last.before;
        }
    }
    Some((nodes, closed))
}
/// Puts a node on the line after node `i`, without changing the line.
pub fn insert(nodes: &mut Vec<Node>, i: usize, t: f32) {
    let n = nodes.len();
    let (a, b) = (nodes[i], nodes[(i + 1) % n]);
    let mix = |p: [f32; 2], q: [f32; 2]| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
    let off = |a: [f32; 2], b: [f32; 2]| [a[0] - b[0], a[1] - b[1]];
    let add = |a: [f32; 2], b: [f32; 2]| [a[0] + b[0], a[1] + b[1]];
    if a.after == [0.; 2] && b.before == [0.; 2] {
        nodes.insert(i + 1, Node::corner(mix(a.at, b.at)));
        return;
    }
    let (p1, p2) = (add(a.at, a.after), add(b.at, b.before));
    let (q0, q1, q2) = (mix(a.at, p1), mix(p1, p2), mix(p2, b.at));
    let (r0, r1) = (mix(q0, q1), mix(q1, q2));
    let at = mix(r0, r1);
    nodes[i].after = off(q0, a.at);
    nodes[(i + 1) % n].before = off(q2, b.at);
    nodes.insert(
        i + 1,
        Node {
            at,
            before: off(r0, at),
            after: off(r1, at),
        },
    );
}
/// A point on the line after node `i`.
pub fn along(nodes: &[Node], i: usize, t: f32) -> [f32; 2] {
    let (a, b) = (&nodes[i], &nodes[(i + 1) % nodes.len()]);
    let u = 1. - t;
    [0, 1].map(|k| {
        let p = [
            a.at[k],
            a.at[k] + a.after[k],
            b.at[k] + b.before[k],
            b.at[k],
        ];
        u * u * u * p[0] + 3. * u * u * t * p[1] + 3. * u * t * t * p[2] + t * t * t * p[3]
    })
}
/// A drawn line with few nodes: those that matter (Douglas and Peucker), joined smoothly.
pub fn smooth(points: &[[f32; 2]], slack: f32) -> Vec<Node> {
    fn pick(p: &[[f32; 2]], slack: f32, out: &mut Vec<[f32; 2]>) {
        let (Some(a), Some(b)) = (p.first(), p.last()) else {
            return;
        };
        let d = [b[0] - a[0], b[1] - a[1]];
        let long = d[0].hypot(d[1]);
        let off = |q: &[f32; 2]| {
            if long < 1e-3 {
                (q[0] - a[0]).hypot(q[1] - a[1])
            } else {
                ((q[0] - a[0]) * d[1] - (q[1] - a[1]) * d[0]).abs() / long
            }
        };
        let far = (1..p.len().saturating_sub(1)).max_by(|i, j| off(&p[*i]).total_cmp(&off(&p[*j])));
        match far.filter(|i| off(&p[*i]) > slack) {
            Some(i) => {
                pick(&p[..=i], slack, out);
                pick(&p[i..], slack, out);
            }
            None => out.push(*b),
        }
    }
    let Some(first) = points.first() else {
        return vec![];
    };
    let mut kept = vec![*first];
    pick(points, slack, &mut kept);
    (0..kept.len())
        .map(|i| {
            let mut n = Node::corner(kept[i]);
            if i > 0 && i + 1 < kept.len() {
                let (a, b) = (kept[i - 1], kept[i + 1]);
                let along = [b[0] - a[0], b[1] - a[1]];
                let long = along[0].hypot(along[1]).max(1e-3);
                let reach = |q: [f32; 2]| (q[0] - kept[i][0]).hypot(q[1] - kept[i][1]) / 3. / long;
                n.before = along.map(|v| -v * reach(a));
                n.after = along.map(|v| v * reach(b));
            }
            n
        })
        .collect()
}

// Drawing

/// The image with its settings applied.
pub fn adjusted(image: &RgbaImage, a: &Adjust) -> RgbaImage {
    let mut out = if a.blur > 0. {
        image::imageops::fast_blur(image, a.blur)
    } else {
        image.clone()
    };
    if a.sharpen > 0. {
        let soft = image::imageops::fast_blur(&out, 1.5);
        for (p, s) in out.pixels_mut().zip(soft.pixels()) {
            for i in 0..3 {
                p[i] = (p[i] as f32 + (p[i] as f32 - s[i] as f32) * a.sharpen * 2.) as u8;
            }
        }
    }
    let plain = Adjust {
        blur: 0.,
        sharpen: 0.,
        ..*a
    };
    if plain == Adjust::default() {
        return out;
    }
    let (w, h) = (out.width() as f32, out.height() as f32);
    let gain = 2f32.powf(a.light * 1.5);
    let contrast = if a.contrast > 0. {
        1. + a.contrast * 1.5
    } else {
        1. + a.contrast * 0.8
    };
    let warm = [
        1. + a.warmth * 0.25,
        1. + a.tint * -0.2,
        1. - a.warmth * 0.25,
    ];
    for (x, y, p) in out.enumerate_pixels_mut() {
        let mut c = [0, 1, 2].map(|i| p[i] as f32 / 255. * gain * warm[i]);
        let grey = c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114;
        let colour = if a.colour > 0. {
            1. + a.colour * 1.5
        } else {
            1. + a.colour
        };
        c = c.map(|v| (grey + (v - grey) * colour - 0.5) * contrast + 0.5);
        if a.vignette > 0. {
            let d = ((x as f32 / w - 0.5).powi(2) + (y as f32 / h - 0.5).powi(2)) * 2.;
            c = c.map(|v| v * (1. - a.vignette * d.min(1.)));
        }
        for i in 0..3 {
            p[i] = (c[i].clamp(0., 1.) * 255. + 0.5) as u8;
        }
    }
    out
}
/// Smaller by halves. Colours hidden under transparent pixels must not run into the edges, so they are weighed
/// by how much they show.
fn shrunk(image: &RgbaImage, halves: u32) -> RgbaImage {
    let (w, h) = image.dimensions();
    let size = ((w >> halves).max(1), (h >> halves).max(1));
    if image.pixels().all(|p| p[3] == 255) {
        return image::imageops::thumbnail(image, size.0, size.1);
    }
    let mut weighed = image.clone();
    for p in weighed.pixels_mut() {
        for i in 0..3 {
            p[i] = (p[i] as u16 * p[3] as u16 / 255) as u8;
        }
    }
    let mut small = image::imageops::thumbnail(&weighed, size.0, size.1);
    for p in small.pixels_mut().filter(|p| p[3] > 0) {
        for i in 0..3 {
            p[i] = (p[i] as u16 * 255 / p[3] as u16).min(255) as u8;
        }
    }
    small
}
fn pixmap(image: &RgbaImage) -> Option<Pixmap> {
    let mut map = Pixmap::new(image.width(), image.height())?;
    for (to, p) in map.pixels_mut().iter_mut().zip(image.pixels()) {
        *to = tiny_skia::ColorU8::from_rgba(p[0], p[1], p[2], p[3]).premultiply();
    }
    Some(map)
}
/// Images ready to be drawn, at the sizes they were needed in.
#[derive(Default)]
pub struct Cache {
    images: HashMap<(u64, String, u32), (Pixmap, u64)>,
    clock: u64,
}
impl Cache {
    /// `shrink` halves it that many times, because taking every tenth pixel looks rough.
    fn get(&mut self, pic: &Pic, adjust: &Adjust, shrink: u32) -> Option<&Pixmap> {
        let clock = self.clock;
        let key = (pic.version, format!("{adjust:?}"), shrink);
        if !self.images.contains_key(&key) {
            let map = if shrink > 0 {
                // The settings are applied to the small image; that is what makes sliders follow the mouse.
                let small = shrunk(&pic.image, shrink);
                let blur = adjust.blur / (1u32 << shrink) as f32;
                pixmap(&adjusted(
                    &small,
                    &Adjust {
                        blur: if blur < 0.3 { 0. } else { blur },
                        ..*adjust
                    },
                ))?
            } else {
                pixmap(&adjusted(&pic.image, adjust))?
            };
            self.images.insert(key.clone(), (map, clock));
        }
        let found = self.images.get_mut(&key)?;
        found.1 = clock;
        Some(&found.0)
    }
}
fn stroke_of(s: &Shape) -> Stroke {
    Stroke {
        width: s.width,
        line_join: if matches!(s.form, Form::Free { .. } | Form::Arrow) {
            tiny_skia::LineJoin::Round
        } else {
            tiny_skia::LineJoin::Miter
        },
        line_cap: if s.dashed {
            tiny_skia::LineCap::Butt
        } else {
            tiny_skia::LineCap::Round
        },
        dash: s
            .dashed
            .then(|| tiny_skia::StrokeDash::new(vec![s.width * 3., s.width * 2.], 0.))
            .flatten(),
        ..Stroke::default()
    }
}
impl Shape {
    pub fn filled(&self) -> bool {
        !matches!(self.form, Form::Line | Form::Arrow)
            && (self.fill[3] > 0 || self.second.is_some_and(|c| c[3] > 0))
    }
}
/// The ends of a gradient in a box.
fn ends(direction: f32, [w, h]: [f32; 2]) -> [(f32, f32); 2] {
    let (s, c) = direction.to_radians().sin_cos();
    let reach = (w * c.abs() + h * s.abs()) / 2.;
    [
        (w / 2. - c * reach, h / 2. - s * reach),
        (w / 2. + c * reach, h / 2. + s * reach),
    ]
}
fn colour(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}
impl Layer {
    fn draw(
        &self,
        map: &mut Pixmap,
        view: Transform,
        cache: &mut Cache,
        paint: PixmapPaint,
    ) -> Option<()> {
        let at = self.place().post_concat(view);
        match &self.body {
            Body::Image { pic, adjust } => {
                let (w, h) = (pic.image.width() as f32, pic.image.height() as f32);
                let scale = (self.size[0] / w).max(self.size[1] / h)
                    * view.get_scale().0.max(view.get_scale().1);
                let shrink = (1. / scale.max(0.001)).log2().floor().clamp(0., 6.) as u32;
                let image = cache.get(pic, adjust, shrink)?;
                let own = Transform::from_scale(
                    self.size[0] / image.width() as f32,
                    self.size[1] / image.height() as f32,
                );
                let quality = if scale > 3. {
                    FilterQuality::Nearest
                } else {
                    FilterQuality::Bilinear
                };
                map.draw_pixmap(
                    0,
                    0,
                    image.as_ref(),
                    &PixmapPaint { quality, ..paint },
                    own.post_concat(at),
                    None,
                );
            }
            Body::Shape(s) => {
                let path = self.outline()?;
                if s.filled() {
                    let mut p = ink::paint(s.fill);
                    if let Some(second) = s.second {
                        let [a, b] = ends(s.direction, self.size);
                        p.shader = LinearGradient::new(
                            a.into(),
                            b.into(),
                            vec![
                                GradientStop::new(0., colour(s.fill)),
                                GradientStop::new(1., colour(second)),
                            ],
                            SpreadMode::Pad,
                            Transform::identity(),
                        )?;
                    }
                    map.fill_path(&path, &p, FillRule::EvenOdd, at, None);
                }
                if s.width > 0. && s.stroke[3] > 0 {
                    map.stroke_path(&path, &ink::paint(s.stroke), &stroke_of(s), at, None);
                }
            }
            Body::Text(t) => {
                let path = self.outline()?;
                if t.edge_width > 0. && t.edge[3] > 0 {
                    let s = Stroke {
                        width: t.edge_width * 2.,
                        line_join: tiny_skia::LineJoin::Round,
                        ..Stroke::default()
                    };
                    map.stroke_path(&path, &ink::paint(t.edge), &s, at, None);
                }
                map.fill_path(&path, &ink::paint(t.color), FillRule::Winding, at, None);
            }
        }
        Some(())
    }
}
impl Doc {
    /// Draws what `view` shows of the picture into a map of this size. Nothing outside of the picture shows.
    pub fn draw(&self, size: [u32; 2], view: Transform, cache: &mut Cache) -> Option<Pixmap> {
        cache.clock += 1;
        let mut map = Pixmap::new(size[0].max(1), size[1].max(1))?;
        let sheet = tiny_skia::Rect::from_xywh(0., 0., self.size[0] as f32, self.size[1] as f32)?;
        map.fill_rect(sheet, &ink::paint(self.back), view, None);
        for l in self.layers.iter().filter(|l| l.visible && l.opacity > 0.) {
            let paint = PixmapPaint {
                opacity: l.opacity,
                blend_mode: BLENDS[l.blend.min(BLENDS.len() - 1)].0,
                quality: FilterQuality::Nearest,
            };
            let plain = l.opacity >= 1. && l.blend == 0;
            if plain || matches!(l.body, Body::Image { .. }) {
                l.draw(&mut map, view, cache, paint);
            } else {
                // Its edge must not show through its filling, so it is drawn on its own first.
                let mut own = Pixmap::new(map.width(), map.height())?;
                l.draw(&mut own, view, cache, PixmapPaint::default());
                map.draw_pixmap(0, 0, own.as_ref(), &paint, Transform::identity(), None);
            }
        }
        let mut sheet_mask = tiny_skia::Mask::new(map.width(), map.height())?;
        sheet_mask.fill_path(
            &PathBuilder::from_rect(sheet),
            FillRule::Winding,
            true,
            view,
        );
        map.apply_mask(&sheet_mask);
        let clock = cache.clock;
        cache.images.retain(|_, (_, used)| clock - *used < 40);
        Some(map)
    }
    pub fn render(&self, scale: f32) -> Option<RgbaImage> {
        let size = self
            .size
            .map(|n| ((n as f32 * scale).round() as u32).max(1));
        let map = self.draw(
            size,
            Transform::from_scale(scale, scale),
            &mut Cache::default(),
        )?;
        let pixels = map.pixels().iter().flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        });
        RgbaImage::from_raw(size[0], size[1], pixels.collect())
    }
    /// Cuts the sheet to a part of it.
    pub fn crop(&mut self, [x, y]: [f32; 2], [w, h]: [f32; 2]) {
        self.size = [w.round().max(1.) as u32, h.round().max(1.) as u32];
        for l in &mut self.layers {
            l.at = [l.at[0] - x, l.at[1] - y];
        }
    }
    pub fn svg(&self) -> Result<String> {
        let [w, h] = self.size;
        let mut s = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\">\n"
        );
        if self.back[3] > 0 {
            writeln!(
                s,
                "<rect width=\"{w}\" height=\"{h}\"{}/>",
                paint_of("fill", self.back)
            )?;
        }
        for (i, l) in self.layers.iter().enumerate().filter(|(_, l)| l.visible) {
            let t = l.place();
            let mut more = format!(
                " transform=\"matrix({} {} {} {} {} {})\"",
                t.sx, t.ky, t.kx, t.sy, t.tx, t.ty
            );
            if l.opacity < 1. {
                write!(more, " opacity=\"{}\"", l.opacity)?;
            }
            if l.blend > 0 {
                write!(
                    more,
                    " style=\"mix-blend-mode:{}\"",
                    BLENDS[l.blend.min(BLENDS.len() - 1)].1
                )?;
            }
            let [lw, lh] = l.size;
            match &l.body {
                Body::Image { pic, adjust } => {
                    let data = BASE64_STANDARD.encode(png(&adjusted(&pic.image, adjust))?);
                    writeln!(
                        s,
                        "<image width=\"{lw}\" height=\"{lh}\" preserveAspectRatio=\"none\"{more} href=\"data:image/png;base64,{data}\"/>"
                    )?;
                }
                Body::Shape(shape) => {
                    let Some(path) = l.outline() else { continue };
                    let fill = match shape.second {
                        _ if !shape.filled() => " fill=\"none\"".into(),
                        Some(second) => {
                            let [a, b] = ends(shape.direction, l.size);
                            let stop = |c: [u8; 4]| {
                                paint_of("stop-color", c)
                                    .replace("stop-color-opacity", "stop-opacity")
                            };
                            writeln!(
                                s,
                                "<linearGradient id=\"g{i}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"><stop{}/><stop offset=\"1\"{}/></linearGradient>",
                                a.0,
                                a.1,
                                b.0,
                                b.1,
                                stop(shape.fill),
                                stop(second)
                            )?;
                            format!(" fill=\"url(#g{i})\"")
                        }
                        None => paint_of("fill", shape.fill),
                    };
                    let mut stroke = String::new();
                    if shape.width > 0. && shape.stroke[3] > 0 {
                        let round = matches!(shape.form, Form::Free { .. } | Form::Arrow);
                        stroke = format!(
                            "{} stroke-width=\"{}\" stroke-linejoin=\"{}\" stroke-linecap=\"{}\"",
                            paint_of("stroke", shape.stroke),
                            shape.width,
                            if round { "round" } else { "miter" },
                            if shape.dashed { "butt" } else { "round" }
                        );
                        if shape.dashed {
                            write!(
                                stroke,
                                " stroke-dasharray=\"{} {}\"",
                                shape.width * 3.,
                                shape.width * 2.
                            )?;
                        }
                    }
                    writeln!(
                        s,
                        "<path d=\"{}\" fill-rule=\"evenodd\"{fill}{stroke}{more}/>",
                        data_of(&path)
                    )?;
                }
                Body::Text(t) => {
                    let Some(path) = l.outline() else { continue };
                    let mut edge = String::new();
                    if t.edge_width > 0. && t.edge[3] > 0 {
                        edge = format!(
                            "{} stroke-width=\"{}\" stroke-linejoin=\"round\" paint-order=\"stroke\"",
                            paint_of("stroke", t.edge),
                            t.edge_width * 2.
                        );
                    }
                    writeln!(
                        s,
                        "<path d=\"{}\"{}{edge}{more}/>",
                        data_of(&path),
                        paint_of("fill", t.color)
                    )?;
                }
            }
        }
        s += "</svg>\n";
        Ok(s)
    }
}
fn paint_of(name: &str, [r, g, b, a]: [u8; 4]) -> String {
    let mut s = format!(" {name}=\"#{r:02x}{g:02x}{b:02x}\"");
    if a < 255 {
        s += &format!(" {name}-opacity=\"{:.3}\"", a as f32 / 255.);
    }
    s
}
fn data_of(path: &Path) -> String {
    let mut d = String::new();
    let n = |v: f32| format!("{}", (v * 100.).round() / 100.);
    for s in path.segments() {
        d += &match s {
            PathSegment::MoveTo(p) => format!("M{} {}", n(p.x), n(p.y)),
            PathSegment::LineTo(p) => format!("L{} {}", n(p.x), n(p.y)),
            PathSegment::QuadTo(a, p) => format!("Q{} {} {} {}", n(a.x), n(a.y), n(p.x), n(p.y)),
            PathSegment::CubicTo(a, b, p) => format!(
                "C{} {} {} {} {} {}",
                n(a.x),
                n(a.y),
                n(b.x),
                n(b.y),
                n(p.x),
                n(p.y)
            ),
            PathSegment::Close => "Z".into(),
        };
    }
    d
}

#[cfg(test)]
pub mod tests {
    use super::*;
    pub fn shape(form: Form) -> Body {
        Body::Shape(Shape {
            form,
            fill: [255, 0, 0, 255],
            second: None,
            direction: 0.,
            stroke: [0, 0, 255, 255],
            width: 0.,
            dashed: false,
        })
    }
    fn doc(layers: Vec<Layer>) -> Doc {
        Doc {
            size: [100, 100],
            back: [255; 4],
            layers,
        }
    }
    #[test]
    fn draws_in_place() {
        let mut l = Layer::new("a", [50., 50.], [60., 20.], shape(Form::Rect { round: 0. }));
        let look = |l: &Layer, x, y| doc(vec![l.clone()]).render(1.).unwrap().get_pixel(x, y).0;
        assert_eq!(
            (look(&l, 25, 50), look(&l, 50, 25)),
            ([255, 0, 0, 255], [255; 4])
        );
        l.angle = 90.;
        assert_eq!(
            (look(&l, 25, 50), look(&l, 50, 25)),
            ([255; 4], [255, 0, 0, 255])
        );
        assert!(l.hit([50., 25.], 0.) && !l.hit([25., 50.], 0.));
        l.opacity = 0.5;
        assert!((look(&l, 50, 50)[1] as i32 - 128).abs() < 3);
    }
    #[test]
    fn refitting_keeps_the_look() {
        let nodes = vec![
            Node::corner([0., 0.]),
            Node {
                at: [1., 0.5],
                before: [0., -0.4],
                after: [0., 0.4],
            },
            Node::corner([0., 1.]),
        ];
        let mut l = Layer::new(
            "a",
            [50., 45.],
            [40., 60.],
            shape(Form::Free {
                nodes,
                closed: true,
            }),
        );
        (l.angle, l.mirror) = (30., [true, false]);
        let before = doc(vec![l.clone()]).render(1.).unwrap();
        refit(&mut l);
        assert_eq!(l.angle, 0.);
        let after = doc(vec![l]).render(1.).unwrap();
        let off = before
            .pixels()
            .zip(after.pixels())
            .map(|(a, b)| a[1].abs_diff(b[1]))
            .max();
        assert!(off < Some(12), "{off:?}");
    }
    #[test]
    fn any_shape_becomes_nodes() {
        for form in [
            Form::Ellipse,
            Form::Rect { round: 0.4 },
            Form::Star {
                points: 5,
                inner: 0.4,
            },
        ] {
            let mut l = Layer::new("a", [50., 50.], [70., 50.], shape(form));
            let before = doc(vec![l.clone()]).render(1.).unwrap();
            let (mut nodes, closed) = nodes_of(&l.outline().unwrap(), l.size).unwrap();
            assert!(closed);
            insert(&mut nodes, 1, 0.3);
            l.body = shape(Form::Free { nodes, closed });
            let after = doc(vec![l]).render(1.).unwrap();
            let off = before
                .pixels()
                .zip(after.pixels())
                .map(|(a, b)| a[1].abs_diff(b[1]))
                .max();
            // Curves of another kind differ by a part of a pixel at the edge, and nowhere more.
            assert!(off < Some(80), "{off:?}");
        }
    }
    #[test]
    fn hand_drawn_lines_become_short() {
        let points: Vec<_> = (0..200)
            .map(|i| [i as f32, (i as f32 / 30.).sin() * 40.])
            .collect();
        let nodes = smooth(&points, 1.5);
        assert!((5..40).contains(&nodes.len()), "{}", nodes.len());
        assert_eq!(
            (nodes[0].at, nodes.last().unwrap().at),
            (points[0], points[199])
        );
    }
    #[test]
    fn saves_and_comes_back() {
        let image = RgbaImage::from_fn(9, 7, |x, y| {
            image::Rgba([x as u8 * 20, y as u8 * 30, 7, 200])
        });
        let pic = Body::Image {
            pic: Pic::new(image.clone()),
            adjust: Adjust::default(),
        };
        let d = doc(vec![Layer::new("ş", [50., 50.], [9., 7.], pic)]);
        let back: Doc = serde_json::from_slice(&serde_json::to_vec(&d).unwrap()).unwrap();
        let Body::Image { pic, .. } = &back.layers[0].body else {
            panic!()
        };
        assert!(pic.image == image && back.layers[0].name == "ş");
    }
    #[test]
    fn settings_change_what_they_say() {
        let image = RgbaImage::from_pixel(4, 4, image::Rgba([200, 100, 50, 255]));
        assert!(adjusted(&image, &Adjust::default()) == image);
        let grey = adjusted(
            &image,
            &Adjust {
                colour: -1.,
                ..Adjust::default()
            },
        )
        .get_pixel(0, 0)
        .0;
        assert!(grey[0].abs_diff(grey[2]) < 2);
        assert!(
            adjusted(
                &image,
                &Adjust {
                    light: 0.5,
                    ..Adjust::default()
                }
            )
            .get_pixel(0, 0)[1]
                > 120
        );
    }
    #[test]
    fn svg_has_everything() {
        let mut a = Layer::new(
            "a",
            [50., 50.],
            [60., 20.],
            shape(Form::Star {
                points: 5,
                inner: 0.5,
            }),
        );
        if let Body::Shape(s) = &mut a.body {
            (s.second, s.width, s.dashed) = (Some([0, 255, 0, 128]), 2., true);
        }
        a.blend = 1;
        let svg = doc(vec![a]).svg().unwrap();
        for part in [
            "<linearGradient",
            "stop-opacity=\"0.502\"",
            "stroke-dasharray=\"6 4\"",
            "mix-blend-mode:multiply",
            "url(#g0)",
        ] {
            assert!(svg.contains(part), "{part}: {svg}");
        }
    }
}
