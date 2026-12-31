//! Colour picker: a colour field, the common ways to write a colour, its shades, and picking from the screen.
use crate::{
    common::{BRAND, Result, copy_text, load, only_one, save, show, tr, window},
    overlay::Overlay,
};
use eframe::egui::{
    self, Color32, CornerRadius, Key, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    ecolor::Hsva, pos2, vec2,
};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{Receiver, channel};

type Rgb = [u8; 3];
const FILE: &str = "colors.json";
const KEPT: usize = 24;

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    color: Rgb,
    recent: Vec<Rgb>,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            color: [51, 80, 196],
            recent: vec![],
        }
    }
}
fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}
/// `#abc`, `aabbcc` or `rgb(1, 2, 3)`.
fn parse(text: &str) -> Option<Rgb> {
    let text = text.trim();
    let digits = text.trim_start_matches('#');
    if digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        let wide: String = match digits.len() {
            3 => digits.chars().flat_map(|c| [c, c]).collect(),
            6 => digits.into(),
            _ => return None,
        };
        let n = u32::from_str_radix(&wide, 16).ok()?;
        return Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
    }
    let inner = text.strip_prefix("rgb(")?.strip_suffix(')')?;
    let parts: Vec<u8> = inner
        .split(',')
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}
/// Hue in degrees, saturation and lightness in percent.
fn hsl(c: Rgb) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v as f32 / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((max + min) / 2., max - min);
    if d == 0. {
        return [0., 0., l * 100.];
    }
    let s = d / (1. - (2. * l - 1.).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.)
    } else if max == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    [h * 60., s * 100., l * 100.]
}
fn cmyk(c: Rgb) -> [f32; 4] {
    let [r, g, b] = c.map(|v| v as f32 / 255.);
    let k = 1. - r.max(g).max(b);
    if k >= 1. {
        return [0., 0., 0., 100.];
    }
    [r, g, b]
        .map(|v| (1. - v - k) / (1. - k) * 100.)
        .into_iter()
        .chain([k * 100.])
        .collect::<Vec<_>>()
        .try_into()
        .unwrap_or_default()
}
fn luminance(c: Rgb) -> f32 {
    let [r, g, b] = c.map(|v| {
        let v = v as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
/// The contrast of WCAG, from 1 to 21.
fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}
fn color32([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}
fn hsva([r, g, b]: Rgb) -> Hsva {
    Hsva::from_srgb([r, g, b])
}

pub fn open() -> Result<()> {
    let title = tr("Renk seçici", "Colour picker");
    let Some(lock) = only_one("color", title)? else {
        return Ok(());
    };
    let saved: Saved = load(FILE).unwrap_or_default();
    let view = window(title, [400., 620.]).with_resizable(false);
    show(view, move |_| Picker {
        now: hsva(saved.color),
        text: hex(saved.color),
        recent: saved.recent,
        waiting: None,
        said: None,
        _lock: lock,
    })
}

struct Picker {
    now: Hsva,
    /// What is typed in the hex field.
    text: String,
    recent: Vec<Rgb>,
    waiting: Option<Receiver<Option<Rgb>>>,
    /// A short message and when it appeared.
    said: Option<(String, f64)>,
    _lock: std::fs::File,
}
impl Picker {
    fn rgb(&self) -> Rgb {
        self.now.to_srgb()
    }
    fn set(&mut self, c: Rgb) {
        self.now = hsva(c);
        self.text = hex(c);
    }
    fn keep(&mut self) {
        let c = self.rgb();
        self.recent.retain(|r| *r != c);
        self.recent.insert(0, c);
        self.recent.truncate(KEPT);
        self.store();
    }
    fn store(&self) {
        let saved = Saved {
            color: self.rgb(),
            recent: self.recent.clone(),
        };
        if let Err(e) = save(FILE, &saved) {
            eprintln!("{FILE}: {e}");
        }
    }
    fn copy(&mut self, text: &str, time: f64) {
        let said = match copy_text(text) {
            Ok(()) => format!("{text}  {}", tr("kopyalandı", "copied")),
            Err(e) => e.to_string(),
        };
        self.said = Some((said, time));
        self.keep();
    }
    /// The screen is covered by a process of its own, whose only window is exactly as large as the screen.
    fn pick_from_screen(&mut self, ctx: &egui::Context) {
        let (send, receive) = channel();
        self.waiting = Some(receive);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let picked = std::env::current_exe()
                .and_then(|exe| {
                    std::process::Command::new(exe)
                        .arg("color-pick")
                        .stdin(std::process::Stdio::null())
                        .output()
                })
                .ok()
                .and_then(|out| parse(&String::from_utf8_lossy(&out.stdout)));
            let _ = send.send(picked);
            ctx.request_repaint();
        });
    }
}

/// A rectangle whose four corners have colours of their own, in steps so that hues do not turn grey.
fn field(ui: &Ui, rect: Rect, steps: usize, color: impl Fn(f32, f32) -> Color32) {
    let mut mesh = Mesh::default();
    for y in 0..=steps {
        for x in 0..=steps {
            let (u, v) = (x as f32 / steps as f32, y as f32 / steps as f32);
            mesh.colored_vertex(rect.min + rect.size() * vec2(u, v), color(u, v));
        }
    }
    let row = steps as u32 + 1;
    for y in 0..steps as u32 {
        for x in 0..steps as u32 {
            let i = y * row + x;
            mesh.add_triangle(i, i + 1, i + row);
            mesh.add_triangle(i + 1, i + row + 1, i + row);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}
fn ring(ui: &Ui, at: Pos2, fill: Color32) {
    let p = ui.painter();
    p.circle(at, 9., fill, Stroke::new(3_f32, Color32::WHITE));
    p.circle_stroke(at, 10.5, Stroke::new(1_f32, Color32::from_black_alpha(110)));
}

impl eframe::App for Picker {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let time = ctx.input(|i| i.time);
        if let Some(Ok(picked)) = self.waiting.as_ref().map(|w| w.try_recv()) {
            self.waiting = None;
            if let Some(c) = picked {
                self.set(c);
                self.copy(&hex(c), time);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            let width = ui.available_width();
            let (rect, r) = ui.allocate_exact_size(vec2(width, 200.), Sense::click_and_drag());
            if let Some(p) = r.interact_pointer_pos() {
                let at = (p - rect.min) / rect.size();
                self.now.s = at.x.clamp(0., 1.);
                self.now.v = 1. - at.y.clamp(0., 1.);
                self.text = hex(self.rgb());
            }
            let h = self.now.h;
            field(ui, rect, 24, |u, v| Hsva::new(h, u, 1. - v, 1.).into());
            let at = rect.min + rect.size() * vec2(self.now.s, 1. - self.now.v);
            ring(ui, at, self.now.into());
            ui.add_space(2.);

            let (rect, r) = ui.allocate_exact_size(vec2(width, 20.), Sense::click_and_drag());
            if let Some(p) = r.interact_pointer_pos() {
                self.now.h = ((p.x - rect.left()) / rect.width()).clamp(0., 0.9999);
                self.text = hex(self.rgb());
            }
            field(ui, rect, 36, |u, _| Hsva::new(u, 1., 1., 1.).into());
            let at = pos2(rect.left() + rect.width() * self.now.h, rect.center().y);
            ring(ui, at, Hsva::new(self.now.h, 1., 1., 1.).into());
            ui.add_space(4.);

            let c = self.rgb();
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(44., 34.), Sense::hover());
                ui.painter().rect_filled(rect, 8., color32(c));
                let edit = egui::TextEdit::singleline(&mut self.text)
                    .font(egui::FontId::monospace(16.))
                    .desired_width(100.)
                    .margin(vec2(8., 8.));
                if ui.add(edit).changed()
                    && let Some(c) = parse(&self.text)
                {
                    self.now = hsva(c);
                }
                let pick = egui::Button::new(
                    egui::RichText::new(tr("Ekrandan seç", "Pick from screen"))
                        .color(Color32::WHITE),
                )
                .fill(BRAND)
                .min_size(vec2(ui.available_width(), 34.));
                let can = self.waiting.is_none() && cfg!(any(windows, target_os = "macos"));
                if ui.add_enabled(can, pick).clicked() {
                    self.pick_from_screen(ctx);
                }
            });

            let c = self.rgb();
            let [r, g, b] = c;
            let [hue, s, l] = hsl(c);
            let [cy, m, y, k] = cmyk(c);
            let forms = [
                ("HEX", hex(c)),
                ("RGB", format!("rgb({r}, {g}, {b})")),
                ("HSL", format!("hsl({hue:.0}, {s:.0}%, {l:.0}%)")),
                ("CMYK", format!("{cy:.0}% {m:.0}% {y:.0}% {k:.0}%")),
            ];
            for (name, value) in forms {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [46., 24.],
                        egui::Label::new(egui::RichText::new(name).weak()),
                    );
                    let button = egui::Button::new(egui::RichText::new(&value).monospace())
                        .min_size(vec2(ui.available_width(), 24.));
                    if ui
                        .add(button)
                        .on_hover_text(tr("Kopyala", "Copy"))
                        .clicked()
                    {
                        self.copy(&value, time);
                    }
                });
            }

            ui.label(egui::RichText::new(tr("Tonlar", "Shades")).weak());
            let shades: Vec<Rgb> = (1..=9)
                .map(|n| match n {
                    1..=4 => mix(c, [255; 3], (5 - n) as f32 * 0.19),
                    5 => c,
                    _ => mix(c, [0; 3], (n - 5) as f32 * 0.19),
                })
                .collect();
            if let Some(c) = swatches(ui, &shades, 9) {
                self.set(c);
            }
            let (white, black) = (contrast(c, [255; 3]), contrast(c, [0; 3]));
            let pass = |n: f32| if n >= 4.5 { "AA" } else { "–" };
            ui.label(
                egui::RichText::new(format!(
                    "{}  {white:.1} {}   ·   {}  {black:.1} {}",
                    tr("Beyaz yazı", "White text"),
                    pass(white),
                    tr("Siyah yazı", "Black text"),
                    pass(black)
                ))
                .weak(),
            );
            if !self.recent.is_empty() {
                ui.label(egui::RichText::new(tr("Son renkler", "Recent")).weak());
                if let Some(c) = swatches(ui, &self.recent, 12) {
                    self.set(c);
                }
            }
        });
        if let Some((text, at)) = &self.said {
            if time - at > 1.6 {
                self.said = None;
            } else {
                egui::Area::new("said".into())
                    .anchor(egui::Align2::CENTER_BOTTOM, vec2(0., -14.))
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(30, 34, 32))
                            .corner_radius(CornerRadius::same(16))
                            .inner_margin(vec2(14., 7.))
                            .show(ui, |ui| ui.colored_label(Color32::WHITE, text));
                    });
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.store();
    }
}
/// A grid of colours; returns the one that is clicked.
fn swatches(ui: &mut Ui, colors: &[Rgb], columns: usize) -> Option<Rgb> {
    let mut chosen = None;
    let gap = 5.;
    let size = (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for row in colors.chunks(columns) {
            ui.horizontal(|ui| {
                for c in row {
                    let (rect, r) = ui.allocate_exact_size(vec2(size, 26.), Sense::click());
                    ui.painter().rect(
                        rect,
                        6.,
                        color32(*c),
                        Stroke::new(1_f32, Color32::from_gray(128).gamma_multiply(0.5)),
                        StrokeKind::Inside,
                    );
                    if r.on_hover_text(hex(*c)).clicked() {
                        chosen = Some(*c);
                    }
                }
            });
        }
    });
    chosen
}

