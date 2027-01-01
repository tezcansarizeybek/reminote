mod model;
mod output;
mod paint;
mod ui;
use crate::{
    common::{self, Result, tr},
    overlay::Overlay,
};
use eframe::egui::{ViewportCommand as Cmd, *};
use image::RgbaImage;
use model::{Tool::*, *};
use std::time::{Duration, Instant};

fn bounds(img: &RgbaImage) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(img.width() as f32, img.height() as f32))
}
fn texture(ctx: &Context, img: &RgbaImage) -> TextureHandle {
    ctx.load_texture(
        "snip",
        ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img),
        TextureOptions::NEAREST,
    )
}
enum Source {
    Live(Overlay),
    #[cfg(debug_assertions)]
    Fake(RgbaImage, Option<TextureHandle>),
}
impl Source {
    fn img(&self) -> &RgbaImage {
        match self {
            Self::Live(o) => &o.screen.picture,
            #[cfg(debug_assertions)]
            Self::Fake(i, _) => i,
        }
    }
    fn draw(&mut self, ctx: &Context, p: &Painter) -> (Rect, TextureId) {
        match self {
            Self::Live(o) => {
                let r = o.draw(ctx, p);
                (r, o.texture().unwrap())
            }
            #[cfg(debug_assertions)]
            Self::Fake(i, t) => {
                let id = t.get_or_insert_with(|| texture(ctx, i)).id();
                let r = ctx.screen_rect();
                p.image(
                    id,
                    r,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                (r, id)
            }
        }
    }
}
pub fn open() -> Result<()> {
    let Some(lock) = common::only_one("snip", "Reminote")? else {
        return Ok(());
    };
    if let Some(n) = std::env::var("REMINOTE_SNIP_DELAY")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| matches!(n, 3 | 5 | 10))
    {
        std::thread::sleep(Duration::from_secs(n));
    }
    let live = || -> Result<_> {
        let o = Overlay::new()?;
        let win = o.window();
        let list = output::windows(&o);
        Ok((Source::Live(o), win, list))
    };
    #[cfg(debug_assertions)]
    let (source, win, windows) = if let Some(path) = std::env::var_os("REMINOTE_SNIP_IMAGE") {
        let i = image::open(path)?.into_rgba8();
        (
            Source::Fake(i, None),
            common::window("Reminote", [1200., 750.]).with_resizable(false),
            vec![Rect::from_min_max(pos2(108., 70.), pos2(1092., 663.))],
        )
    } else {
        live()?
    };
    #[cfg(not(debug_assertions))]
    let (source, win, windows) = live()?;
    let delay = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
    let restart = delay.clone();
    common::show(win, move |_| {
        let (rgb, width): ([u8; 3], u8) = common::load("snip.json").unwrap_or(([236, 68, 77], 4));
        let app = Editor {
            source,
            windows,
            doc: Doc {
                crop: Rect::ZERO,
                marks: vec![],
            },
            history: History::default(),
            tool: Select,
            color: Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
            width: width.clamp(2, 8) as f32,
            selected: None,
            typing: false,
            drag: None,
            cache: None,
            pin: None,
            notice: None,
            delay: restart,
            scale: Vec2::splat(1.),
            error: false,
        };
        #[cfg(debug_assertions)]
        let app = {
            let mut app = app;
            if matches!(app.source, Source::Fake(..))
                && std::env::var_os("REMINOTE_SNIP_DEMO").is_some()
            {
                app.demo();
            }
            app
        };
        app
    })?;
    drop(lock);
    let wait = delay.load(std::sync::atomic::Ordering::Relaxed);
    if wait > 0 {
        std::process::Command::new(std::env::current_exe()?)
            .arg("snip")
            .env("REMINOTE_SNIP_DELAY", wait.to_string())
            .spawn()?;
    }
    Ok(())
}
#[derive(Clone, Copy)]
enum Action {
    Undo,
    Redo,
    Delete,
    Copy,
    Save,
    Pin,
    Edit,
    Ocr,
    Delay(u8),
    Back,
}
#[derive(Clone, Copy)]
enum Motion {
    Capture,
    Resize(usize),
    Move(usize),
    Draw(usize),
}
struct Drag {
    start: Pos2,
    before: Doc,
    kind: Motion,
}
struct Editor {
    source: Source,
    windows: Vec<Rect>,
    doc: Doc,
    history: History,
    tool: Tool,
    color: Color32,
    width: f32,
    selected: Option<usize>,
    typing: bool,
    drag: Option<Drag>,
    cache: Option<(RgbaImage, TextureHandle)>,
    pin: Option<f32>,
    notice: Option<(Instant, &'static str)>,
    delay: std::sync::Arc<std::sync::atomic::AtomicU8>,
    scale: Vec2,
    error: bool,
}
impl Editor {
    #[cfg(debug_assertions)]
    fn demo(&mut self) {
        self.doc.crop = Rect::from_min_max(pos2(330., 90.), pos2(1040., 575.))
            .intersect(bounds(self.source.img()));
        for (tool, x, y, u, v, s) in [
            (Arrow, 684., 186., 581., 270., ""),
            (Rectangle, 911., 217., 981., 441., ""),
            (Text, 703., 159., 703., 159., "Hedef"),
            (Step, 879., 243., 879., 243., "1"),
            (Blur, 450., 476., 641., 510., ""),
            (Highlight, 369., 548., 637., 548., ""),
        ] {
            let mut m = Mark::new(tool, pos2(x, y), self.color, 4.);
            m.b = pos2(u, v);
            m.text = s.into();
            if tool == Highlight {
                m.color = Color32::from_rgb(255, 234, 92);
                m.path.push(m.b);
            }
            self.doc.marks.push(m);
        }
    }
    fn screen(&self, r: Rect) -> Rect {
        Rect::from_min_max(
            (r.min.to_vec2() / self.scale).to_pos2(),
            (r.max.to_vec2() / self.scale).to_pos2(),
        )
    }
    fn window_at(&self, p: Pos2) -> Rect {
        self.windows
            .iter()
            .copied()
            .find(|r| r.contains(p))
            .unwrap_or_else(|| bounds(self.source.img()))
    }
    fn finish(&mut self) {
        if self.typing
            && let Some(i) = self.selected
            && self.doc.marks[i].text.is_empty()
        {
            self.doc.marks.remove(i);
            self.cache = None;
        }
        self.typing = false;
        self.selected = None;
    }
    fn begin(&mut self, p: Pos2) {
        self.finish();
        self.error = false;
        let before = self.doc.clone();
        let r = self.doc.crop;
        let kind = if !r.is_positive() {
            Motion::Capture
        } else if let Some(i) = handles(self.screen(r))
            .iter()
            .position(|q| q.distance((p.to_vec2() / self.scale).to_pos2()) <= 7.)
        {
            Motion::Resize(i)
        } else if !r.contains(p) {
            return;
        } else if self.tool == Select {
            if let Some(i) = self
                .doc
                .marks
                .iter()
                .rposition(|m| m.hit(p, 5. * self.scale.x))
            {
                self.selected = Some(i);
                Motion::Move(i)
            } else {
                Motion::Resize(8)
            }
        } else {
            let i = self.doc.marks.len();
            let mut m = Mark::new(self.tool, p, self.color, self.width);
            if self.tool == Step {
                m.text = (1 + self.doc.marks.iter().filter(|m| m.tool == Step).count()).to_string();
            }
            self.doc.marks.push(m);
            self.selected = Some(i);
            self.typing = self.tool == Text;
            self.cache = None;
            Motion::Draw(i)
        };
        self.drag = Some(Drag {
            start: p,
            before,
            kind,
        });
    }
    fn motion(&mut self, p: Pos2, end: bool) {
        let Some(d) = &self.drag else { return };
        let limit = bounds(self.source.img());
        let delta = p - d.start;
        match d.kind {
            Motion::Capture => {
                let r = Rect::from_two_pos(d.start, p);
                self.doc.crop = if end && (!r.is_positive() || delta.length() < 3. * self.scale.x) {
                    self.window_at(d.start)
                } else {
                    r
                };
            }
            Motion::Resize(h) => self.doc.crop = adjust(d.before.crop, h, delta, limit),
            Motion::Move(i) => {
                let mut m = d.before.marks[i].clone();
                m.shift(
                    m.a.clamp(self.doc.crop.min - delta, self.doc.crop.max - delta) + delta - m.a,
                );
                self.doc.marks[i] = m;
            }
            Motion::Draw(i) => {
                let m = &mut self.doc.marks[i];
                let p = self.doc.crop.clamp(p);
                if !matches!(m.tool, Step | Text) {
                    m.b = p;
                }
                if matches!(m.tool, Pen | Highlight) && m.path.last() != Some(&p) {
                    m.path.push(p);
                }
            }
        }
        self.cache = None;
        if end {
            let d = self.drag.take().unwrap();
            if !matches!(d.kind, Motion::Capture) && d.before != self.doc {
                self.history.push(d.before);
            }
        }
    }
    fn render(&mut self, ctx: &Context) {
        if self.cache.is_none() && self.doc.crop.is_positive() {
            let img = paint::render(ctx, self.source.img(), &self.doc);
            #[cfg(debug_assertions)]
            if matches!(self.source, Source::Fake(..))
                && let Some(path) = std::env::var_os("REMINOTE_SNIP_EXPORT")
            {
                img.save(path).unwrap();
            }
            let tex = texture(ctx, &img);
            self.cache = Some((img, tex));
        }
    }
    fn action(&mut self, ctx: &Context, a: Action) {
        let close = || ctx.send_viewport_cmd(Cmd::Close);
        if matches!(a, Action::Back) {
            if let Some(d) = self.drag.take() {
                self.doc = d.before;
                self.selected = None;
                self.typing = false;
            } else if self.typing {
                self.finish();
            } else if self.doc.crop.is_positive() {
                self.finish();
                self.doc.crop = Rect::ZERO;
                self.doc.marks.clear();
                self.history = History::default();
                self.tool = Select;
            } else {
                close();
            }
            self.cache = None;
            return;
        }
        if self.drag.is_some() {
            return;
        }
        match a {
            Action::Delay(n) => {
                self.delay.store(n, std::sync::atomic::Ordering::Relaxed);
                close();
            }
            Action::Ocr => {
                println!("ocr");
                close();
            }
            Action::Undo | Action::Redo => {
                self.finish();
                self.history.apply(&mut self.doc, matches!(a, Action::Redo));
                self.cache = None;
            }
            Action::Delete => {
                if let Some(i) = self.selected.take() {
                    self.history.push(self.doc.clone());
                    self.doc.marks.remove(i);
                    self.typing = false;
                    self.cache = None;
                }
            }
            Action::Copy | Action::Save | Action::Pin | Action::Edit
                if self.doc.crop.is_positive() =>
            {
                self.finish();
                self.render(ctx);
                let img = &self.cache.as_ref().unwrap().0;
                if matches!(a, Action::Pin) {
                    let size = bounds(img).size() / ctx.pixels_per_point();
                    let zoom = (460. / size.x).min(350. / size.y).min(1.);
                    self.pin = Some(zoom);
                    ctx.send_viewport_cmd(Cmd::Decorations(false));
                    ctx.send_viewport_cmd(Cmd::WindowLevel(WindowLevel::AlwaysOnTop));
                    ctx.send_viewport_cmd(Cmd::InnerSize(size * zoom));
                    if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
                        ctx.send_viewport_cmd(Cmd::OuterPosition(
                            r.min + self.screen(self.doc.crop).min.to_vec2(),
                        ));
                    }
                    return;
                }
                if matches!(a, Action::Edit) {
                    let open = || -> Result<()> {
                        let path = common::data_dir()?.join("snip.png");
                        img.save(&path)?;
                        common::open_with("picture", &path)
                    };
                    match open() {
                        Ok(()) => close(),
                        Err(e) => {
                            eprintln!("{e}");
                            self.error = true;
                        }
                    }
                    return;
                }
                let copy = matches!(a, Action::Copy);
                let result = if copy {
                    output::copy(img)
                } else {
                    output::save(img)
                };
                if let Err(e) = result {
                    eprintln!("{e}");
                    self.error = true;
                } else {
                    self.notice = Some((
                        Instant::now(),
                        if copy {
                            tr("Kopyalandı", "Copied")
                        } else {
                            tr("Kaydedildi", "Saved")
                        },
                    ));
                    ctx.request_repaint();
                }
            }
            _ => {}
        }
    }
    fn keys(&mut self, ctx: &Context) {
        for event in ctx.input(|i| i.events.clone()) {
            if self.notice.is_some() || self.pin.is_some() {
                break;
            }
            if self.drag.is_some()
                && !matches!(
                    event,
                    Event::Key {
                        key: Key::Escape,
                        ..
                    }
                )
            {
                continue;
            }
            match event {
                Event::Copy => self.action(ctx, Action::Copy),
                Event::Text(s) | Event::Paste(s) if self.typing => {
                    self.doc.marks[self.selected.unwrap()]
                        .text
                        .push_str(&s.replace(['\r', '\n'], " "));
                    self.cache = None;
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } => match key {
                    Key::Escape => self.action(ctx, Action::Back),
                    Key::Enter if self.typing => self.finish(),
                    Key::Enter if !self.doc.crop.is_positive() => {
                        self.doc.crop = bounds(self.source.img());
                        self.cache = None;
                    }
                    Key::Z if m.command => self.action(ctx, Action::Undo),
                    Key::Y if m.command => self.action(ctx, Action::Redo),
                    Key::S if m.command => self.action(ctx, Action::Save),
                    Key::C if m.command => self.action(ctx, Action::Copy),
                    Key::Backspace if self.typing => {
                        self.doc.marks[self.selected.unwrap()].text.pop();
                        self.cache = None;
                    }
                    Key::Delete => self.action(ctx, Action::Delete),
                    _ => {
                        if let Some(v) = (match key {
                            Key::ArrowRight => Some(Vec2::X),
                            Key::ArrowLeft => Some(-Vec2::X),
                            Key::ArrowUp => Some(-Vec2::Y),
                            Key::ArrowDown => Some(Vec2::Y),
                            _ => None,
                        }) && self.doc.crop.is_positive()
                            && self.drag.is_none()
                        {
                            let delta = v * if m.shift { 10. } else { 1. };
                            self.history.push(self.doc.clone());
                            if let Some(i) = self.selected {
                                let mark = &mut self.doc.marks[i];
                                mark.shift(self.doc.crop.clamp(mark.a + delta) - mark.a);
                            } else {
                                self.doc.crop = adjust(
                                    self.doc.crop,
                                    if m.alt { 4 } else { 8 },
                                    delta,
                                    bounds(self.source.img()),
                                );
                            }
                            self.cache = None;
                        }
                    }
                },
                _ => {}
            }
        }
    }
}
impl eframe::App for Editor {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        let _ = common::save(
            "snip.json",
            &(
                self.color.to_srgba_unmultiplied()[..3].to_vec(),
                self.width as u8,
            ),
        );
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let painter = ctx.layer_painter(LayerId::background());
        let screen = ctx.screen_rect();
        if let Some(zoom) = &mut self.pin {
            let (img, tex) = self.cache.as_ref().unwrap();
            painter.image(
                tex.id(),
                screen,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            let (close, drag, scroll) = ctx.input(|i| {
                (
                    i.key_pressed(Key::Escape)
                        || i.pointer.button_double_clicked(PointerButton::Primary),
                    i.pointer.is_decidedly_dragging() && i.pointer.primary_down(),
                    i.raw_scroll_delta.y,
                )
            });
            {
                if close {
                    ctx.send_viewport_cmd(Cmd::Close);
                }
                if drag {
                    ctx.send_viewport_cmd(Cmd::StartDrag);
                }
                if scroll != 0. {
                    *zoom = (*zoom * (scroll.signum() * 0.15).exp()).clamp(0.02, 8.);
                    ctx.send_viewport_cmd(Cmd::InnerSize(
                        bounds(img).size() * *zoom / ctx.pixels_per_point(),
                    ));
                }
            }
            return;
        }
        let (area, id) = self.source.draw(ctx, &painter);
        self.scale = bounds(self.source.img()).size() / area.size();
        if let Some((time, msg)) = self.notice {
            ui::tag(&painter, screen, screen.center(), msg);
            if time.elapsed() > Duration::from_millis(380) {
                ctx.send_viewport_cmd(Cmd::Close);
            } else {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
            return;
        }
        let (pointer, start, down, end) = ctx.input(|i| {
            (
                i.pointer.latest_pos().unwrap_or(screen.center()),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
            )
        });
        let pixel =
            bounds(self.source.img()).clamp(((pointer.to_vec2() * self.scale).to_pos2()).round());
        let blocked = self.toolbar(ctx, screen, pointer);
        if !Popup::is_any_open(ctx) {
            self.keys(ctx);
        }
        if start && !blocked {
            let origin = ctx.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
            self.begin(
                bounds(self.source.img()).clamp((origin.to_vec2() * self.scale).round().to_pos2()),
            );
        }
        if (down || end) && self.drag.is_some() {
            self.motion(pixel, end);
        }
        let capture = self
            .drag
            .as_ref()
            .is_some_and(|d| matches!(d.kind, Motion::Capture))
            || !self.doc.crop.is_positive();
        let crop = if self.doc.crop.is_positive() {
            self.doc.crop
        } else {
            self.window_at(pixel)
        };
        let r = self.screen(crop);
        let shade = Color32::from_black_alpha(132);
        if capture && !self.doc.crop.is_positive() && crop == bounds(self.source.img()) {
            painter.rect_filled(area, 0, Color32::from_black_alpha(78));
        }
        for part in [
            Rect::from_min_max(area.min, pos2(area.right(), r.top())),
            Rect::from_min_max(pos2(area.left(), r.bottom()), area.max),
            Rect::from_min_max(area.left_top() + vec2(0., r.top()), r.left_bottom()),
            Rect::from_min_max(r.right_top(), pos2(area.right(), r.bottom())),
        ] {
            painter.rect_filled(part, 0, shade);
        }
        if !capture && !self.doc.marks.is_empty() {
            self.render(ctx);
            painter.image(
                self.cache.as_ref().unwrap().1.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        self.guides(&painter, r, pointer, capture, blocked, id);
        if self.error {
            ui::tag(
                &painter,
                screen,
                screen.center(),
                tr("İşlem başarısız", "Operation failed"),
            );
        }
    }
}
