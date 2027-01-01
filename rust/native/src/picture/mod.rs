//! Picture and vector editor: images, shapes, drawn paths and texts in layers.
mod canvas;
mod cutout;
mod doc;

use crate::{
    common::{self, Result, tr},
    ink::{self, Side},
};
use canvas::{Hold, Tool};
use doc::{Adjust, BLENDS, Body, Cache, Doc, Form, Layer, Pic, Shape, Text};
use eframe::egui::*;
use image::{DynamicImage, GrayImage, ImageDecoder, ImageReader, RgbaImage};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant},
};

const FILE: &str = "picture.json";
const ACCENT: Color32 = Color32::from_rgb(112, 142, 255);
const KINDS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif"];

#[derive(Clone, Copy, PartialEq)]
enum Cutout {
    Remove,
    Blur,
}
/// A mask, or what went wrong.
type Found = std::result::Result<GrayImage, String>;
struct Editor {
    orders: Receiver<String>,
    doc: Doc,
    settled: Doc,
    past: Vec<Doc>,
    future: Vec<Doc>,
    pick: Option<usize>,
    tool: Tool,
    hold: Option<Hold>,
    /// Screen pixels for each of the picture's, and where its corner is.
    zoom: f32,
    pan: Vec2,
    fit: bool,
    cache: Cache,
    drawn: Option<(Doc, [u32; 2], Vec2, f32)>,
    map: Option<tiny_skia::Pixmap>,
    texture: Option<TextureHandle>,
    style: Shape,
    brush: f32,
    restore: bool,
    /// The path being drawn, in the picture's own places.
    path: Vec<doc::Node>,
    /// The chosen node of a free shape.
    node: Option<usize>,
    crop: Option<Rect>,
    guides: [Option<f32>; 2],
    write: bool,
    finding: Option<(u64, Cutout, Receiver<Found>)>,
    file: Option<PathBuf>,
    keep: bool,
    export_open: bool,
    format: usize,
    scale: f32,
    quality: u8,
    new_open: bool,
    new_size: [u32; 2],
    message: Option<(String, Instant)>,
}
/// Reads a picture and turns it the way the camera was held.
fn read(path: &Path) -> Result<RgbaImage> {
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let turn = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(turn);
    Ok(image.into_rgba8())
}
pub fn open(path: Option<PathBuf>) -> Result<()> {
    let title = tr("Görsel düzenleyici", "Picture editor");
    let alone = common::only_one("picture", title)?;
    if alone.is_none() && path.is_none() {
        return Ok(());
    }
    let keep = alone.is_some();
    ink::warm_up();
    let window = common::window(title, [1240., 800.])
        .with_min_inner_size([880., 560.])
        .with_drag_and_drop(true);
    common::show(window, move |cc| {
        cc.egui_ctx.set_theme(Theme::Dark);
        let doc: Doc = match &path {
            None => common::load(FILE).unwrap_or_default(),
            Some(_) => Doc::default(),
        };
        let mut e = Editor {
            orders: common::orders(&cc.egui_ctx),
            settled: doc.clone(),
            doc,
            past: vec![],
            future: vec![],
            pick: None,
            tool: Tool::Move,
            hold: None,
            zoom: 1.,
            pan: Vec2::ZERO,
            fit: true,
            cache: Cache::default(),
            drawn: None,
            map: None,
            texture: None,
            style: Shape {
                form: Form::Ellipse,
                fill: [112, 142, 255, 255],
                second: None,
                direction: 90.,
                stroke: [24, 28, 48, 255],
                width: 0.,
                dashed: false,
            },
            brush: 40.,
            restore: false,
            path: vec![],
            node: None,
            crop: None,
            guides: [None; 2],
            write: false,
            finding: None,
            file: None,
            keep,
            export_open: false,
            format: 0,
            scale: 1.,
            quality: 92,
            new_open: false,
            new_size: [1920, 1080],
            message: None,
        };
        if let Some(path) = path {
            e.open_file(&path);
        }
        e
    })
}
impl Editor {
    fn say(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), Instant::now()));
    }
    /// Takes the result apart: what went wrong is shown.
    fn check(&mut self, done: Result<()>) {
        if let Err(e) = done {
            self.say(e.to_string());
        }
    }
    fn restart(&mut self, doc: Doc) {
        self.settled = doc.clone();
        self.doc = doc;
        (self.past, self.future) = (vec![], vec![]);
        (self.pick, self.file, self.crop, self.fit) = (None, None, None, true);
        self.path.clear();
    }
    /// A picture begins a new document, or joins the one that is there.
    fn open_file(&mut self, path: &Path) {
        let done = (|| -> Result<()> {
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("rmpicture"))
            {
                let doc = serde_json::from_slice(&std::fs::read(path)?)?;
                self.restart(doc);
                self.file = Some(path.into());
                return Ok(());
            }
            let image = read(path)?;
            self.restart(Doc {
                size: [image.width(), image.height()],
                back: [0; 4],
                layers: vec![],
            });
            self.place(
                image,
                &path.file_stem().unwrap_or_default().to_string_lossy(),
            );
            self.settled = self.doc.clone();
            Ok(())
        })();
        self.check(done);
    }
    /// A new layer with an image, no larger than the sheet.
    fn place(&mut self, image: RgbaImage, name: &str) {
        let (w, h) = (image.width() as f32, image.height() as f32);
        let [dw, dh] = self.doc.size.map(|n| n as f32);
        let s = (dw / w).min(dh / h).min(1.);
        let body = Body::Image {
            pic: Pic::new(image),
            adjust: Adjust::default(),
        };
        self.add(Layer::new(name, [dw / 2., dh / 2.], [w * s, h * s], body));
    }
    fn add(&mut self, layer: Layer) {
        let at = self
            .pick
            .map_or(self.doc.layers.len(), |i| i + 1)
            .min(self.doc.layers.len());
        self.doc.layers.insert(at, layer);
        self.pick = Some(at);
        self.node = None;
    }
    fn add_files(&mut self, files: Vec<PathBuf>) {
        for path in files {
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("rmpicture"))
                || self.doc.layers.is_empty()
            {
                self.open_file(&path);
                continue;
            }
            match read(&path) {
                Ok(image) => self.place(
                    image,
                    &path.file_stem().unwrap_or_default().to_string_lossy(),
                ),
                Err(e) => self.say(e.to_string()),
            }
        }
    }
    fn paste(&mut self) {
        let image = arboard::Clipboard::new().and_then(|mut c| c.get_image());
        match image.ok().and_then(|i| {
            RgbaImage::from_raw(i.width as u32, i.height as u32, i.bytes.into_owned())
        }) {
            Some(image) => {
                if self.doc.layers.is_empty() {
                    self.restart(Doc {
                        size: [image.width(), image.height()],
                        back: [0; 4],
                        layers: vec![],
                    });
                }
                self.place(image, tr("Panodan", "Clipboard"));
            }
            None => self.say(tr("Panoda resim yok", "No picture on the clipboard")),
        }
    }
    fn undo(&mut self, back: bool) {
        let (from, to) = if back {
            (&mut self.past, &mut self.future)
        } else {
            (&mut self.future, &mut self.past)
        };
        if let Some(d) = from.pop() {
            to.push(std::mem::replace(&mut self.doc, d.clone()));
            self.settled = d;
            self.pick = self.pick.filter(|i| *i < self.doc.layers.len());
            self.node = None;
        }
    }
    fn save(&mut self) {
        let Some(path) = self.file.clone().or_else(|| {
            common::ask_where(
                &dirs::picture_dir().unwrap_or_default(),
                tr("Çizim", "Drawing"),
                "Reminote",
                "rmpicture",
            )
        }) else {
            return;
        };
        let done =
            (|| -> Result<()> { Ok(std::fs::write(&path, serde_json::to_vec(&self.doc)?)?) })();
        if done.is_ok() {
            self.say(format!(
                "✔ {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
            self.file = Some(path);
        }
        self.check(done);
    }
    fn export(&mut self) -> Result<()> {
        let (ext, name) = [
            ("png", "PNG"),
            ("jpg", "JPG"),
            ("webp", "WebP"),
            ("svg", "SVG"),
        ][self.format];
        let dir = dirs::picture_dir().unwrap_or_default();
        let Some(path) = common::ask_where(&dir, tr("Çizim", "Drawing"), name, ext) else {
            return Ok(());
        };
        if self.format == 3 {
            std::fs::write(&path, self.doc.svg()?)?;
        } else {
            let image = self
                .doc
                .render(self.scale)
                .ok_or(tr("Resim çok büyük", "The picture is too large"))?;
            let mut file = std::io::BufWriter::new(std::fs::File::create(&path)?);
            match self.format {
                0 => image.write_to(&mut file, image::ImageFormat::Png)?,
                1 => {
                    // JPG has no transparency: it lies on white.
                    let flat = image::RgbImage::from_fn(image.width(), image.height(), |x, y| {
                        let p = image.get_pixel(x, y);
                        let a = p[3] as u32;
                        image::Rgb(
                            [0, 1, 2].map(|i| ((p[i] as u32 * a + 255 * (255 - a)) / 255) as u8),
                        )
                    });
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, self.quality)
                        .encode_image(&flat)?
                }
                _ => image.write_to(&mut file, image::ImageFormat::WebP)?,
            }
            std::io::Write::flush(&mut file)?;
        }
        self.export_open = false;
        self.say(format!(
            "✔ {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        ));
        Ok(())
    }
    fn copy(&mut self) {
        let done = (|| -> Result<()> {
            let image = self.doc.render(1.).ok_or("-")?;
            arboard::Clipboard::new()?.set_image(arboard::ImageData {
                width: image.width() as usize,
                height: image.height() as usize,
                bytes: image.into_raw().into(),
            })?;
            Ok(())
        })();
        if done.is_ok() {
            self.say(tr("✔ Kopyalandı", "✔ Copied"));
        }
        self.check(done);
    }
    /// Looks for the subject of an image in the background.
    fn find(&mut self, pic: &Arc<Pic>, what: Cutout, ctx: &Context) {
        let (to, mask) = channel();
        let (own, ctx) = (pic.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = to.send(cutout::subject(&own.image).map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
        self.finding = Some((pic.version, what, mask));
    }
    fn found(&mut self) {
        let Some((version, what, mask)) = &self.finding else {
            return;
        };
        let Ok(mask) = mask.try_recv() else { return };
        let (version, what) = (*version, *what);
        self.finding = None;
        let mask = match mask {
            Ok(m) => m,
            Err(e) => return self.say(e),
        };
        for l in &mut self.doc.layers {
            if let Body::Image { pic, .. } = &mut l.body
                && pic.version == version
            {
                let mut image = pic.image.clone();
                match what {
                    Cutout::Remove => {
                        for (p, m) in image.pixels_mut().zip(mask.pixels()) {
                            p[3] = (p[3] as u16 * m[0] as u16 / 255) as u8;
                        }
                    }
                    Cutout::Blur => {
                        let soft = image::imageops::fast_blur(
                            &image,
                            image.width().max(image.height()) as f32 / 70.,
                        );
                        for ((p, s), m) in image.pixels_mut().zip(soft.pixels()).zip(mask.pixels())
                        {
                            for i in 0..3 {
                                p[i] = ((p[i] as u32 * m[0] as u32
                                    + s[i] as u32 * (255 - m[0] as u32))
                                    / 255) as u8;
                            }
                        }
                    }
                }
                *pic = Pic::new(image);
            }
        }
    }
    fn write_text(&mut self, at: [f32; 2]) {
        let mut l = Layer::new(
            tr("Yazı", "Text"),
            at,
            [10., 10.],
            Body::Text(Text {
                text: tr("Yazın", "Your text").into(),
                family: ink::OWN_FONT.into(),
                bold: false,
                italic: false,
                size: (self.doc.size[1] as f32 / 12.).max(12.),
                side: Side::Left,
                color: if self.style.fill[3] > 0 {
                    self.style.fill
                } else {
                    [0, 0, 0, 255]
                },
                edge: [255; 4],
                edge_width: 0.,
            }),
        );
        l.measure();
        self.add(l);
        self.tool = Tool::Move;
        self.write = true;
    }
    fn delete(&mut self) {
        if let (Tool::Node, Some(n), Some(i)) = (self.tool, self.node, self.pick)
            && let Body::Shape(Shape {
                form: Form::Free { nodes, .. },
                ..
            }) = &mut self.doc.layers[i].body
            && nodes.len() > 2
        {
            nodes.remove(n.min(nodes.len() - 1));
            self.node = None;
            doc::refit(&mut self.doc.layers[i]);
        } else if let Some(i) = self.pick.take() {
            self.doc.layers.remove(i);
        }
    }
    fn duplicate(&mut self) {
        if let Some(i) = self.pick {
            let mut l = self.doc.layers[i].clone();
            l.at = l.at.map(|v| v + 20.);
            self.add(l);
        }
    }
    fn shift(&mut self, i: usize, up: bool) {
        let to = if up { i + 1 } else { i.wrapping_sub(1) };
        if to < self.doc.layers.len() {
            self.doc.layers.swap(i, to);
            self.pick = Some(to);
        }
    }
    fn apply_crop(&mut self) {
        if let Some(r) = self.crop.take() {
            let whole = Rect::from_min_size(
                Pos2::ZERO,
                vec2(self.doc.size[0] as f32, self.doc.size[1] as f32),
            );
            let r = r.intersect(whole);
            if r.width() >= 1. && r.height() >= 1. {
                self.doc
                    .crop([r.min.x.round(), r.min.y.round()], [r.width(), r.height()]);
                self.fit = true;
            }
        }
        self.tool = Tool::Move;
    }
    fn keys(&mut self, ctx: &Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let pressed = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        let (none, command) = (Modifiers::NONE, Modifiers::COMMAND);
        if pressed(command | Modifiers::SHIFT, Key::Z) || pressed(command, Key::Y) {
            self.undo(false);
        }
        if pressed(command, Key::Z) {
            self.undo(true);
        }
        if pressed(command, Key::S) {
            self.save();
        }
        if pressed(command, Key::D) {
            self.duplicate();
        }
        if pressed(command, Key::Num0) {
            self.fit = true;
        }
        if pressed(none, Key::Delete) || pressed(none, Key::Backspace) {
            self.delete();
        }
        if pressed(none, Key::Enter) {
            if self.crop.is_some() {
                self.apply_crop();
            } else {
                self.finish_path(false);
            }
        }
        if pressed(none, Key::Escape) {
            if !self.path.is_empty() {
                self.finish_path(false);
            } else {
                (self.pick, self.crop, self.tool) = (None, None, Tool::Move);
            }
        }
        for (tool, _, key, _) in canvas::tools() {
            if pressed(none, key) {
                self.choose(tool);
            }
        }
        if let Some(l) = self
            .pick
            .and_then(|i| self.doc.layers.get_mut(i))
            .filter(|l| !l.locked)
        {
            for (key, by) in [
                (Key::ArrowLeft, [-1., 0.]),
                (Key::ArrowRight, [1., 0.]),
                (Key::ArrowUp, [0., -1.]),
                (Key::ArrowDown, [0., 1.]),
            ] {
                for (m, far) in [(Modifiers::SHIFT, 10.), (none, 1.)] {
                    if pressed(m, key) {
                        l.at = [l.at[0] + by[0] * far, l.at[1] + by[1] * far];
                    }
                }
            }
        }
    }
    fn choose(&mut self, tool: Tool) {
        if self.tool != tool {
            self.finish_path(false);
            self.crop = None;
            self.node = None;
            self.tool = tool;
        }
    }

    // Panels

    fn bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.set_min_height(34.);
            if ui.button(tr("Yeni", "New")).clicked() {
                self.new_open = true;
            }
            if ui.button(tr("Aç", "Open")).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        tr("Resim ve çizim", "Pictures and drawings"),
                        &[KINDS, &["rmpicture"]].concat(),
                    )
                    .pick_file()
            {
                self.open_file(&path);
            }
            if ui.button(tr("🖼 Resim ekle", "🖼 Add picture")).clicked()
                && let Some(files) = rfd::FileDialog::new()
                    .add_filter(tr("Resim", "Pictures"), KINDS)
                    .pick_files()
            {
                self.add_files(files);
            }
            if ui.button(tr("Yapıştır", "Paste")).clicked() {
                self.paste();
            }
            ui.separator();
            if ui
                .add_enabled(!self.past.is_empty(), Button::new("↩"))
                .on_hover_text("Ctrl+Z")
                .clicked()
            {
                self.undo(true);
            }
            if ui
                .add_enabled(!self.future.is_empty(), Button::new("↪"))
                .on_hover_text("Ctrl+Y")
                .clicked()
            {
                self.undo(false);
            }
            ui.separator();
            if ui
                .button(format!("{:.0}%", self.zoom * 100.))
                .on_hover_text(tr("Pencereye sığdır (Ctrl+0)", "Fit the window (Ctrl+0)"))
                .clicked()
            {
                self.fit = true;
            }
            if let Some((text, since)) = &self.message {
                if since.elapsed().as_secs() < 5 {
                    ui.label(text);
                    ui.ctx().request_repaint_after(Duration::from_secs(1));
                } else {
                    self.message = None;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        Button::new(
                            RichText::new(tr("Dışa aktar", "Export")).color(Color32::WHITE),
                        )
                        .fill(common::BRAND),
                    )
                    .clicked()
                {
                    self.export_open = true;
                }
                if ui.button(tr("Kopyala", "Copy")).clicked() {
                    self.copy();
                }
                if ui
                    .button(tr("Kaydet", "Save"))
                    .on_hover_text("Ctrl+S")
                    .clicked()
                {
                    self.save();
                }
            });
        });
    }
    fn toolbox(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            for (tool, icon, key, name) in canvas::tools() {
                let own = self.tool == tool;
                if ui
                    .add(
                        Button::selectable(own, RichText::new(icon).size(18.))
                            .min_size(vec2(38., 34.)),
                    )
                    .on_hover_text(format!("{name} ({})", key.name()))
                    .clicked()
                {
                    self.choose(tool);
                }
            }
        });
    }
    fn details(&mut self, ui: &mut Ui) {
        ui.spacing_mut().slider_width = 120.;
        match self.tool {
            Tool::Eraser => {
                ui.strong(tr("Silgi", "Eraser"));
                ui.add(
                    Slider::new(&mut self.brush, 2.0..=400.)
                        .logarithmic(true)
                        .text(tr("Boyut", "Size")),
                );
                ui.checkbox(
                    &mut self.restore,
                    tr("Silineni geri getir", "Bring back what was erased"),
                );
                if !self
                    .pick
                    .is_some_and(|i| matches!(self.doc.layers[i].body, Body::Image { .. }))
                {
                    ui.weak(tr(
                        "Önce bir resim katmanı seç.",
                        "Choose an image layer first.",
                    ));
                }
                ui.separator();
            }
            Tool::Crop => {
                ui.strong(tr("Kırp", "Crop"));
                ui.weak(tr(
                    "Alanı çiz, Enter ile uygula.",
                    "Draw the area, press Enter.",
                ));
                if ui
                    .add_enabled(self.crop.is_some(), Button::new(tr("Uygula", "Apply")))
                    .clicked()
                {
                    self.apply_crop();
                }
                ui.separator();
            }
            Tool::Pen => {
                ui.weak(tr("Tıkla: köşe. Sürükle: eğri. İlk noktaya tıkla: kapat. Enter: bitir.", "Click for a corner, drag for a curve. Click the first point to close, Enter to end."));
                ui.separator();
            }
            Tool::Node => {
                ui.weak(tr("Noktaları ve kollarını sürükle. Çizgiye çift tıkla: nokta ekle. Noktaya çift tıkla: köşe / eğri.", "Drag points and handles. Double-click the line to add a point, a point to switch corner and curve."));
                ui.separator();
            }
            _ => {}
        }
        match self.pick.filter(|i| *i < self.doc.layers.len()) {
            Some(i) => self.layer_details(ui, i),
            None if matches!(
                self.tool,
                Tool::Move | Tool::Crop | Tool::Eraser | Tool::Node | Tool::Drop
            ) =>
            {
                self.sheet_details(ui)
            }
            None => {
                ui.strong(tr("Yeni şeklin görünümü", "How new shapes look"));
                shape_details(ui, &mut self.style);
            }
        }
    }
    fn sheet_details(&mut self, ui: &mut Ui) {
        ui.strong(tr("Sayfa", "Sheet"));
        Grid::new("sheet").num_columns(2).show(ui, |ui| {
            ui.label(tr("Boyut", "Size"));
            ui.horizontal(|ui| {
                ui.add(DragValue::new(&mut self.doc.size[0]).range(1..=12000));
                ui.label("×");
                ui.add(DragValue::new(&mut self.doc.size[1]).range(1..=12000));
            });
            ui.end_row();
            ui.label(tr("Zemin", "Ground"));
            ui.horizontal(|ui| {
                ink::color_button(ui, &mut self.doc.back);
                if ui.button(tr("Saydam", "Transparent")).clicked() {
                    self.doc.back = [0; 4];
                }
            });
            ui.end_row();
        });
    }
    fn layer_details(&mut self, ui: &mut Ui, i: usize) {
        let sheet = self.doc.size.map(|n| n as f32);
        let busy = self.finding.is_some();
        let mut find = None;
        let l = &mut self.doc.layers[i];
        ui.add(TextEdit::singleline(&mut l.name).desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            for (k, part, icon, name) in [
                (0, 0., "⬅", tr("Sola", "Left")),
                (0, 0.5, "↔", tr("Ortaya", "Middle")),
                (0, 1., "➡", tr("Sağa", "Right")),
                (1, 0., "⬆", tr("Üste", "Top")),
                (1, 0.5, "↕", tr("Ortaya", "Middle")),
                (1, 1., "⬇", tr("Alta", "Bottom")),
            ] {
                if ui.small_button(icon).on_hover_text(name).clicked() {
                    l.at[k] = l.size[k] / 2. + (sheet[k] - l.size[k]) * part;
                }
            }
        });
        Grid::new("layer").num_columns(2).show(ui, |ui| {
            ui.label(tr("Yer", "Place"));
            ui.horizontal(|ui| {
                for k in 0..2 {
                    let mut v = l.at[k] - l.size[k] / 2.;
                    if ui.add(DragValue::new(&mut v).max_decimals(1)).changed() {
                        l.at[k] = v + l.size[k] / 2.;
                    }
                }
                ui.add(DragValue::new(&mut l.angle).suffix("°").max_decimals(1));
            });
            ui.end_row();
            if !matches!(l.body, Body::Text(_)) {
                ui.label(tr("Boyut", "Size"));
                ui.horizontal(|ui| {
                    ui.add(
                        DragValue::new(&mut l.size[0])
                            .range(1.0..=20000.)
                            .max_decimals(1),
                    );
                    ui.add(
                        DragValue::new(&mut l.size[1])
                            .range(1.0..=20000.)
                            .max_decimals(1),
                    );
                });
                ui.end_row();
            }
            ui.label(tr("Çevir", "Flip"));
            ui.horizontal(|ui| {
                ui.toggle_value(&mut l.mirror[0], tr("Yatay", "Across"));
                ui.toggle_value(&mut l.mirror[1], tr("Dikey", "Down"));
            });
            ui.end_row();
            ui.label(tr("Opaklık", "Opacity"));
            ui.add(Slider::new(&mut l.opacity, 0.0..=1.).max_decimals(2));
            ui.end_row();
            ui.label(tr("Karışım", "Blend"));
            let names = [
                tr("Normal", "Normal"),
                tr("Çoğalt", "Multiply"),
                tr("Ekran", "Screen"),
                tr("Kaplama", "Overlay"),
                tr("Koyulaştır", "Darken"),
                tr("Aç", "Lighten"),
                tr("Yumuşak ışık", "Soft light"),
                tr("Fark", "Difference"),
            ];
            debug_assert_eq!(names.len(), BLENDS.len());
            ComboBox::from_id_salt("blend")
                .selected_text(names[l.blend.min(7)])
                .show_ui(ui, |ui| {
                    for (n, name) in names.iter().enumerate() {
                        ui.selectable_value(&mut l.blend, n, *name);
                    }
                });
            ui.end_row();
        });
        ui.separator();
        let mut nodes = false;
        match &mut l.body {
            Body::Shape(s) => {
                shape_details(ui, s);
                if !matches!(s.form, Form::Free { .. } | Form::Line | Form::Arrow)
                    && ui
                        .button(tr("Düğümlere çevir", "Turn into points"))
                        .clicked()
                {
                    nodes = true;
                }
            }
            Body::Text(t) => {
                let before = t.clone();
                let field = ui.add(
                    TextEdit::multiline(&mut t.text)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(&mut self.write) {
                    field.request_focus();
                }
                text_details(ui, t);
                if *t != before {
                    l.measure();
                }
            }
            Body::Image { pic, adjust } => {
                ui.strong(tr("Yapay zekâ (bu bilgisayarda)", "AI (on this computer)"));
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(tr("Arka planı sil", "Remove background"))
                            .clicked()
                        {
                            find = Some((pic.clone(), Cutout::Remove));
                        }
                        if ui
                            .button(tr("Arka planı bulanıklaştır", "Blur background"))
                            .clicked()
                        {
                            find = Some((pic.clone(), Cutout::Blur));
                        }
                    });
                });
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("Konu aranıyor…", "Looking for the subject…"));
                    });
                }
                if ui
                    .link(tr(
                        "Silinen her yeri geri getir",
                        "Bring back everything erased",
                    ))
                    .clicked()
                {
                    let mut image = pic.image.clone();
                    image.pixels_mut().for_each(|p| p[3] = 255);
                    *pic = Pic::new(image);
                }
                ui.separator();
                Grid::new("adjust").num_columns(2).show(ui, |ui| {
                    for (name, v, range) in [
                        (tr("Işık", "Light"), &mut adjust.light, -1.0..=1.),
                        (tr("Karşıtlık", "Contrast"), &mut adjust.contrast, -1.0..=1.),
                        (tr("Doygunluk", "Saturation"), &mut adjust.colour, -1.0..=1.),
                        (tr("Sıcaklık", "Warmth"), &mut adjust.warmth, -1.0..=1.),
                        (tr("Ton", "Tint"), &mut adjust.tint, -1.0..=1.),
                        (tr("Keskinlik", "Sharpness"), &mut adjust.sharpen, 0.0..=1.),
                        (tr("Bulanıklık", "Blur"), &mut adjust.blur, 0.0..=40.),
                        (
                            tr("Kenar karartma", "Vignette"),
                            &mut adjust.vignette,
                            0.0..=1.,
                        ),
                    ] {
                        ui.label(name);
                        if ui
                            .add(Slider::new(v, range).max_decimals(2))
                            .double_clicked()
                        {
                            *v = 0.;
                        }
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    let looks = [
                        (
                            tr("Siyah beyaz", "B/W"),
                            Adjust {
                                colour: -1.,
                                contrast: 0.15,
                                ..Adjust::default()
                            },
                        ),
                        (
                            tr("Sıcak", "Warm"),
                            Adjust {
                                warmth: 0.5,
                                colour: 0.1,
                                ..Adjust::default()
                            },
                        ),
                        (
                            tr("Soğuk", "Cool"),
                            Adjust {
                                warmth: -0.45,
                                ..Adjust::default()
                            },
                        ),
                        (
                            tr("Canlı", "Vivid"),
                            Adjust {
                                colour: 0.35,
                                contrast: 0.2,
                                ..Adjust::default()
                            },
                        ),
                    ];
                    for (name, look) in looks {
                        if ui.small_button(name).clicked() {
                            *adjust = look;
                        }
                    }
                });
                if ui.button(tr("Ayarları sıfırla", "Reset")).clicked() {
                    *adjust = Adjust::default();
                }
            }
        }
        if nodes
            && let Some((points, closed)) = l.outline().and_then(|p| doc::nodes_of(&p, l.size))
            && let Body::Shape(s) = &mut l.body
        {
            s.form = Form::Free {
                nodes: points,
                closed,
            };
            self.tool = Tool::Node;
        }
        if let Some((pic, what)) = find {
            self.find(&pic, what, ui.ctx());
        }
    }
    fn layers(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.strong(tr("Katmanlar", "Layers"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(self.pick.is_some(), |ui| {
                    if ui.small_button("🗑").on_hover_text("Delete").clicked() {
                        self.node = None;
                        self.delete();
                    }
                    if ui.small_button("🗐").on_hover_text("Ctrl+D").clicked() {
                        self.duplicate();
                    }
                    if let Some(i) = self.pick {
                        if ui
                            .small_button("⬇")
                            .on_hover_text(tr("Alta", "Lower"))
                            .clicked()
                        {
                            self.shift(i, false);
                        }
                        if ui
                            .small_button("⬆")
                            .on_hover_text(tr("Üste", "Higher"))
                            .clicked()
                        {
                            self.shift(i, true);
                        }
                    }
                });
            });
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for i in (0..self.doc.layers.len()).rev() {
                let l = &mut self.doc.layers[i];
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    if ui
                        .add(
                            Button::new(if l.visible { "👁" } else { "–" })
                                .frame(false)
                                .min_size(vec2(20., 20.)),
                        )
                        .clicked()
                    {
                        l.visible = !l.visible;
                    }
                    if ui
                        .add(
                            Button::new(if l.locked { "🔒" } else { "🔓" })
                                .frame(false)
                                .min_size(vec2(20., 20.)),
                        )
                        .clicked()
                    {
                        l.locked = !l.locked;
                    }
                    let icon = match &l.body {
                        Body::Image { .. } => "🖼",
                        Body::Shape(_) => "⬟",
                        Body::Text(_) => "🔤",
                    };
                    let row =
                        Button::selectable(self.pick == Some(i), format!("{icon} {}", l.name))
                            .truncate();
                    if ui.add(row).clicked() {
                        self.pick = Some(i);
                        self.node = None;
                    }
                });
            }
            if self.doc.layers.is_empty() {
                ui.weak(tr(
                    "Bir resim bırak ya da şekil çiz.",
                    "Drop a picture or draw a shape.",
                ));
            }
        });
    }
    fn windows(&mut self, ctx: &Context) {
        let mut open = self.export_open;
        Window::new(tr("Dışa aktar", "Export"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (i, name) in ["PNG", "JPG", "WebP", "SVG"].into_iter().enumerate() {
                        ui.selectable_value(&mut self.format, i, name);
                    }
                });
                if self.format < 3 {
                    ui.horizontal(|ui| {
                        for s in [0.5, 1., 2., 3.] {
                            ui.selectable_value(&mut self.scale, s, format!("{s}×"));
                        }
                        let [w, h] = self.doc.size.map(|n| (n as f32 * self.scale).round());
                        ui.weak(format!("{w}×{h}"));
                    });
                } else {
                    ui.weak(tr(
                        "Şekiller vektör kalır, yazılar eğriye çevrilir.",
                        "Shapes stay vectors, texts become outlines.",
                    ));
                }
                if self.format == 1 {
                    ui.add(Slider::new(&mut self.quality, 40..=100).text(tr("Kalite", "Quality")));
                }
                if ui
                    .add(
                        Button::new(RichText::new(tr("Kaydet…", "Save…")).color(Color32::WHITE))
                            .fill(common::BRAND),
                    )
                    .clicked()
                {
                    let done = self.export();
                    self.check(done);
                }
            });
        self.export_open &= open;
        let mut open = self.new_open;
        let mut make = false;
        Window::new(tr("Yeni sayfa", "New sheet"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                for (name, size) in [
                    (tr("Ekran 1920×1080", "Screen 1920×1080"), [1920, 1080]),
                    (tr("Kare 1080×1080", "Square 1080×1080"), [1080, 1080]),
                    (tr("Hikâye 1080×1920", "Story 1080×1920"), [1080, 1920]),
                    (tr("A4 (300 dpi)", "A4 (300 dpi)"), [2480, 3508]),
                    (tr("Simge 512×512", "Icon 512×512"), [512, 512]),
                ] {
                    ui.selectable_value(&mut self.new_size, size, name);
                }
                ui.horizontal(|ui| {
                    ui.add(DragValue::new(&mut self.new_size[0]).range(1..=12000));
                    ui.label("×");
                    ui.add(DragValue::new(&mut self.new_size[1]).range(1..=12000));
                });
                make = ui.button(tr("Oluştur", "Create")).clicked();
            });
        self.new_open = open && !make;
        if make {
            self.restart(Doc {
                size: self.new_size,
                ..Doc::default()
            });
        }
    }
}
fn shape_details(ui: &mut Ui, s: &mut Shape) {
    Grid::new("shape").num_columns(2).show(ui, |ui| {
        match &mut s.form {
            Form::Rect { round } => {
                ui.label(tr("Köşe", "Corners"));
                ui.add(Slider::new(round, 0.0..=1.).show_value(false));
                ui.end_row();
            }
            Form::Polygon { sides } => {
                ui.label(tr("Kenar sayısı", "Sides"));
                ui.add(Slider::new(sides, 3..=12));
                ui.end_row();
            }
            Form::Star { points, inner } => {
                ui.label(tr("Uç sayısı", "Points"));
                ui.add(Slider::new(points, 3..=24));
                ui.end_row();
                ui.label(tr("Derinlik", "Depth"));
                ui.add(Slider::new(inner, 0.1..=0.95).show_value(false));
                ui.end_row();
            }
            Form::Free { closed, .. } => {
                ui.label(tr("Yol", "Path"));
                ui.checkbox(closed, tr("kapalı", "closed"));
                ui.end_row();
            }
            _ => {}
        }
        if !matches!(s.form, Form::Line | Form::Arrow) {
            ui.label(tr("Dolgu", "Fill"));
            ui.horizontal(|ui| {
                ink::color_button(ui, &mut s.fill);
                let mut on = s.second.is_some();
                if ui.checkbox(&mut on, tr("geçişli", "gradient")).changed() {
                    s.second = on.then_some([255, 140, 90, 255]);
                }
                if let Some(c) = &mut s.second {
                    ink::color_button(ui, c);
                }
            });
            ui.end_row();
            if s.second.is_some() {
                ui.label(tr("Yön", "Direction"));
                ui.add(
                    Slider::new(&mut s.direction, 0.0..=360.)
                        .suffix("°")
                        .max_decimals(0),
                );
                ui.end_row();
            }
        }
        ui.label(tr("Çizgi", "Line"));
        ui.horizontal(|ui| {
            ink::color_button(ui, &mut s.stroke);
            ui.add(
                DragValue::new(&mut s.width)
                    .range(0.0..=400.)
                    .speed(0.2)
                    .suffix(" px")
                    .max_decimals(1),
            );
            ui.checkbox(&mut s.dashed, tr("kesik", "dashed"));
        });
        ui.end_row();
    });
}
fn text_details(ui: &mut Ui, t: &mut Text) {
    crate::ink::font(ui, &mut t.family);
    ui.horizontal(|ui| {
        ui.toggle_value(&mut t.bold, RichText::new("B").strong());
        ui.toggle_value(&mut t.italic, RichText::new("I").italics());
        for (side, name) in [
            (Side::Left, tr("Sol", "Left")),
            (Side::Middle, tr("Orta", "Middle")),
            (Side::Right, tr("Sağ", "Right")),
        ] {
            ui.selectable_value(&mut t.side, side, name);
        }
    });
    Grid::new("text").num_columns(2).show(ui, |ui| {
        ui.label(tr("Boyut", "Size"));
        ui.add(
            DragValue::new(&mut t.size)
                .range(4.0..=2000.)
                .max_decimals(1),
        );
        ui.end_row();
        ui.label(tr("Renk", "Colour"));
        ink::color_button(ui, &mut t.color);
        ui.end_row();
        ui.label(tr("Kenar", "Outline"));
        ui.horizontal(|ui| {
            ink::color_button(ui, &mut t.edge);
            ui.add(
                DragValue::new(&mut t.edge_width)
                    .range(0.0..=200.)
                    .speed(0.2)
                    .suffix(" px")
                    .max_decimals(1),
            );
        });
        ui.end_row();
    });
}
impl eframe::App for Editor {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.keep
            && let Err(e) = common::save(FILE, &self.doc)
        {
            eprintln!("{FILE}: {e}");
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        while let Ok(line) = self.orders.try_recv() {
            if line == "front" {
                common::to_front(ctx);
            }
        }
        self.found();
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        self.add_files(dropped);
        self.keys(ctx);
        let side = |m| Frame::side_top_panel(&ctx.style()).inner_margin(m);
        TopBottomPanel::top("bar")
            .frame(side(8.))
            .show(ctx, |ui| self.bar(ui));
        SidePanel::left("tools")
            .exact_width(52.)
            .resizable(false)
            .frame(side(6.))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.toolbox(ui))
            });
        SidePanel::right("details")
            .exact_width(300.)
            .resizable(false)
            .frame(side(10.))
            .show(ctx, |ui| {
                TopBottomPanel::bottom("layers")
                    .resizable(true)
                    .default_height(230.)
                    .frame(Frame::NONE.inner_margin(Margin {
                        top: 8,
                        ..Margin::ZERO
                    }))
                    .show_inside(ui, |ui| self.layers(ui));
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.details(ui));
            });
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::from_gray(20)))
            .show(ctx, |ui| self.canvas(ui));
        self.windows(ctx);
        if self.doc != self.settled
            && self.hold.is_none()
            && !ctx.input(|i| i.pointer.any_down())
            && !ctx.wants_keyboard_input()
        {
            self.past
                .push(std::mem::replace(&mut self.settled, self.doc.clone()));
            self.future.clear();
            if self.past.len() > 80 {
                self.past.remove(0);
            }
        }
    }
}
