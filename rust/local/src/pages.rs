//! The pages of a PDF as pictures, to be shown or read.
use hayro::{PixmapSettings, RenderCache, RenderSettings, hayro_syntax::Pdf, render};
use image::{DynamicImage, RgbaImage};

pub struct Document(Pdf);
impl Document {
    pub fn open(bytes: Vec<u8>) -> Option<Self> {
        Pdf::new(bytes).ok().map(Self)
    }
    pub fn count(&self) -> usize {
        self.0.pages().len()
    }
    /// A page `width` pixels wide, or narrower when it would become too high: a poster must not fill the memory.
    pub fn page(&self, n: usize, width: f32) -> Option<DynamicImage> {
        let page = self.0.pages().get(n)?;
        let (w, h) = page.render_dimensions();
        let scale = (width / w.max(1.)).min(4000. / h.max(1.));
        let size = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        };
        let drawn = render(
            page,
            &RenderCache::new(),
            &Default::default(),
            &RenderSettings::default(),
            &size,
        );
        let (w, h) = (drawn.width() as u32, drawn.height() as u32);
        // On white nothing is left to see through.
        let pixels = drawn
            .data()
            .iter()
            .flat_map(|p| [p.r, p.g, p.b, 255])
            .collect();
        RgbaImage::from_raw(w, h, pixels).map(DynamicImage::from)
    }
}
