use super::*;
const DARK: Color32 = Color32::from_rgb(21, 31, 45);
const AQUA: Color32 = Color32::from_rgb(53, 214, 181);
const WHITE: Color32 = Color32::WHITE;
pub(super) fn tag(p: &Painter, screen: Rect, at: Pos2, s: &str) {
    let g = p.layout_no_wrap(s.into(), FontId::proportional(14.), WHITE);
    let size = g.size() + vec2(22., 12.);
    let r = Rect::from_min_size(
        (at - size / 2.).clamp(screen.min, (screen.max - size).max(screen.min)),
        size,
    );
    p.rect_filled(r, 8, DARK);
    p.galley(r.min + vec2(11., 6.), g, WHITE);
}
fn icon(ui: &mut Ui, t: Tool, current: Tool, name: &str) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(31.), Sense::click());
    let p = ui.painter();
    let c = r.center();
    let active = t == current;
    if active || response.hovered() {
        p.rect_filled(
            r,
            7,
            if active {
                AQUA
            } else {
                Color32::from_white_alpha(40)
            },
        );
    }
    let ink = if active { DARK } else { WHITE };
    let s = Stroke::new(1.7_f32, ink);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            s,
        ));
    };
    let b = Rect::from_center_size(c, vec2(18., 14.));
    match t {
        Select => line(&[(-7., -9.), (8., 0.), (1., 2.), (-3., 9.), (-7., -9.)]),
        Arrow | Line => {
            line(&[(-8., 8.), (8., -8.)]);
            if t == Arrow {
                line(&[(0., -8.), (8., -8.), (8., 0.)]);
            }
        }
        Rectangle => {
            p.rect_stroke(b, 2, s, StrokeKind::Inside);
        }
        Oval => {
            p.add(Shape::ellipse_stroke(c, b.size() / 2., s));
        }
        Pen => line(&[
            (-8., 8.),
            (-7., 3.),
            (5., -9.),
            (9., -5.),
            (-3., 7.),
            (-8., 8.),
        ]),
        Highlight => {
            line(&[(-7., 3.), (3., -8.), (9., -2.), (-2., 7.), (-7., 3.)]);
            p.line_segment(
                [c + vec2(-10., 9.), c + vec2(4., 9.)],
                Stroke::new(3_f32, Color32::YELLOW),
            );
        }
        Text => {
            line(&[(-7., -4.), (-7., -8.), (7., -8.), (7., -4.)]);
            line(&[(0., -8.), (0., 8.)]);
            line(&[(-4., 8.), (4., 8.)]);
        }
        Step => {
            p.circle_stroke(c, 9., s);
            p.text(
                c,
                Align2::CENTER_CENTER,
                "1",
                FontId::proportional(13.),
                ink,
            );
        }
        Blur => {
            for i in 0..9 {
                p.rect_filled(
                    Rect::from_center_size(
                        c + vec2((i % 3 - 1) as f32, (i / 3 - 1) as f32) * 6.,
                        Vec2::splat(5.),
                    ),
                    1,
                    ink.gamma_multiply(if i % 2 == 0 { 1. } else { 0.45 }),
                );
            }
        }
    }
    response.on_hover_text(name).clicked()
}
impl Editor {
    pub(super) fn toolbar(&mut self, ctx: &Context, screen: Rect, pointer: Pos2) -> bool {
        if self.drag.is_some() {
            return false;
        }
        let editing = self.doc.crop.is_positive();
        let width: f32 = if editing {
            644.
        } else if common::turkish() {
            320.
        } else {
            390.
        };
        let size = vec2(
            width.min(screen.width() - 12.),
            if editing { 88. } else { 74. },
        );
        let size = ctx
            .data(|d| {
                d.get_temp::<Vec2>(Id::new(("toolbar-size", editing, screen.width().to_bits())))
            })
            .unwrap_or(size);
        let rect = if editing {
            place(screen, self.screen(self.doc.crop), size)
        } else {
            Rect::from_center_size(screen.center_top() + vec2(0., 48.), size)
        };
        let mut act = None;
        let popup = Popup::is_any_open(ctx);
        let response=Area::new(Id::new(("snip",editing))).fixed_pos(rect.min).movable(false).order(Order::Foreground).default_size(size).show(ctx,|ui|{
 ui.set_max_width(width.min(screen.width()-12.));
 Frame::new().fill(DARK).corner_radius(12).inner_margin(8).stroke(Stroke::new(1_f32,Color32::from_white_alpha(65))).show(ui,|ui|{
 ui.set_max_width(width.min(screen.width()-12.)-18.);
 ui.spacing_mut().item_spacing=vec2(4.,5.);
 ui.spacing_mut().button_padding=vec2(8.,6.);
 ui.visuals_mut().override_text_color=Some(WHITE);
 ui.visuals_mut().widgets.inactive.weak_bg_fill=Color32::from_rgb(46,60,79);
 ui.visuals_mut().widgets.hovered.weak_bg_fill=common::BRAND;
 ui.horizontal_wrapped(|ui|{
 if editing{
 for (t,name) in [(Select,tr("Seç / taşı","Select / move")),(Arrow,tr("Ok","Arrow")),(Line,tr("Çizgi","Line")),(Rectangle,tr("Dikdörtgen","Rectangle")),(Oval,tr("Elips","Ellipse")),(Pen,tr("Kalem","Pen")),(Highlight,tr("Vurgula","Highlighter")),(Text,tr("Metin","Text")),(Step,tr("Adım","Step")),(Blur,tr("Pikselleştir","Pixelate"))]{
 if icon(ui,t,self.tool,name){self.finish();self.tool=t;if t==Highlight{self.color=Color32::from_rgb(255,233,81);}}
 }
 ui.separator();
 for color in [Color32::from_rgb(236,68,77),Color32::from_rgb(255,233,81),AQUA,Color32::from_rgb(80,154,255),WHITE,Color32::BLACK]{
 let (r,response)=ui.allocate_exact_size(Vec2::splat(18.),Sense::click());
 ui.painter().circle_filled(r.center(),7.,color);
 if self.color==color{ui.painter().circle_stroke(r.center(),9.,Stroke::new(1_f32,WHITE));}
 if response.clicked(){self.color=color;}
 }
 let mut rgb=[self.color.r(),self.color.g(),self.color.b()];
 if ui.color_edit_button_srgb(&mut rgb).on_hover_text(tr("Özel renk","Custom colour")).changed(){self.color=Color32::from_rgb(rgb[0],rgb[1],rgb[2]);}
 ui.separator();
 for w in [2.,4.,8.]{
 let (r,response)=ui.allocate_exact_size(Vec2::splat(20.),Sense::click());
 ui.painter().circle_filled(r.center(),w*0.65+1.,WHITE);
 if self.width==w{ui.painter().circle_stroke(r.center(),9.,Stroke::new(1_f32,AQUA));}
 if response.clicked(){self.width=w;}
 }
 }else{ui.label(tr("Alan çiz  /  Pencereye tıkla  /  Enter tüm ekran  /  Esc çık","Drag an area  /  Click a window  /  Enter full screen  /  Esc exit"));}
 });
 ui.horizontal_wrapped(|ui|{
 if editing{
 for (action,title) in [(Action::Undo,tr("Geri al","Undo")),(Action::Redo,tr("Yinele","Redo")),(Action::Delete,tr("Sil","Delete")),(Action::Pin,tr("Sabitle","Pin")),(Action::Edit,tr("Düzenle","Edit")),(Action::Ocr,tr("Metni oku","Read text"))]{
 if ui.button(title).clicked(){act=Some(action);}
 }
 ui.separator();
 }
 if !editing{ui.add_space((size.x-209.).max(0.)/2.);}ui.label(tr("Gecikme","Delay"));
 for n in [3,5,10]{if ui.button(format!("{n} {}",tr("sn","s"))).clicked(){act=Some(Action::Delay(n));}}
 if editing{
 ui.separator();
 if ui.button(tr("Kaydet","Save")).clicked(){act=Some(Action::Save);}
 if ui.add(Button::new(RichText::new(tr("Kopyala","Copy")).color(DARK).strong()).fill(AQUA)).clicked(){act=Some(Action::Copy);}
 }
 });
 });
 });
        ctx.data_mut(|d| {
            d.insert_temp(
                Id::new(("toolbar-size", editing, screen.width().to_bits())),
                response.response.rect.size(),
            )
        });
        if let Some(a) = act {
            self.action(ctx, a);
        }
        popup || Popup::is_any_open(ctx) || response.response.rect.contains(pointer)
    }