/// Covers the screen, waits for a click and prints the colour under it.
pub fn pick() -> Result<()> {
    let overlay = Overlay::new()?;
    show(overlay.window(), move |_| Eyedropper(overlay))
}
struct Eyedropper(Overlay);
impl eframe::App for Eyedropper {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let painter = ctx.layer_painter(egui::LayerId::background());
        self.0.draw(ctx, &painter);
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        let (pointer, clicked, left) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_pressed(),
                i.key_pressed(Key::Escape) || i.pointer.secondary_pressed(),
            )
        });
        if let Some(p) = pointer {
            let picture = &self.0.screen.picture;
            let (x, y) = self.0.pixel(ctx, p);
            let at = picture.get_pixel(x, y);
            let c = [at[0], at[1], at[2]];
            self.lens(ctx, &painter, p, (x, y), c);
            if clicked {
                println!("{}", hex(c));
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if left {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
impl Eyedropper {
    /// The pixels around the pointer, enlarged.
    fn lens(&self, ctx: &egui::Context, p: &egui::Painter, at: Pos2, (x, y): (u32, u32), c: Rgb) {
        const REACH: i32 = 7;
        const CELL: f32 = 11.;
        let side = (REACH * 2 + 1) as f32 * CELL;
        let screen = ctx.screen_rect();
        let mut from = at + vec2(22., 22.);
        if from.x + side > screen.right() {
            from.x = at.x - 22. - side;
        }
        if from.y + side + 34. > screen.bottom() {
            from.y = at.y - 56. - side;
        }
        let rect = Rect::from_min_size(from, vec2(side, side));
        let whole = Rect::from_min_size(from, vec2(side, side + 34.)).expand(4.);
        p.rect_filled(whole, 10., Color32::from_rgb(24, 27, 26));
        let picture = &self.0.screen.picture;
        for j in -REACH..=REACH {
            for i in -REACH..=REACH {
                let (px, py) = (x as i32 + i, y as i32 + j);
                if px < 0 || py < 0 {
                    continue;
                }
                let Some(c) = picture.get_pixel_checked(px as u32, py as u32) else {
                    continue;
                };
                let cell = vec2((i + REACH) as f32, (j + REACH) as f32) * CELL;
                p.rect_filled(
                    Rect::from_min_size(rect.min + cell, vec2(CELL, CELL)),
                    0.,
                    Color32::from_rgb(c[0], c[1], c[2]),
                );
            }
        }
        let middle = Rect::from_center_size(rect.center(), vec2(CELL, CELL));
        p.rect_stroke(
            middle,
            0.,
            Stroke::new(2_f32, Color32::WHITE),
            StrokeKind::Outside,
        );
        p.rect_stroke(
            middle.expand(2.),
            0.,
            Stroke::new(1_f32, Color32::BLACK),
            StrokeKind::Outside,
        );
        let line = pos2(rect.left() + 6., rect.bottom() + 17.);
        p.circle_filled(line + vec2(8., 0.), 8., color32(c));
        p.text(
            line + vec2(26., 0.),
            egui::Align2::LEFT_CENTER,
            hex(c),
            egui::FontId::monospace(15.),
            Color32::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_it_writes() {
        for c in [[0, 0, 0], [255, 255, 255], [47, 107, 79], [1, 2, 3]] {
            assert_eq!(parse(&hex(c)), Some(c));
            assert_eq!(hsva(c).to_srgb(), c);
        }
        assert_eq!(parse("#fa0"), Some([255, 170, 0]));
        assert_eq!(parse("rgb(1, 2, 3)"), Some([1, 2, 3]));
        for wrong in ["", "#12", "rgb(1,2)", "rgb(1,2,999)", "ğüş"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
    #[test]
    fn other_forms() {
        assert_eq!(hsl([255, 0, 0]), [0., 100., 50.]);
        assert_eq!(hsl([0, 0, 255])[0], 240.);
        assert_eq!(cmyk([0, 0, 0]), [0., 0., 0., 100.]);
        assert_eq!(cmyk([255, 0, 0]), [0., 100., 100., 0.]);
        assert!((contrast([0; 3], [255; 3]) - 21.).abs() < 0.01);
    }
}
