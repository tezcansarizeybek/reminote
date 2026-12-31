//! A window that covers one screen with a still picture of it: for picking a colour and cutting a part out.
use crate::common::{Result, Screen, capture, pointer};
use eframe::egui::{self, Pos2, Rect, TextureHandle, TextureOptions, ViewportBuilder};

pub struct Overlay {
    pub screen: Screen,
    texture: Option<TextureHandle>,
    /// Frames in which the window is still put in its place.
    settling: u8,
}
impl Overlay {
    /// Takes the picture of the screen the pointer is on; call it before the window is made.
    pub fn new() -> Result<Self> {
        Ok(Self {
            screen: capture(pointer())?,
            texture: None,
            settling: 12,
        })
    }
    pub fn window(&self) -> ViewportBuilder {
        let s = self.screen.scale;
        let (w, h) = self.screen.picture.dimensions();
        ViewportBuilder::default()
            .with_title("Reminote")
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            .with_position([self.screen.x as f32 / s, self.screen.y as f32 / s])
            .with_inner_size([w as f32 / s, h as f32 / s])
    }
    /// Call it first in every frame: keeps the window over the screen and draws the picture.
    /// Returns where the picture is, in points.
    pub fn draw(&mut self, ctx: &egui::Context, painter: &egui::Painter) -> Rect {
        let (w, h) = self.screen.picture.dimensions();
        if self.settling > 0 {
            self.settling -= 1;
            ctx.request_repaint();
            #[cfg(windows)]
            if let Some(window) = crate::common::own_window() {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    HWND_TOPMOST, SetForegroundWindow, SetWindowPos,
                };
                unsafe {
                    // In pixels: screens with different scales would confuse the points.
                    SetWindowPos(
                        window,
                        HWND_TOPMOST,
                        self.screen.x,
                        self.screen.y,
                        w as i32,
                        h as i32,
                        0,
                    );
                    if self.settling == 9 {
                        SetForegroundWindow(window);
                    }
                }
            }
        }
        let picture = &self.screen.picture;
        let texture = self.texture.get_or_insert_with(|| {
            ctx.load_texture(
                "screen",
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], picture),
                TextureOptions::NEAREST,
            )
        });
        let ppp = ctx.pixels_per_point();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(w as f32 / ppp, h as f32 / ppp));
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
        rect
    }
    pub fn texture(&self) -> Option<egui::TextureId> {
        self.texture.as_ref().map(|t| t.id())
    }
    /// The pixel of the picture under a point of the window.
    pub fn pixel(&self, ctx: &egui::Context, at: Pos2) -> (u32, u32) {
        let (w, h) = self.screen.picture.dimensions();
        let ppp = ctx.pixels_per_point();
        (
            ((at.x * ppp).max(0.) as u32).min(w - 1),
            ((at.y * ppp).max(0.) as u32).min(h - 1),
        )
    }
}