    pub(super) fn guides(
        &self,
        p: &Painter,
        r: Rect,
        q: Pos2,
        capture: bool,
        blocked: bool,
        id: TextureId,
    ) {
        let ctx = p.ctx();
        let screen = ctx.screen_rect();
        p.rect_stroke(r, 0, Stroke::new(1.5_f32, AQUA), StrokeKind::Inside);
        let size = r.size() * self.scale;
        tag(
            p,
            screen,
            r.left_top() + vec2(61., -21.),
            &format!("{:.0} × {:.0} px", size.x, size.y),
        );
        if !capture {
            if let Some(i) = self.selected {
                let m = &self.doc.marks[i];
                let rect = self.screen(m.bounds());
                if self.typing {
                    let w = p
                        .layout_no_wrap(
                            m.text.clone(),
                            FontId::proportional(m.font() / self.scale.x),
                            WHITE,
                        )
                        .size()
                        .x;
                    let a = (m.a.to_vec2() / self.scale).to_pos2() + vec2(w, 0.);
                    p.line_segment(
                        [a, a + vec2(0., rect.height())],
                        Stroke::new(2_f32, m.color),
                    );
                } else if self.drag.is_none() {
                    p.rect_stroke(
                        rect.expand(3.),
                        3,
                        Stroke::new(1_f32, AQUA),
                        StrokeKind::Outside,
                    );
                }
            }
            if !blocked {
                ctx.set_cursor_icon(if self.tool == Select {
                    CursorIcon::Move
                } else {
                    CursorIcon::Crosshair
                });
            }
            for (i, h) in handles(r).iter().enumerate() {
                p.circle_filled(*h, 5., DARK);
                p.circle_filled(*h, 3.5, WHITE);
                if !blocked && h.distance(q) < 7. {
                    ctx.set_cursor_icon(
                        [
                            CursorIcon::ResizeNwSe,
                            CursorIcon::ResizeVertical,
                            CursorIcon::ResizeNeSw,
                            CursorIcon::ResizeHorizontal,
                        ][i % 4],
                    );
                }
            }
            return;
        }
        if blocked {
            return;
        }
        ctx.set_cursor_icon(CursorIcon::None);
        for pair in [
            [pos2(q.x, 0.), pos2(q.x, screen.bottom())],
            [pos2(0., q.y), pos2(screen.right(), q.y)],
        ] {
            p.line_segment(pair, Stroke::new(2_f32, Color32::from_black_alpha(110)));
            p.line_segment(pair, Stroke::new(1_f32, WHITE));
        }
        let img = self.source.img();
        let dims = bounds(img).size();
        let xy = (q.to_vec2() * self.scale)
            .floor()
            .clamp(Vec2::ZERO, dims - Vec2::splat(1.));
        let [red, green, blue, _] = img[(xy.x as u32, xy.y as u32)].0;
        let offset = vec2(
            if q.x + 182. > screen.right() {
                -98.
            } else {
                98.
            },
            if q.y + 193. > screen.bottom() {
                -102.
            } else {
                102.
            },
        );
        let card = Rect::from_center_size(q + offset, vec2(154., 168.));
        p.rect_filled(card, 12, DARK);
        let view = Rect::from_center_size(card.center() - vec2(0., 20.), Vec2::splat(110.));
        let uv = Rect::from_center_size(
            ((xy + Vec2::splat(0.5)) / dims).to_pos2(),
            Vec2::splat(11.) / dims,
        );
        p.image(id, view, uv, WHITE);
        for i in 1..11 {
            let a = view.left() + i as f32 * 10.;
            let b = view.top() + i as f32 * 10.;
            let grid = Stroke::new(1_f32, Color32::from_black_alpha(40));
            p.line_segment([pos2(a, view.top()), pos2(a, view.bottom())], grid);
            p.line_segment([pos2(view.left(), b), pos2(view.right(), b)], grid);
        }
        let sample = Rect::from_center_size(view.center(), Vec2::splat(10.));
        p.rect_stroke(sample, 0, Stroke::new(3_f32, DARK), StrokeKind::Outside);
        p.rect_stroke(sample, 0, Stroke::new(1_f32, WHITE), StrokeKind::Outside);
        p.circle_filled(
            card.left_bottom() + vec2(27., -31.),
            7.,
            Color32::from_rgb(red, green, blue),
        );
        p.text(
            card.center_bottom() - vec2(-6., 31.),
            Align2::CENTER_CENTER,
            format!("#{red:02X}{green:02X}{blue:02X}"),
            FontId::monospace(15.),
            WHITE,
        );
        p.text(
            card.center_bottom() - vec2(0., 13.),
            Align2::CENTER_CENTER,
            format!("{:.0}, {:.0}", xy.x, xy.y),
            FontId::monospace(12.),
            AQUA,
        );
    }
}
