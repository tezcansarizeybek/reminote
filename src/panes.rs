//! Uzun metin kutuları. Hiçbir içerik bulunduğu sütunu genişletmez: düz yazı satır kırar, kod yana kayar,
//! belirli bir satırdan sonrası kutunun içinde kaydırılır.
use crate::{
    ui::{BAD, FIELD, GOOD, INK, WARN, rgb},
    workspace::change_text,
};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Frame, Label, Margin, RichText, ScrollArea, TextFormat,
    scroll_area::ScrollBarVisibility,
    text::{LayoutJob, TextWrapping},
    util::cache::{ComputerMut, FrameCache},
};
use std::{hash::Hash, sync::Arc};

/// Tek satırda çizilecek en çok karakter. Sıkıştırılmış dosyalar ekranı dondurmasın.
const LONGEST: usize = 6_000;

/// Kaydırma çubuğu fareyle üstüne gelmeden de görünür ve metnin üstüne binmez.
fn bars(ui: &mut egui::Ui) {
    let scroll = &mut ui.spacing_mut().scroll;
    *scroll = egui::style::ScrollStyle::floating();
    scroll.bar_width = 8.0;
    scroll.floating_width = 6.0;
    scroll.floating_allocated_width = 10.0;
    scroll.dormant_background_opacity = 0.0;
    scroll.dormant_handle_opacity = 0.55;
}

/// Satır kıran metin. `lines` satırdan uzunsa kutunun içinde kayar.
pub fn prose(ui: &mut egui::Ui, id: impl Hash, text: RichText, lines: usize) {
    paged(ui, id, lines, false, |ui| {
        ui.add(Label::new(text).wrap());
    });
}
/// Yazılmakta olan metin, hep sonunu gösterir. Yukarı kaydırınca yerinde kalır.
pub fn live(ui: &mut egui::Ui, id: impl Hash, text: RichText, lines: usize) {
    paged(ui, id, lines, true, |ui| {
        ui.add(Label::new(text).wrap());
    });
}
pub fn paged(
    ui: &mut egui::Ui,
    id: impl Hash,
    lines: usize,
    follow: bool,
    content: impl FnOnce(&mut egui::Ui),
) {
    ui.scope(|ui| {
        bars(ui);
        // Dıştaki kaydırma alanında az yer kalmış olsa da kutu kendi boyunu alır.
        let height = lines as f32 * 19.0;
        ScrollArea::vertical()
            .id_salt(id)
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, true])
            .stick_to_bottom(follow)
            .show(ui, content);
    });
}

/// Eşit boylu satırlar. `most` satırdan sonrası kutunun içinde kayar, yalnızca görünenler çizilir.
pub fn rows(
    ui: &mut egui::Ui,
    id: impl Hash,
    height: f32,
    most: usize,
    count: usize,
    mut row: impl FnMut(&mut egui::Ui, usize),
) {
    ui.scope(|ui| {
        bars(ui);
        ui.spacing_mut().item_spacing.y = 0.0;
        let tall = most as f32 * height;
        ScrollArea::vertical()
            .id_salt(id)
            .max_height(tall)
            .min_scrolled_height(tall)
            .auto_shrink([false, true])
            .show_rows(ui, height, count, |ui, range| {
                for n in range {
                    row(ui, n);
                }
            });
    });
}

/// Yazdıkça büyüyen ama ekranı kaplamadan kendi içinde kayan metin kutusu.
pub fn typed(
    ui: &mut egui::Ui,
    id: impl Hash,
    lines: usize,
    edit: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    ui.scope(|ui| {
        bars(ui);
        let height = lines as f32 * 20.0;
        ScrollArea::vertical()
            .id_salt(id)
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, true])
            .show(ui, edit)
            .inner
    })
    .inner
}

