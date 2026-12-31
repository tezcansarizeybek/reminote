use super::*;

pub(super) fn distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    p.distance(a + d * ((p - a).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.))
}
fn blend(pixel: &mut image::Rgba<u8>, color: Color32, a: f32, multiply: bool) {
    for i in 0..3 {
        let old = pixel[i] as f32;
        let target = color[i] as f32 * if multiply { old / 255. } else { 1. };
        pixel[i] = (old + (target - old) * a).round() as u8;
    }
}
fn label(ctx: &Context, img: &mut RgbaImage, m: &Mark) {
    let scale = ctx.pixels_per_point();
    let badge = m.tool == Step;
    let gal = ctx.fonts(|f| {
        f.layout_no_wrap(
            m.text.clone(),
            FontId::proportional(m.font() / scale),
            Color32::WHITE,
        )
    });
    let origin = if badge {
        m.a - gal.size() * scale * 0.5
    } else {
        m.a
    };
    let color = if badge {
        if m.color.intensity() > 0.6 {
            Color32::BLACK
        } else {
            Color32::WHITE
        }
    } else {
        m.color
    };
    let atlas = ctx.fonts(|f| f.texture_atlas());
    let lock = atlas.lock();
    for row in &gal.rows {
        for g in &row.glyphs {
            let uv = g.uv_rect;
            let start = origin + (row.pos.to_vec2() + g.pos.to_vec2() + uv.offset) * scale;
            for y in uv.min[1]..uv.max[1] {
                for x in uv.min[0]..uv.max[0] {
                    let px = start.x.round() as i32 + i32::from(x - uv.min[0]);
                    let py = start.y.round() as i32 + i32::from(y - uv.min[1]);
                    if let Some(pixel) = img.get_pixel_mut_checked(px as u32, py as u32) {
                        blend(
                            pixel,
                            color,
                            lock.image()[(x as usize, y as usize)].a() as f32 / 255.,
                            false,
                        );
                    }
                }
            }
        }
    }
}
fn mosaic(img: &mut RgbaImage, r: Rect) {
    let x1 = (r.right().ceil() as u32).min(img.width());
    let y1 = (r.bottom().ceil() as u32).min(img.height());
    for y in (r.top() as u32..y1).step_by(16) {
        for x in (r.left() as u32..x1).step_by(16) {
            let mut sums = [0u32; 3];
            let mut count = 0;
            let ys = y..(y + 16).min(y1);
            let xs = x..(x + 16).min(x1);
            for j in ys.clone() {
                for i in xs.clone() {
                    for (k, sum) in sums.iter_mut().enumerate() {
                        *sum += img[(i, j)][k] as u32;
                    }
                    count += 1;
                }
            }
            let [r, g, b] = sums.map(|v| if count == 1 { 128 } else { (v / count) as u8 });
            for j in ys {
                for i in xs.clone() {
                    img[(i, j)] = image::Rgba([r, g, b, 255]);
                }
            }
        }
    }
}
fn stroke(img: &mut RgbaImage, m: &Mark) {
    let r = Rect::from_two_pos(m.a, m.b);
    if m.tool == Blur {
        mosaic(img, r);
        return;
    }
    let radius = m.radius();
    let mut segments = vec![(m.a, m.b)];
    match m.tool {
        Arrow => {
            let d = (m.a - m.b).normalized() * m.width * 4.;
            for sign in [-0.55, 0.55] {
                segments.push((m.b, m.b + d + d.rot90() * sign));
            }
        }
        Rectangle => {
            let p = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            segments = p.windows(2).map(|w| (w[0], w[1])).collect();
        }
        Pen | Highlight => {
            segments = m.path.windows(2).map(|w| (w[0], w[1])).collect();
            if segments.is_empty() {
                segments.push((m.a, m.a));
            }
        }
        _ => {}
    }
    let bounds = m
        .bounds()
        .expand(m.width * 6. + 2.)
        .intersect(Rect::from_min_size(
            Pos2::ZERO,
            vec2(img.width() as f32, img.height() as f32),
        ));
    if !bounds.is_positive() {
        return;
    }
    let x0 = bounds.left() as u32;
    let y0 = bounds.top() as u32;
    let w = bounds.right().ceil() as u32 - x0;
    let h = bounds.bottom().ceil() as u32 - y0;
    // Merge overlapping strokes before blending translucent ink.
    let mut mask = vec![0u8; (w * h) as usize];
    let ellipse = m.tool == Oval && r.is_positive();
    for (a, b) in segments {
        let area = Rect::from_two_pos(a, b)
            .expand(radius + 1.)
            .intersect(bounds);
        if !area.is_positive() {
            continue;
        }
        for y in area.top() as u32..area.bottom().ceil() as u32 {
            for x in area.left() as u32..area.right().ceil() as u32 {
                let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let dist = if ellipse {
                    let d = p - r.center();
                    let unit = d / (r.size() * 0.5);
                    (unit.length() - 1.).abs()
                        / (unit.normalized() / (r.size() * 0.5)).length().max(0.0001)
                } else {
                    distance(p, a, b)
                };
                let alpha = ((radius + 0.5 - dist) * 255.) as u8;
                let slot = &mut mask[((y - y0) * w + x - x0) as usize];
                *slot = (*slot).max(alpha);
            }
        }
    }
    for (i, &a) in mask.iter().enumerate() {
        if a > 0 {
            let i = i as u32;
            blend(
                &mut img[(x0 + i % w, y0 + i / w)],
                m.color,
                a as f32 / 255.,
                m.tool == Highlight,
            );
        }
    }
}
pub(super) fn render(ctx: &Context, src: &RgbaImage, doc: &Doc) -> RgbaImage {
    let r = doc.crop;
    let mut out = image::imageops::crop_imm(
        src,
        r.left() as u32,
        r.top() as u32,
        r.width() as u32,
        r.height() as u32,
    )
    .to_image();
    for mark in &doc.marks {
        let mut m = mark.clone();
        m.shift(-r.min.to_vec2());
        if m.tool != Text {
            stroke(&mut out, &m);
        }
        if matches!(m.tool, Text | Step) {
            label(ctx, &mut out, &m);
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ink() {
        let mut img = RgbaImage::from_pixel(30, 30, image::Rgba([255; 4]));
        let mut m = Mark::new(Line, pos2(4., 10.), Color32::BLACK, 3.);
        m.b = pos2(21., 10.);
        stroke(&mut img, &m);
        assert_eq!(img[(12, 10)][0], 0);
        assert_eq!(img[(12, 1)][0], 255);
        assert!((1..255).contains(&img[(12, 11)][0]));
        m.tool = Highlight;
        m.path = vec![m.a, m.b];
        m.color = Color32::YELLOW;
        stroke(&mut img, &m);
        assert_eq!(img[(12, 10)][0], 0);
        assert_eq!(img[(12, 6)][2], 0);
    }
    #[test]
    fn redaction() {
        let mut img = RgbaImage::from_fn(16, 16, |x, _| {
            image::Rgba([if x % 2 == 0 { 0 } else { 255 }; 4])
        });
        mosaic(&mut img, Rect::from_min_max(Pos2::ZERO, pos2(16., 16.)));
        assert!(img.pixels().all(|p| p[0] == 127 && p[3] == 255));
    }
}
