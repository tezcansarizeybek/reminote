//! The shelf's notice: hangs down from the top of the screen for a moment after something is copied. With
//! the pointer on it, it stays and shows the last copies to use again or remove.
//!
//! The desktop app hands the copies over on stdin, never through a file: a line of JSON, then the bytes of
//! its pictures one after another. What the user chooses goes back on stdout, one word and a number a line.
use crate::common::{BRAND, Result, capture_area, pointer, tr};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, Ui, ViewportCommand, pos2, vec2,
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    io::{BufRead, Write},
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
};

const WIDTH: f32 = 400.;
const SMALL: f32 = 78.;
const LARGE: f32 = 430.;
const ROW: f32 = 58.;
const COMES: f32 = 0.32;
const GOES: f32 = 0.24;
const STAYS: f32 = 1.7;

#[derive(Deserialize)]
struct Sent {
    items: Vec<Item>,
}
#[derive(Deserialize, Clone)]
struct Item {
    id: u64,
    text: Option<String>,
    /// How many bytes of a picture follow; none when it was handed over before.
    #[serde(default)]
    bytes: usize,
}
enum News {
    Items(Vec<Item>),
    Picture(u64, Arc<Vec<u8>>, egui::ColorImage),
    End,
}

/// Reads until the desktop app closes the pipe.
fn read(mut from: impl BufRead, mut tell: impl FnMut(News)) {
    let mut line = String::new();
    while from.read_line(&mut line).is_ok_and(|n| n > 0) {
        let Ok(sent) = serde_json::from_str::<Sent>(&line) else {
            break;
        };
        line.clear();
        tell(News::Items(sent.items.clone()));
        for item in sent.items.iter().filter(|i| i.bytes > 0) {
            let mut bytes = vec![0; item.bytes];
            if from.read_exact(&mut bytes).is_err() {
                return tell(News::End);
            }
            if let Ok(picture) = image::load_from_memory(&bytes) {
                let small = picture.thumbnail(160, 120).into_rgba8();
                let size = [small.width() as usize, small.height() as usize];
                let small = egui::ColorImage::from_rgba_unmultiplied(size, &small);
                tell(News::Picture(item.id, Arc::new(bytes), small));
            }
        }
    }
    tell(News::End);
}
fn say(what: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{what}");
    let _ = out.flush();
}
/// One line of a text, short enough to show.
fn line_of(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(120)
        .collect()
}

pub fn open() -> Result<()> {
    let (x, y, width, scale) = capture_area(pointer()).unwrap_or((0., 0., 1280., 1.));
    let at = [(x + width / 2.) / scale - WIDTH / 2., y / scale];
    let view = egui::ViewportBuilder::default()
        .with_title("Reminote")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_active(false)
        .with_always_on_top()
        .with_inner_size([WIDTH, SMALL])
        .with_position(at);
    crate::common::show(view, move |cc| {
        let (send, news) = channel();
        let ctx = cc.egui_ctx.clone();
        std::thread::spawn(move || {
            read(std::io::stdin().lock(), |n| {
                let _ = send.send(n);
                ctx.request_repaint();
            });
        });
        Notice {
            news,
            items: vec![],
            pictures: HashMap::new(),
            shown: 0.,
            left: STAYS,
            large: false,
            leaving: false,
            alone: false,
            #[cfg(windows)]
            quiet: false,
        }
    })
}