/// Satır kırmayan kod veya çıktı. İki yöne kayar, yalnızca görünen satırlar çizilir.
pub fn code(ui: &mut egui::Ui, id: impl Hash, text: &str, lines: usize) {
    let rows: Vec<(&str, Color32)> = text.lines().map(|line| (line, rgb(INK))).collect();
    grid(ui, id, &rows, lines);
}
fn grid(ui: &mut egui::Ui, id: impl Hash, rows: &[(&str, Color32)], lines: usize) {
    if rows.is_empty() {
        return;
    }
    let font = FontId::monospace(12.5);
    let (height, letter) = ui.fonts(|f| (f.row_height(&font), f.glyph_width(&font, 'm')));
    let longest = rows.iter().map(|(line, _)| columns(line)).max();
    let width = longest.unwrap_or(0).min(LONGEST) as f32 * letter + 6.0;
    ui.scope(|ui| {
        bars(ui);
        ui.spacing_mut().item_spacing.y = 2.0;
        let most = lines as f32 * (height + 2.0) + 12.0;
        // Ekranın dışında kalan kutunun yatay çubuğu görünen alanın kenarına yapışmasın.
        let (top, clip) = (ui.cursor().top(), ui.clip_rect());
        let tall = (rows.len() as f32 * (height + 2.0) + 12.0).min(most);
        let away = top + 24.0 > clip.bottom() || top + tall < clip.top() + 8.0;
        let bar = if away {
            ScrollBarVisibility::AlwaysHidden
        } else {
            ScrollBarVisibility::VisibleWhenNeeded
        };
        ScrollArea::both()
            .id_salt(id)
            .max_height(most)
            .min_scrolled_height(most)
            .scroll_bar_visibility(bar)
            .auto_shrink([false, true])
            .show_rows(ui, height, rows.len(), |ui, range| {
                ui.set_min_width(width.max(ui.available_width()));
                for (line, color) in &rows[range] {
                    let line: String = line.replace('\t', "    ").chars().take(LONGEST).collect();
                    // Boş satır da yer kaplar, yoksa satır sayısı şaşar.
                    let line = if line.is_empty() { " ".into() } else { line };
                    let text = RichText::new(line).font(font.clone()).color(*color);
                    ui.add(Label::new(text).extend());
                }
            });
    });
}
fn columns(line: &str) -> usize {
    line.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

type Lines = Arc<Vec<(char, String)>>;
/// Fark her karede yeniden hesaplanmaz.
#[derive(Default)]
struct Differ;
impl ComputerMut<(&str, &str), Lines> for Differ {
    fn compute(&mut self, (before, after): (&str, &str)) -> Lines {
        let lines = change_text(before, after).into_iter();
        Arc::new(
            lines
                .map(|(mark, line)| (mark, format!("{mark} {line}")))
                .collect(),
        )
    }
}
pub fn diff(ui: &mut egui::Ui, id: impl Hash, before: &str, after: &str) {
    let lines: Lines = ui.memory_mut(|memory| {
        let cache = memory.caches.cache::<FrameCache<Lines, Differ>>();
        cache.get((before, after))
    });
    let rows: Vec<(&str, Color32)> = lines
        .iter()
        .map(|(mark, line)| {
            let color = match mark {
                '-' => BAD,
                '+' => GOOD,
                _ => INK,
            };
            (line.as_str(), rgb(color))
        })
        .collect();
    boxed(ui, |ui| grid(ui, id, &rows, 24));
    if before != after && before.lines().eq(after.lines()) {
        ui.colored_label(rgb(WARN), "Dosyanın satır sonları değişti.");
    }
}
pub fn boxed(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(rgb(FIELD))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(11, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// Açılır başlık. Sığmayan başlık kısalır, tamamı üstüne gelince görünür.
pub fn fold(
    ui: &mut egui::Ui,
    id: impl Hash,
    title: &[(&str, Color32)],
    size: f32,
    content: impl FnOnce(&mut egui::Ui),
) {
    let mut job = LayoutJob::default();
    for (part, color) in title {
        let format = TextFormat::simple(FontId::proportional(size), *color);
        job.append(&part.replace(['\n', '\r'], " "), 0.0, format);
    }
    let whole = job.text.clone();
    let width = ui.available_width() - ui.spacing().indent - 8.0;
    job.wrap = TextWrapping::truncate_at_width(width.max(40.0));
    let galley = ui.fonts(|f| f.layout_job(job));
    let cut = galley.elided;
    let shown = egui::CollapsingHeader::new(galley)
        .id_salt(id)
        .show(ui, |ui| held(ui, content));
    if cut {
        shown.header_response.on_hover_text(whole);
    }
}

/// İçerik beklenmedik biçimde genişlese de sonrakiler hizasını korur.
pub fn held<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let area = ui.available_rect_before_wrap();
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(area));
    let answer = content(&mut inner);
    let size = egui::vec2(area.width(), inner.min_rect().height());
    ui.advance_cursor_after_rect(egui::Rect::from_min_size(area.min, size));
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    type Check = Box<dyn Fn(&mut egui::Ui)>;
    /// Bir çerçeve çizip kapladığı alanı döndürür.
    fn draw(content: impl Fn(&mut egui::Ui)) -> egui::Vec2 {
        let ctx = egui::Context::default();
        let mut size = egui::Vec2::ZERO;
        // İlk kareler ölçü içindir.
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::Area::new("alan".into()).show(ctx, |ui| {
                    ui.set_width(300.0);
                    ui.set_max_width(300.0);
                    // Gerçekte bu kutular dar bir kaydırma alanının içindedir.
                    ScrollArea::vertical().max_height(60.0).show(ui, |ui| {
                        content(ui);
                        size = ui.min_rect().size();
                    });
                });
            });
        }
        size
    }

    #[test]
    fn long_content_never_widens_or_stretches_its_column() {
        let word = "çokuzunbirkelime".repeat(60);
        let many = format!("{word}\n").repeat(200);
        // Kutular denemenin sonuna kadar yaşayan metne bakar.
        let many: &'static str = many.leak();
        let checks: [(&str, Check); 5] = [
            (
                "yazı",
                Box::new(move |ui| prose(ui, 1, RichText::new(many), 8)),
            ),
            (
                "canlı",
                Box::new(move |ui| live(ui, 1, RichText::new(many), 8)),
            ),
            ("kod", Box::new(move |ui| code(ui, 1, many, 8))),
            ("fark", Box::new(move |ui| diff(ui, 1, "", many))),
            (
                "başlık",
                Box::new(move |ui| fold(ui, 1, &[(many, Color32::WHITE)], 13.0, |_| {})),
            ),
        ];
        for (name, check) in checks {
            let size = draw(check);
            assert!(size.x <= 301.0, "{name} genişledi: {size:?}");
            assert!(size.y <= 480.0, "{name} uzadı: {size:?}");
            let least = if name == "başlık" { 10.0 } else { 120.0 };
            assert!(size.y >= least, "{name} kısa kaldı: {size:?}");
        }
        // Kısa metin boş yer kaplamaz.
        let short = draw(|ui| prose(ui, 1, RichText::new("kısa"), 20));
        assert!(short.y < 40.0, "{short:?}");
    }
}
