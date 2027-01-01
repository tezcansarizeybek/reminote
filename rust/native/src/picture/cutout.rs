//! Finds what a picture is about, on this computer. The network is U²-Net (small version, Apache-2.0) by
//! Xuebin Qin and others; its rough mask is then fitted to the picture's own edges.
use crate::common::Result;
use image::{GrayImage, RgbaImage, imageops};
use tract_onnx::prelude::*;

const NET: &[u8] = include_bytes!("../../assets/u2netp.onnx");
const SIDE: usize = 320;

/// How much each pixel belongs to the subject.
pub fn subject(image: &RgbaImage) -> Result<GrayImage> {
    let small = imageops::resize(
        image,
        SIDE as u32,
        SIDE as u32,
        imageops::FilterType::Triangle,
    );
    let most = small
        .pixels()
        .flat_map(|p| p.0[..3].to_vec())
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let (mean, spread) = ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
    let input = tract_ndarray::Array4::from_shape_fn((1, 3, SIDE, SIDE), |(_, c, y, x)| {
        (small.get_pixel(x as u32, y as u32)[c] as f32 / most - mean[c]) / spread[c]
    });
    let run = || -> TractResult<Vec<f32>> {
        let net = tract_onnx::onnx()
            .model_for_read(&mut &NET[..])?
            .with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into())?
            .into_optimized()?
            .into_runnable()?;
        let out = net.run(tvec!(Tensor::from(input).into()))?;
        Ok(out[0]
            .to_plain_array_view::<f32>()?
            .iter()
            .copied()
            .collect())
    };
    let rough = run().map_err(|e| e.to_string())?;
    let (low, high) = rough
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    let rough: Vec<f32> = rough
        .iter()
        .map(|v| (v - low) / (high - low).max(1e-6))
        .collect();
    Ok(fit(image, &rough))
}
/// Lets the mask follow the picture's edges (a guided filter), and enlarges it.
fn fit(image: &RgbaImage, rough: &[f32]) -> GrayImage {
    let (w, h) = image.dimensions();
    let scale = (900. / w.max(h) as f32).min(1.);
    let (sw, sh) = (
        ((w as f32 * scale) as usize).max(1),
        ((h as f32 * scale) as usize).max(1),
    );
    let small = imageops::thumbnail(image, sw as u32, sh as u32);
    let guide: Vec<f32> = small
        .pixels()
        .map(|p| (p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114) / 255.)
        .collect();
    let mask: Vec<f32> = (0..sw * sh)
        .map(|i| {
            let at = |v: usize, n: usize| {
                ((v as f32 + 0.5) / n as f32 * SIDE as f32 - 0.5).clamp(0., SIDE as f32 - 1.)
            };
            sample(rough, SIDE, SIDE, at(i % sw, sw), at(i / sw, sh))
        })
        .collect();
    let r = (sw.max(sh) / 90).max(2);
    let mean = |v: &[f32]| blur(v, sw, sh, r);
    let times =
        |a: &[f32], b: &[f32]| -> Vec<f32> { a.iter().zip(b).map(|(a, b)| a * b).collect() };
    let (mg, mm) = (mean(&guide), mean(&mask));
    let (gg, gm) = (mean(&times(&guide, &guide)), mean(&times(&guide, &mask)));
    let a: Vec<f32> = (0..sw * sh)
        .map(|i| (gm[i] - mg[i] * mm[i]) / (gg[i] - mg[i] * mg[i] + 1e-4))
        .collect();
    let b: Vec<f32> = (0..sw * sh).map(|i| mm[i] - a[i] * mg[i]).collect();
    let (a, b) = (mean(&a), mean(&b));
    GrayImage::from_fn(w, h, |x, y| {
        let p = image.get_pixel(x, y);
        let g = (p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114) / 255.;
        let at = |v: u32, n: usize| ((v as f32 + 0.5) * scale - 0.5).clamp(0., n as f32 - 1.);
        let (x, y) = (at(x, sw), at(y, sh));
        let v = sample(&a, sw, sh, x, y) * g + sample(&b, sw, sh, x, y);
        // What is nearly there is there, and what is nearly gone is gone.
        let v = ((v - 0.2) / 0.6).clamp(0., 1.);
        image::Luma([(v * v * (3. - 2. * v) * 255.) as u8])
    })
}
fn sample(v: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let row = |y: usize| v[y * w + x0] * (1. - fx) + v[y * w + x1] * fx;
    row(y0) * (1. - fy) + row(y1) * fy
}
/// The mean of the square around every value.
fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let line = |get: &dyn Fn(usize) -> f32, n: usize, put: &mut dyn FnMut(usize, f32)| {
        let mut sum: f64 = (0..r.min(n)).map(|i| get(i) as f64).sum();
        for i in 0..n {
            if i + r < n {
                sum += get(i + r) as f64;
            }
            if i > r {
                sum -= get(i - r - 1) as f64;
            }
            let count = (i + r).min(n - 1) - i.saturating_sub(r) + 1;
            put(i, (sum / count as f64) as f32);
        }
    };
    let mut across = vec![0.; v.len()];
    for y in 0..h {
        line(&|x| v[y * w + x], w, &mut |x, m| across[y * w + x] = m);
    }
    let mut out = vec![0.; v.len()];
    for x in 0..w {
        line(&|y| across[y * w + x], h, &mut |y, m| out[y * w + x] = m);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn means() {
        assert_eq!(blur(&[3.; 30], 6, 5, 2), vec![3.; 30]);
        let v = blur(&[0., 0., 9., 0., 0., 0.], 6, 1, 1);
        assert_eq!(v, [0., 3., 3., 3., 0., 0.]);
    }
    /// A dark figure on a light ground stays, the ground goes.
    #[test]
    fn finds_the_figure() {
        let image = RgbaImage::from_fn(300, 400, |x, y| {
            let head = (x as f32 - 150.).hypot(y as f32 - 130.) < 50.;
            let body = ((x as f32 - 150.) / 80.).powi(2) + ((y as f32 - 320.) / 130.).powi(2) < 1.;
            image::Rgba(if head {
                [205, 150, 120, 255]
            } else if body {
                [40, 50, 110, 255]
            } else {
                [225, 232, (y / 8) as u8 + 190, 255]
            })
        });
        let mask = subject(&image).unwrap();
        assert!(
            mask.get_pixel(150, 320)[0] > 200,
            "{:?}",
            mask.get_pixel(150, 320)
        );
        assert!(mask.get_pixel(15, 20)[0] < 40 && mask.get_pixel(285, 30)[0] < 40);
    }
}