struct Notice {
    news: Receiver<News>,
    items: Vec<Item>,
    pictures: HashMap<u64, (Arc<Vec<u8>>, TextureHandle)>,
    /// 0 above the screen, 1 all the way down.
    shown: f32,
    /// Seconds it still stays.
    left: f32,
    large: bool,
    leaving: bool,
    /// The desktop app is gone, so nobody takes orders any more.
    alone: bool,
    #[cfg(windows)]
    quiet: bool,
}
impl Notice {
    fn listen(&mut self, ctx: &egui::Context) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Items(items) => {
                    self.pictures
                        .retain(|id, _| items.iter().any(|i| i.id == *id));
                    self.items = items;
                    self.left = STAYS;
                    self.leaving = self.items.is_empty();
                }
                News::Picture(id, bytes, small) => {
                    let texture = ctx.load_texture(format!("{id}"), small, Default::default());
                    self.pictures.insert(id, (bytes, texture));
                }
                News::End => {
                    self.alone = true;
                    self.leaving = true;
                }
            }
        }
    }
    /// Puts it on the clipboard. Texts go through the desktop app, which outlives this window.
    fn copy(&mut self, item: &Item) {
        if item.text.is_some() {
            say(&format!("copy {}", item.id));
        } else if let Some((bytes, _)) = self.pictures.get(&item.id)
            && let Ok(p) = image::load_from_memory(bytes)
        {
            let p = p.into_rgba8();
            let _ = arboard::Clipboard::new().and_then(|mut c| {
                c.set_image(arboard::ImageData {
                    width: p.width() as usize,
                    height: p.height() as usize,
                    bytes: p.into_raw().into(),
                })
            });
        }
        self.left = 0.35;
        self.leaving = true;
    }
    fn row(&mut self, ui: &mut Ui, item: &Item, newest: bool) {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        // The cross lies on the row, so the row must not count as left when the pointer is on it.
        let hovered = ui.rect_contains_pointer(rect);
        let p = ui.painter();
        if hovered && self.large {
            p.rect_filled(rect, 10., Color32::from_white_alpha(18));
        }
        let frame = Rect::from_min_size(rect.min + vec2(8., 8.), vec2(54., ROW - 16.));
        p.rect_filled(frame, 8., Color32::from_white_alpha(20));
        match self.pictures.get(&item.id) {
            Some((_, texture)) => {
                let size = texture.size_vec2();
                let fit = (frame.width() / size.x).min(frame.height() / size.y);
                let at = Rect::from_center_size(frame.center(), size * fit);
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
                p.image(texture.id(), at, uv, Color32::WHITE);
            }
            None => {
                let letter = if item.text.is_some() { "T" } else { "…" };
                p.text(
                    frame.center(),
                    Align2::CENTER_CENTER,
                    letter,
                    FontId::proportional(20.),
                    Color32::from_gray(200),
                );
            }
        }
        let words = match &item.text {
            Some(text) => line_of(text),
            None => tr("Görsel", "Picture").into(),
        };
        let room = rect.width() - 74. - if self.large { 40. } else { 12. };
        let mut job = egui::text::LayoutJob::simple_singleline(
            words,
            FontId::proportional(14.5),
            Color32::from_gray(240),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let text = ui.fonts(|f| f.layout_job(job));
        let x = frame.right() + 12.;
        let middle = rect.center().y;
        if newest {
            p.text(
                pos2(x, middle - 10.),
                Align2::LEFT_CENTER,
                tr("Kopyalandı", "Copied"),
                FontId::proportional(12.),
                Color32::from_rgb(125, 208, 165),
            );
            p.galley(pos2(x, middle + 1.), text, Color32::WHITE);
        } else {
            p.galley(pos2(x, middle - text.size().y / 2.), text, Color32::WHITE);
        }
        let mut removed = false;
        if self.large && hovered {
            let at = Rect::from_center_size(pos2(rect.right() - 22., middle), vec2(28., 28.));
            let x = ui
                .interact(at, ui.id().with(("remove", item.id)), Sense::click())
                .on_hover_text(tr("Askı’dan sil", "Remove from the shelf"));
            if x.hovered() {
                ui.painter()
                    .rect_filled(at, 14., Color32::from_white_alpha(30));
            }
            let (c, s) = (at.center(), Stroke::new(1.6_f32, Color32::from_gray(225)));
            for d in [vec2(4.5, 4.5), vec2(4.5, -4.5)] {
                ui.painter().line_segment([c - d, c + d], s);
            }
            if x.clicked() {
                removed = true;
                self.items.retain(|i| i.id != item.id);
                say(&format!("remove {}", item.id));
            }
        }
        if r.clicked() && !removed {
            self.copy(item);
        }
    }
}
impl eframe::App for Notice {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        #[cfg(windows)]
        if !self.quiet
            && let Some(window) = crate::common::own_window()
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            // The typing goes on in the program it was in, also after a click here.
            unsafe {
                let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
                SetWindowLongPtrW(window, GWL_EXSTYLE, style | WS_EX_NOACTIVATE as isize);
            }
            self.quiet = true;
        }
        self.listen(ctx);
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let over = ctx.input(|i| i.pointer.has_pointer()) && !self.alone;
        if !self.items.is_empty() || self.leaving {
            if over && self.shown > 0.9 && !self.leaving {
                self.large = true;
                self.left = self.left.max(0.9);
            } else {
                self.left -= dt;
            }
            let away = self.leaving && self.left <= 0. || self.left <= 0. || self.alone;
            self.shown = if away {
                self.shown - dt / GOES
            } else {
                (self.shown + dt / COMES).min(1.)
            };
            if self.shown <= 0. && away {
                return ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        let height = if self.large {
            (self.items.len() as f32 * (ROW + 4.) + 62.).clamp(SMALL, LARGE)
        } else {
            SMALL
        };
        if (ctx.screen_rect().height() - height).abs() > 1. {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(WIDTH, height)));
        }
        // Swings a little past its place, like something let down on a string.
        let t = self.shown.clamp(0., 1.) - 1.;
        let eased = 1. + 2.2 * t.powi(3) + 1.2 * t.powi(2);
        let top = (eased - 1.) * SMALL;
        let body = Rect::from_min_size(pos2(6., top - 14.), vec2(WIDTH - 12., height + 8.));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                ui.painter().rect(
                    body,
                    CornerRadius::same(18),
                    Color32::from_rgba_unmultiplied(25, 29, 27, 246),
                    Stroke::new(1_f32, Color32::from_white_alpha(30)),
                    StrokeKind::Inside,
                );
                let inside = Rect::from_min_max(
                    pos2(body.left() + 6., top + 5.),
                    pos2(body.right() - 6., body.bottom() - 4.),
                );
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inside));
                ui.visuals_mut().override_text_color = Some(Color32::from_gray(235));
                ui.spacing_mut().item_spacing.y = 4.;
                let items = self.items.clone();
                if !self.large {
                    if let Some(item) = items.first() {
                        self.row(&mut ui, item, true);
                    }
                    return;
                }
                egui::ScrollArea::vertical()
                    .max_height(height - 58.)
                    .auto_shrink([false, true])
                    .show(&mut ui, |ui| {
                        for (n, item) in items.iter().enumerate() {
                            self.row(ui, item, n == 0);
                        }
                    });
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = vec2(9., 4.);
                    ui.visuals_mut().override_text_color = None;
                    let button = |text| {
                        egui::Button::new(
                            egui::RichText::new(text).size(12.5).color(Color32::WHITE),
                        )
                    };
                    let open = button(tr("Askı’yı aç", "Open the shelf")).fill(BRAND);
                    let plain = Color32::from_white_alpha(22);
                    if ui.add(open).clicked() {
                        say("open");
                        self.leaving = true;
                        self.left = 0.;
                    }
                    if ui.add(button(tr("Temizle", "Clear")).fill(plain)).clicked() {
                        say("clear");
                        self.leaving = true;
                        self.left = 0.;
                    }
                    let never = tr("Bildirimi kapat", "Stop this notice");
                    if ui.add(button(never).fill(plain)).clicked() {
                        say("off");
                        self.leaving = true;
                        self.left = 0.;
                    }
                });
            });
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_items_and_the_pictures_after_them() {
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbaImage::from_pixel(4, 2, image::Rgba([1, 2, 3, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        let mut sent = format!(
            "{{\"items\":[{{\"id\":7,\"text\":null,\"bytes\":{}}},{{\"id\":3,\"text\":\"a\"}}]}}\n",
            png.len()
        )
        .into_bytes();
        sent.extend(&png);
        sent.extend(b"{\"items\":[]}\n");
        let mut got = vec![];
        read(&sent[..], |n| {
            got.push(match n {
                News::Items(i) => format!("{} items", i.len()),
                News::Picture(id, bytes, small) => {
                    assert_eq!(*bytes, png);
                    format!("{id} is {:?}", small.size)
                }
                News::End => "end".into(),
            })
        });
        assert_eq!(got[0], "2 items");
        assert!(got[1].starts_with("7 is "));
        assert_eq!(got[2..], ["0 items", "end"]);
    }
    #[test]
    fn long_texts_become_one_short_line() {
        assert_eq!(line_of("  a\n\n b\t c "), "a b c");
        assert_eq!(line_of(&"ş".repeat(500)).chars().count(), 120);
    }
}
