//! The text of a picture. One model finds the lines, however they are turned, another one reads each of them. Both are
//! PaddleOCR's (PP-OCRv5, Apache-2.0); the second knows the languages written in Latin letters, Turkish among them.
use image::{DynamicImage, GenericImageView, ImageBuffer, Rgb, RgbImage, imageops::FilterType};
use rten::Model;
use rten_tensor::{NdTensor, prelude::*};

/// What the two models are, for who fetches them.
pub const FINDER: &str = "pp-ocrv5_mobile_det.onnx";
pub const READER: &str = "latin_pp-ocrv5_mobile_rec.onnx";
const LETTERS: &str = include_str!("latin.txt");
/// The longer side a picture is looked at with: enough for a page or a long receipt.
const LARGEST: u32 = 1600;
const LINE: usize = 48;

pub struct Reader {
    finder: Model,
    reader: Model,
    letters: Vec<&'static str>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// The corners in the picture, from the text's top left onwards.
    pub corners: [[f32; 2]; 4],
}
impl Line {
    fn middle(&self) -> [f32; 2] {
        let sum = |i: usize| self.corners.iter().map(|c| c[i]).sum::<f32>() / 4.;
        [sum(0), sum(1)]
    }
    fn height(&self) -> f32 {
        distance(self.corners[0], self.corners[3])
    }
}
fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
impl Reader {
    pub fn new(finder: Vec<u8>, reader: Vec<u8>) -> Result<Self, String> {
        let load = |bytes| Model::load(bytes).map_err(|e| e.to_string());
        Ok(Self {
            finder: load(finder)?,
            reader: load(reader)?,
            letters: LETTERS.lines().collect(),
        })
    }
    pub fn lines(&self, picture: &DynamicImage) -> Result<Vec<Line>, String> {
        let picture = picture.to_rgb8();
        let mut lines = vec![];
        for corners in self.find(&picture)? {
            let text = self.read(&picture, &corners)?;
            if !text.trim().is_empty() {
                lines.push(Line { text, corners });
            }
        }
        Ok(lines)
    }
    /// What the first fifty pages of a scanned document say.
    #[cfg(feature = "pages")]
    pub fn pages(&self, document: &crate::pages::Document) -> Result<String, String> {
        let mut all = vec![];
        for n in 0..document.count().min(50) {
            if let Some(page) = document.page(n, 1600.) {
                all.push(text(self.lines(&page)?));
            }
        }
        Ok(all.join("\n"))
    }
    fn find(&self, picture: &RgbImage) -> Result<Vec<[[f32; 2]; 4]>, String> {
        let (w, h) = picture.dimensions();
        if w < 8 || h < 8 {
            return Ok(vec![]);
        }
        // Small letters are found better enlarged.
        let scale = (LARGEST as f32 / w.max(h) as f32).min(2.);
        let side = |n: u32| (((n as f32 * scale) / 32.).round().max(1.) * 32.) as u32;
        let (sw, sh) = (side(w), side(h));
        let small = image::imageops::resize(picture, sw, sh, FilterType::Triangle);
        let (mean, spread) = ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
        let input = NdTensor::from_fn([1, 3, sh as usize, sw as usize], |[_, c, y, x]| {
            // The models know blue, green and red in this order.
            (small.get_pixel(x as u32, y as u32)[2 - c] as f32 / 255. - mean[c]) / spread[c]
        });
        let map = self.run(&self.finder, input)?;
        let map = map.data;
        let (sw, sh) = (sw as usize, sh as usize);
        let back = [w as f32 / sw as f32, h as f32 / sh as f32];
        let mut seen = vec![false; sw * sh];
        let mut found = vec![];
        for start in 0..sw * sh {
            if seen[start] || map[start] <= 0.3 {
                continue;
            }
            seen[start] = true;
            let (mut stack, mut points, mut sum) = (vec![start], vec![], 0.);
            while let Some(at) = stack.pop() {
                let (x, y) = (at % sw, at / sw);
                points.push([x as f32 + 0.5, y as f32 + 0.5]);
                sum += map[at];
                for ny in y.saturating_sub(1)..=(y + 1).min(sh - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(sw - 1) {
                        let n = ny * sw + nx;
                        if !seen[n] && map[n] > 0.3 {
                            seen[n] = true;
                            stack.push(n);
                        }
                    }
                }
            }
            if points.len() < 12 || sum / (points.len() as f32) < 0.6 {
                continue;
            }
            let Some(mut corners) = smallest_box(&points) else {
                continue;
            };
            let (a, b) = (
                distance(corners[0], corners[1]),
                distance(corners[1], corners[2]),
            );
            if a.min(b) < 3. {
                continue;
            }
            // The model marks only the heart of a line: as much around it as it was taught to leave out.
            let more = a * b * 1.6 / (2. * (a + b));
            grow(&mut corners, more);
            found.push(corners.map(|c| [c[0] * back[0], c[1] * back[1]]));
        }
        Ok(found)
    }
    fn run(&self, model: &Model, input: NdTensor<f32, 4>) -> Result<Output, String> {
        let out = model
            .run_one(input.view().into(), None)
            .map_err(|e| e.to_string())?;
        let out: rten_tensor::Tensor<f32> = out.try_into().map_err(|_| "An unexpected answer")?;
        Ok(Output {
            shape: out.shape().to_vec(),
            data: out.to_vec(),
        })
    }
    fn read(&self, picture: &RgbImage, corners: &[[f32; 2]; 4]) -> Result<String, String> {
        let (wide, high) = (
            distance(corners[0], corners[1]),
            distance(corners[0], corners[3]),
        );
        let width = ((wide / high.max(1.) * LINE as f32).round() as usize).clamp(16, 3200);
        // Averaged over as many pixels as one of the result covers; a large line would be grainy otherwise.
        let samples = ((high / LINE as f32).round() as usize).clamp(1, 4);
        let line: RgbImage = ImageBuffer::from_fn(width as u32, LINE as u32, |x, y| {
            let mut sum = [0f32; 3];
            for sy in 0..samples {
                for sx in 0..samples {
                    let u = (x as f32 + (sx as f32 + 0.5) / samples as f32) / width as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / samples as f32) / LINE as f32;
                    let at = |i: usize| {
                        corners[0][i]
                            + u * (corners[1][i] - corners[0][i])
                            + v * (corners[3][i] - corners[0][i])
                    };
                    let p = pixel(picture, at(0), at(1));
                    (0..3).for_each(|c| sum[c] += p[c]);
                }
            }
            Rgb(sum.map(|s| (s / (samples * samples) as f32).round() as u8))
        });
        let input = NdTensor::from_fn([1, 3, LINE, width], |[_, c, y, x]| {
            line.get_pixel(x as u32, y as u32)[2 - c] as f32 / 127.5 - 1.
        });
        let out = self.run(&self.reader, input)?;
        let (steps, classes) = (out.shape[1], out.shape[2]);
        let (mut text, mut last, mut sure, mut count) = (String::new(), 0, 0., 0);
        for step in 0..steps {
            let row = &out.data[step * classes..(step + 1) * classes];
            let (best, p) =
                row.iter().enumerate().fold(
                    (0, f32::MIN),
                    |m, (i, p)| if *p > m.1 { (i, *p) } else { m },
                );
            // 0 is "nothing new", the one after the letters a space.
            if best != 0 && best != last {
                text.push_str(self.letters.get(best - 1).unwrap_or(&" "));
                sure += p;
                count += 1;
            }
            last = best;
        }
        // A pattern or a drawing taken for letters
        Ok(if count > 0 && sure / count as f32 > 0.5 {
            text
        } else {
            String::new()
        })
    }
}
struct Output {
    shape: Vec<usize>,
    data: Vec<f32>,
}
/// Between the four pixels around it.
fn pixel(picture: &RgbImage, x: f32, y: f32) -> [f32; 3] {
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let (x, y) = ((x - 0.5).clamp(0., w - 1.), (y - 0.5).clamp(0., h - 1.));
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let get = |dx: f32, dy: f32| {
        picture
            .get_pixel((x0 + dx).min(w - 1.) as u32, (y0 + dy).min(h - 1.) as u32)
            .0
    };
    let (a, b, c, d) = (get(0., 0.), get(1., 0.), get(0., 1.), get(1., 1.));
    std::array::from_fn(|i| {
        let top = a[i] as f32 * (1. - fx) + b[i] as f32 * fx;
        let bottom = c[i] as f32 * (1. - fx) + d[i] as f32 * fx;
        top * (1. - fy) + bottom * fy
    })
}
/// The smallest box around the points, however it is turned, from the top left of what is most likely upright text.
fn smallest_box(points: &[[f32; 2]]) -> Option<[[f32; 2]; 4]> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let half = |list: &mut dyn Iterator<Item = [f32; 2]>| {
        let mut hull: Vec<[f32; 2]> = vec![];
        for p in list {
            while hull.len() > 1 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0. {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        hull
    };
    let mut hull = half(&mut sorted.iter().copied());
    hull.extend(half(&mut sorted.iter().rev().copied()));
    let mut best = None::<(f32, [[f32; 2]; 4])>;
    for (i, a) in hull.iter().enumerate() {
        let b = hull[(i + 1) % hull.len()];
        let length = distance(*a, b);
        if length == 0. {
            continue;
        }
        let (ux, uy) = ((b[0] - a[0]) / length, (b[1] - a[1]) / length);
        let (mut u, mut v) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
        for p in &hull {
            let (pu, pv) = (p[0] * ux + p[1] * uy, -p[0] * uy + p[1] * ux);
            u = [u[0].min(pu), u[1].max(pu)];
            v = [v[0].min(pv), v[1].max(pv)];
        }
        let area = (u[1] - u[0]) * (v[1] - v[0]);
        if best.is_none_or(|b| area < b.0 * 0.999) {
            let at = |u: f32, v: f32| [u * ux - v * uy, u * uy + v * ux];
            best = Some((
                area,
                [
                    at(u[0], v[0]),
                    at(u[1], v[0]),
                    at(u[1], v[1]),
                    at(u[0], v[1]),
                ],
            ));
        }
    }
    let mut corners = best?.1;
    // Turned so that its first side is the one that goes to the right most evenly.
    let level = |c: &[[f32; 2]; 4]| (c[1][0] - c[0][0]) / distance(c[0], c[1]).max(0.001);
    for _ in 0..3 {
        let mut next = corners;
        next.rotate_left(1);
        if level(&next) > level(&corners) {
            corners = next;
        } else {
            break;
        }
    }
    let (wide, high) = (
        distance(corners[0], corners[1]),
        distance(corners[0], corners[3]),
    );
    // Much higher than wide: a line that stands, read from below.
    if high > wide * 1.5 {
        corners.rotate_right(1);
    }
    Some(corners)
}
fn grow(c: &mut [[f32; 2]; 4], by: f32) {
    let unit = |a: [f32; 2], b: [f32; 2]| {
        let d = distance(a, b).max(0.001);
        [(b[0] - a[0]) / d * by, (b[1] - a[1]) / d * by]
    };
    let (u, v) = (unit(c[0], c[1]), unit(c[0], c[3]));
    for (i, (su, sv)) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
        .into_iter()
        .enumerate()
    {
        c[i] = [
            c[i][0] + su * u[0] + sv * v[0],
            c[i][1] + su * u[1] + sv * v[1],
        ];
    }
}
/// The lines as they are read: what stands beside each other on one line, from above to below.
pub fn text(mut lines: Vec<Line>) -> String {
    if lines.is_empty() {
        return String::new();
    }
    // A tilted page: everything is turned back by the angle most of it has.
    let mut angles: Vec<f32> = lines
        .iter()
        .filter(|l| distance(l.corners[0], l.corners[1]) > l.height() * 2.)
        .map(|l| (l.corners[1][1] - l.corners[0][1]).atan2(l.corners[1][0] - l.corners[0][0]))
        .collect();
    angles.sort_by(f32::total_cmp);
    let (sin, cos) = angles
        .get(angles.len() / 2)
        .copied()
        .unwrap_or(0.)
        .sin_cos();
    let place = |l: &Line| {
        let [x, y] = l.middle();
        (x * cos + y * sin, y * cos - x * sin)
    };
    lines.sort_by(|a, b| place(a).1.total_cmp(&place(b).1));
    let mut rows: Vec<Vec<Line>> = vec![];
    for line in lines {
        let y = place(&line).1;
        match rows.last_mut() {
            Some(row)
                if (y - row.iter().map(|l| place(l).1).sum::<f32>() / row.len() as f32).abs()
                    < line.height().min(row[0].height()) * 0.5 =>
            {
                row.push(line);
            }
            _ => rows.push(vec![line]),
        }
    }
    let mut out = vec![];
    for mut row in rows {
        row.sort_by(|a, b| place(a).0.total_cmp(&place(b).0));
        let words: Vec<&str> = row.iter().map(|l| l.text.trim()).collect();
        out.push(words.join(" "));
    }
    out.join("\n")
}
/// A picture in any of the usual formats, turned the way its camera noted.
pub fn open(bytes: &[u8]) -> Result<DynamicImage, String> {
    use image::{ImageDecoder, ImageReader, Limits, metadata::Orientation};
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(400 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    picture.apply_orientation(turned);
    // More than this helps no letter and costs seconds.
    let (w, h) = picture.dimensions();
    Ok(if w.max(h) > 3200 {
        picture.resize(3200, 3200, FilterType::Triangle)
    } else {
        picture
    })
}
