//! Writing and shapes as outlines, for the two editors.
use eframe::egui;
use std::sync::OnceLock;
use tiny_skia::{Path, PathBuilder, Transform};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

pub const OWN_FONT: &str = "Ubuntu";
/// Every font of the computer, and the one this program draws with.
fn fonts() -> &'static fontdb::Database {
    static FONTS: OnceLock<fontdb::Database> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = fontdb::Database::new();
        for (name, data) in egui::FontDefinitions::default().font_data {
            if name.starts_with("Ubuntu") {
                db.load_font_data(data.font.to_vec());
            }
        }
        db.load_system_fonts();
        db
    })
}
/// The names of the fonts, in order.
pub fn families() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut all: Vec<String> = fonts()
            .faces()
            .filter_map(|f| Some(f.families.first()?.0.clone()))
            .filter(|n| !n.starts_with('.'))
            .collect();
        all.sort_by_key(|n| n.to_lowercase());
        all.dedup();
        all
    })
}
/// Finds the fonts ahead of their first use; there can be thousands.
pub fn warm_up() {
    std::thread::spawn(families);
}

#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Side {
    Left,
    #[default]
    Middle,
    Right,
}
pub struct Writing<'a> {
    pub text: &'a str,
    pub family: &'a str,
    pub bold: bool,
    pub italic: bool,
    pub size: f32,
    pub side: Side,
}
/// A glyph, its font and where it stands in its line.
type Glyph = (fontdb::ID, GlyphId, f32);
struct Pen<'a> {
    to: &'a mut PathBuilder,
    x: f32,
    y: f32,
    scale: f32,
}
impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
}
impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.to.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.to.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.at(x1, y1), self.at(x, y));
        self.to.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2), (x, y)) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.to.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.to.close();
    }
}
fn kerning(face: &Face, a: GlyphId, b: GlyphId) -> f32 {
    face.tables()
        .kern
        .into_iter()
        .flat_map(|k| k.subtables)
        .filter(|t| t.horizontal && !t.variable)
        .find_map(|t| t.glyphs_kerning(a, b))
        .unwrap_or(0) as f32
}
/// The text's outline from its top left corner, and the room it takes.
pub fn write(w: &Writing) -> (Option<Path>, [f32; 2]) {
    let db = fonts();
    let query = fontdb::Query {
        families: &[
            fontdb::Family::Name(w.family),
            fontdb::Family::Name(OWN_FONT),
            fontdb::Family::SansSerif,
        ],
        weight: if w.bold {
            fontdb::Weight::BOLD
        } else {
            fontdb::Weight::NORMAL
        },
        style: if w.italic {
            fontdb::Style::Italic
        } else {
            fontdb::Style::Normal
        },
        ..Default::default()
    };
    // Letters the font does not have come from the first of these that has them.
    let ids = || {
        db.query(&query)
            .into_iter()
            .chain(db.faces().map(|f| f.id))
            .take(400)
    };
    let mut path = PathBuilder::new();
    let mut lines: Vec<(f32, Vec<Glyph>)> = vec![];
    let (mut up, mut down) = (w.size * 0.9, w.size * 0.25);
    if let Some(id) = ids().next() {
        db.with_face_data(id, |data, n| {
            if let Ok(f) = Face::parse(data, n) {
                let s = w.size / f.units_per_em() as f32;
                (up, down) = (f.ascender() as f32 * s, -f.descender() as f32 * s);
            }
        });
    }
    for line in w.text.split('\n') {
        let (mut x, mut glyphs) = (0., vec![]);
        let mut before: Option<(fontdb::ID, GlyphId)> = None;
        for c in line.chars() {
            let found = ids().find_map(|id| {
                db.with_face_data(id, |data, n| {
                    let f = Face::parse(data, n).ok()?;
                    let g = f.glyph_index(c)?;
                    let s = w.size / f.units_per_em() as f32;
                    let near = before
                        .filter(|b| b.0 == id)
                        .map_or(0., |b| kerning(&f, b.1, g) * s);
                    Some((id, g, f.glyph_hor_advance(g).unwrap_or(0) as f32 * s, near))
                })?
            });
            if let Some((id, g, advance, near)) = found {
                x += near;
                glyphs.push((id, g, x));
                x += advance;
                before = Some((id, g));
            }
        }
        lines.push((x, glyphs));
    }
    let width = lines.iter().map(|l| l.0).fold(0., f32::max);
    let step = (up + down) * 1.1;
    for (i, (own, glyphs)) in lines.iter().enumerate() {
        let left = match w.side {
            Side::Left => 0.,
            Side::Middle => (width - own) / 2.,
            Side::Right => width - own,
        };
        for (id, g, x) in glyphs {
            db.with_face_data(*id, |data, n| {
                if let Ok(f) = Face::parse(data, n) {
                    let mut pen = Pen {
                        to: &mut path,
                        x: left + x,
                        y: up + step * i as f32,
                        scale: w.size / f.units_per_em() as f32,
                    };
                    f.outline_glyph(*g, &mut pen);
                }
            });
        }
    }
    let height = step * lines.len() as f32;
    // A font that only comes upright is slanted, and one that only comes light is thickened.
    let face = ids().next().and_then(|id| db.face(id));
    let slanted = !w.italic || face.is_some_and(|f| f.style != fontdb::Style::Normal);
    let heavy = !w.bold || face.is_some_and(|f| f.weight.0 >= 600);
    let path = path.finish().and_then(|p| {
        let more = tiny_skia::Stroke {
            width: w.size * 0.045,
            line_join: tiny_skia::LineJoin::Round,
            ..Default::default()
        };
        let p = match p.stroke(&more, 1.) {
            Some(edge) if !heavy => {
                let mut both = PathBuilder::new();
                both.push_path(&p);
                both.push_path(&edge);
                both.finish()?
            }
            _ => p,
        };
        if slanted {
            Some(p)
        } else {
            p.transform(Transform::from_row(1., 0., -0.2, 1., height * 0.1, 0.))
        }
    });
    (path, [width, height])
}
pub fn paint(color: [u8; 4]) -> tiny_skia::Paint<'static> {
    let mut p = tiny_skia::Paint::default();
    p.set_color_rgba8(color[0], color[1], color[2], color[3]);
    p.anti_alias = true;
    p
}
/// A colour button. egui tidies a transparent colour up each time it shows one, which must not count as a
/// change.
pub fn color_button(ui: &mut egui::Ui, color: &mut [u8; 4]) -> egui::Response {
    let mut own = *color;
    let res = ui.color_edit_button_srgba_unmultiplied(&mut own);
    if res.changed() {
        *color = own;
    }
    res
}
/// Chooses a font by typing a part of its name.
pub fn font(ui: &mut egui::Ui, family: &mut String) {
    let id = ui.id().with("font search");
    egui::ComboBox::from_id_salt("font")
        .width(ui.available_width())
        .truncate()
        .selected_text(family.as_str())
        .height(320.)
        .show_ui(ui, |ui| {
            let mut wanted: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            ui.add(egui::TextEdit::singleline(&mut wanted).hint_text("🔍"));
            let small = wanted.to_lowercase();
            for name in families()
                .iter()
                .filter(|n| n.to_lowercase().contains(&small))
                .take(200)
            {
                ui.selectable_value(family, name.clone(), name);
            }
            ui.data_mut(|d| d.insert_temp(id, wanted));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn turkish_letters_have_outlines() {
        let of = |text| {
            write(&Writing {
                text,
                family: OWN_FONT,
                bold: false,
                italic: false,
                size: 40.,
                side: Side::Left,
            })
        };
        for c in ["ğ", "Ş", "ı", "İ", "ç", "ö", "Ü"] {
            assert!(of(c).0.is_some(), "{c}");
        }
        let (one, two) = (of("A").1, of("A\nAA").1);
        assert!(two[0] > one[0] * 1.8 && (two[1] - one[1] * 2.).abs() < 0.01);
        assert!(of("").0.is_none());
    }

    #[test]
    fn showing_a_colour_does_not_change_it() {
        let mut color = [112, 142, 255, 0];
        let _ = egui::Context::default().run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| color_button(ui, &mut color));
        });
        assert_eq!(color, [112, 142, 255, 0]);
    }
}
