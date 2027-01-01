//! The clips and what lies over them, along the time.
use super::*;

/// What the mouse holds.
#[derive(Clone, Copy, PartialEq)]
pub enum Grip {
    Move,
    Begin,
    End,
}
pub struct Hold {
    pick: Pick,
    grip: Grip,
    /// Seconds the mouse has gone.
    gone: f64,
    clip: Option<Clip>,
    item: Option<Item>,
}
const MAIN: f32 = 58.;
const ROW: f32 = 30.;
const RULER: f32 = 22.;

/// A row for every item: texts above, then pictures, then sounds, and nothing covers anything.
fn rows(items: &[Item]) -> (Vec<usize>, usize) {
    let mut rows = vec![0; items.len()];
    let mut used = 0;
    for kind in 0..3 {
        let mut ends: Vec<f64> = vec![];
        let mut own: Vec<usize> = (0..items.len())
            .filter(|i| {
                kind == match items[*i].kind {
                    Kind::Text(_) => 0,
                    Kind::Sound => 2,
                    _ => 1,
                }
            })
            .collect();
        own.sort_by(|a, b| items[*a].at.total_cmp(&items[*b].at));
        for i in own {
            let row = ends
                .iter()
                .position(|e| *e <= items[i].at + 1e-6)
                .unwrap_or(ends.len());
            if row == ends.len() {
                ends.push(0.);
            }
            ends[row] = items[i].end();
            rows[i] = used + row;
        }
        used += ends.len();
    }
    (rows, used)
}
/// The place among the other clips where one dropped with its middle at `t` belongs.
fn place(p: &Project, held: usize, t: f64) -> usize {
    p.starts()
        .iter()
        .zip(&p.clips)
        .enumerate()
        .filter(|(i, _)| *i != held)
        .filter(|(_, (start, c))| *start + c.length() / 2. < t)
        .count()
}
impl Editor {
    pub(super) fn timeline(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui
                .button(tr("✂ Böl", "✂ Split"))
                .on_hover_text("S")
                .clicked()
            {
                self.split();
            }
            if ui
                .add_enabled(self.pick.is_some(), Button::new("🗑"))
                .on_hover_text("Delete")
                .clicked()
            {
                self.delete();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(tr("Sığdır", "Fit")).clicked() {
                    self.zoom = ((ui.ctx().screen_rect().width() - 60.)
                        / self.p.length().max(1.) as f32)
                        .clamp(2., 400.);
                }
                ui.spacing_mut().slider_width = 130.;
                ui.add(
                    Slider::new(&mut self.zoom, 2.0..=400.)
                        .logarithmic(true)
                        .show_value(false),
                );
                ui.weak("🔍");
            });
        });
        // Ctrl and the wheel change the scale.
        let pinch = ui.input(|i| i.zoom_delta());
        if pinch != 1. && ui.rect_contains_pointer(ui.max_rect()) {
            self.zoom = (self.zoom * pinch).clamp(2., 400.);
        }
        let (rows, count) = rows(&self.p.items);
        let zoom = self.zoom;
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let wide = (self.p.length() as f32 * zoom + 300.).max(ui.available_width());
            let high = (RULER + MAIN + 12. + count as f32 * (ROW + 4.)).max(ui.available_height());
            let (all, ground) = ui.allocate_exact_size(vec2(wide, high), Sense::click());
            let p = ui.painter().clone();
            let left = all.min.x + 6.;
            let x = |t: f64| left + t as f32 * zoom;
            if ground.clicked() {
                self.pick = None;
            }
            self.ruler(ui, &p, all, left);
            let main = Rect::from_min_size(pos2(left, all.min.y + RULER + 4.), vec2(wide, MAIN));
            p.rect_filled(main, 6., Color32::from_gray(30));
            self.clips(ui, &p, main, left);
            for (i, row) in rows.iter().enumerate() {
                let top = main.max.y + 8. + *row as f32 * (ROW + 4.);
                let item = &self.p.items[i];
                let r = Rect::from_min_max(pos2(x(item.at), top), pos2(x(item.end()), top + ROW));
                self.item(ui, &p, i, r);
            }
            self.drag(ui);
            // The line at the current moment.
            let at = x(self.head);
            p.vline(at, all.y_range(), Stroke::new(1.5_f32, Color32::WHITE));
            p.add(Shape::convex_polygon(
                vec![
                    pos2(at - 6., all.min.y),
                    pos2(at + 6., all.min.y),
                    pos2(at, all.min.y + 10.),
                ],
                Color32::WHITE,
                Stroke::NONE,
            ));
            if self.playing {
                ui.scroll_to_rect(
                    Rect::from_center_size(pos2(at, ui.clip_rect().center().y), vec2(80., 1.)),
                    None,
                );
            }
        });
    }
    fn ruler(&mut self, ui: &mut Ui, p: &Painter, all: Rect, left: f32) {
        let r = Rect::from_min_size(all.min, vec2(all.width(), RULER));
        let step = [
            0.1, 0.2, 0.5, 1., 2., 5., 10., 15., 30., 60., 120., 300., 600.,
        ]
        .into_iter()
        .find(|s| *s as f32 * self.zoom > 62.)
        .unwrap_or(1800.);
        let seen = ui.clip_rect();
        let first = (((seen.min.x - left) / self.zoom).max(0.) as f64 / step) as u64;
        for n in first.. {
            let t = n as f64 * step;
            let x = left + t as f32 * self.zoom;
            if x > seen.max.x {
                break;
            }
            p.vline(
                x,
                r.max.y - 6.0..=r.max.y,
                Stroke::new(1_f32, Color32::from_gray(110)),
            );
            let name = if step < 1. {
                format!("{t:.1}")
            } else {
                clock(t)
            };
            p.text(
                pos2(x + 4., r.min.y + 2.),
                Align2::LEFT_TOP,
                name,
                FontId::proportional(10.5),
                Color32::from_gray(150),
            );
        }
        let res = ui.interact(r, ui.id().with("ruler"), Sense::click_and_drag());
        if let Some(at) = res.interact_pointer_pos() {
            self.playing = false;
            let to = ((at.x - left) / self.zoom) as f64;
            if (to - self.head).abs() > 0.01 {
                self.seek(to);
            }
        }
    }
    /// Lets a stretch be taken by its middle or by an edge.
    fn grab(&mut self, ui: &mut Ui, pick: Pick, r: Rect) -> Response {
        let res = ui.interact(
            r,
            ui.id().with(match pick {
                Pick::Clip(i) => ("clip", i),
                Pick::Item(i) => ("item", i),
            }),
            Sense::click_and_drag(),
        );
        let edge = (r.width() / 4.).min(8.);
        let grip = |x: f32| {
            if x < r.min.x + edge {
                Grip::Begin
            } else if x > r.max.x - edge {
                Grip::End
            } else {
                Grip::Move
            }
        };
        if let Some(at) = res.hover_pos()
            && grip(at.x) != Grip::Move
        {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if res.clicked() {
            self.pick = Some(pick);
        }
        if res.drag_started()
            && let Some(at) = ui.input(|i| i.pointer.press_origin())
        {
            self.pick = Some(pick);
            self.playing = false;
            self.hold = Some(Hold {
                pick,
                grip: grip(at.x),
                gone: 0.,
                clip: match pick {
                    Pick::Clip(i) => self.p.clips.get(i).cloned(),
                    _ => None,
                },
                item: match pick {
                    Pick::Item(i) => self.p.items.get(i).cloned(),
                    _ => None,
                },
            });
        }
        res
    }
    fn clips(&mut self, ui: &mut Ui, p: &Painter, main: Rect, left: f32) {
        let starts = self.p.starts();
        let zoom = self.zoom;
        for (i, start) in starts.iter().enumerate() {
            let c = self.p.clips[i].clone();
            let mut r = Rect::from_min_size(
                pos2(left + *start as f32 * zoom, main.min.y),
                vec2(c.length() as f32 * zoom, MAIN),
            );
            self.grab(ui, Pick::Clip(i), r);
            let held = self
                .hold
                .as_ref()
                .filter(|h| h.pick == Pick::Clip(i) && h.grip == Grip::Move)
                .map(|h| h.gone);
            let p = match held {
                Some(gone) => {
                    r = r.translate(vec2(gone as f32 * zoom, -6.));
                    &ui.ctx()
                        .layer_painter(LayerId::new(Order::Foreground, Id::new("held")))
                        .with_clip_rect(ui.clip_rect())
                }
                None => p,
            };
            let p = p.with_clip_rect(r.intersect(p.clip_rect()));
            p.rect_filled(r, 6., Color32::from_rgb(46, 54, 84));
            // Pictures along the clip
            let high = MAIN - 16.;
            let mut x = r.min.x;
            while x < r.max.x {
                let inside = ((x - r.min.x) / zoom) as f64 * c.speed + c.from;
                let second = if c.still { 0 } else { inside as u32 };
                let t = self.thumb(&c.path, second, c.still);
                let wide = t
                    .as_ref()
                    .map_or(high * 16. / 9., |t| high * t.aspect_ratio());
                if let Some(t) =
                    t.filter(|_| p.clip_rect().x_range().intersects(Rangef::new(x, x + wide)))
                {
                    p.image(
                        t.id(),
                        Rect::from_min_size(pos2(x, r.min.y + 16.), vec2(wide, high)),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::from_gray(210),
                    );
                }
                x += wide.max(8.);
            }
            if c.sound && c.volume > 0. {
                let low = r.with_min_y(r.max.y - 16.);
                self.wave(
                    &p,
                    &c.path,
                    low,
                    c.from,
                    c.speed,
                    c.volume,
                    Color32::from_rgba_unmultiplied(170, 190, 255, 190),
                );
            }
            let name = c.path.file_name().unwrap_or_default().to_string_lossy();
            let speed = if c.speed != 1. {
                format!("{:.2}× ", c.speed)
            } else {
                String::new()
            };
            p.text(
                r.min + vec2(7., 2.),
                Align2::LEFT_TOP,
                format!("{speed}{name}"),
                FontId::proportional(11.),
                Color32::WHITE,
            );
            let blend = self.p.blend(i);
            if blend > 0. && held.is_none() {
                let b = r.with_max_x(r.min.x + blend as f32 * zoom);
                p.rect_filled(b, 6., Color32::from_rgba_unmultiplied(112, 142, 255, 110));
                let c = Rect::from_center_size(b.center(), Vec2::splat(12.));
                for (from, to) in [(c.min, c.max), (c.right_top(), c.left_bottom())] {
                    p.line_segment([from, to], Stroke::new(2_f32, Color32::WHITE));
                }
            }
            let picked = self.pick == Some(Pick::Clip(i));
            let color = if picked {
                ACCENT
            } else {
                Color32::from_black_alpha(160)
            };
            p.rect_stroke(
                r,
                6.,
                Stroke::new(if picked { 2.5_f32 } else { 1. }, color),
                StrokeKind::Inside,
            );
        }
        // Where the held clip would go
        if let Some(h) = &self.hold
            && let (Pick::Clip(i), Grip::Move, Some(c)) = (h.pick, h.grip, &h.clip)
        {
            let to = place(&self.p, i, starts[i] + h.gone + c.length() / 2.);
            let others: Vec<usize> = (0..starts.len()).filter(|n| *n != i).collect();
            let t = match others.get(to) {
                Some(n) => starts[*n],
                None => others
                    .last()
                    .map_or(0., |n| starts[*n] + self.p.clips[*n].length()),
            };
            p.vline(
                left + t as f32 * zoom,
                main.y_range(),
                Stroke::new(3_f32, ACCENT),
            );
        }
    }
    fn item(&mut self, ui: &mut Ui, p: &Painter, i: usize, r: Rect) {
        self.grab(ui, Pick::Item(i), r);
        let item = self.p.items[i].clone();
        let p = p.with_clip_rect(r.intersect(p.clip_rect()));
        let (fill, name) = match &item.kind {
            Kind::Text(t) => (
                Color32::from_rgb(122, 84, 32),
                format!("🔤 {}", t.text.replace('\n', " ")),
            ),
            Kind::Sound => (
                Color32::from_rgb(30, 92, 74),
                format!(
                    "🎵 {}",
                    item.path.file_name().unwrap_or_default().to_string_lossy()
                ),
            ),
            _ => (
                Color32::from_rgb(104, 50, 110),
                format!(
                    "🖼 {}",
                    item.path.file_name().unwrap_or_default().to_string_lossy()
                ),
            ),
        };
        p.rect_filled(r, 5., fill);
        if item.kind == Kind::Sound {
            self.wave(
                &p,
                &item.path,
                r,
                item.from,
                1.,
                item.volume,
                Color32::from_rgba_unmultiplied(140, 240, 200, 130),
            );
        } else if !matches!(item.kind, Kind::Text(_)) {
            // Its shape is needed on the stage.
            let _ = self.thumb(&item.path, item.from as u32, item.kind == Kind::Picture);
        }
        p.text(
            r.left_center() + vec2(8., 0.),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.),
            Color32::WHITE,
        );
        if self.pick == Some(Pick::Item(i)) {
            p.rect_stroke(r, 5., Stroke::new(2.5_f32, ACCENT), StrokeKind::Inside);
        }
    }
    fn thumb(&mut self, path: &Path, second: u32, still: bool) -> Option<TextureHandle> {
        let key = (path.to_owned(), second);
        if let Some(t) = self.thumbs.get(&key) {
            return t.clone();
        }
        // The one before stands in until the worker has found it.
        let near = (second.saturating_sub(5)..second)
            .rev()
            .find_map(|s| self.thumbs.get(&(path.to_owned(), s)).cloned().flatten());
        let _ = self.wishes.send(Wish::Thumb(path.into(), second, still));
        self.thumbs.insert(key, None);
        near
    }
    #[allow(clippy::too_many_arguments)]
    fn wave(
        &mut self,
        p: &Painter,
        path: &Path,
        r: Rect,
        from: f64,
        speed: f64,
        volume: f64,
        color: Color32,
    ) {
        let Some(wave) = self.waves.get(path) else {
            self.waves.insert(path.into(), vec![]);
            let _ = self.wishes.send(Wish::Wave(path.into()));
            return;
        };
        let seen = r.intersect(p.clip_rect());
        let mut x = seen.min.x;
        while x < seen.max.x {
            let at = |x: f32| ((((x - r.min.x) / self.zoom) as f64 * speed + from) * 20.) as usize;
            let (a, b) = (at(x), at(x + 2.).max(at(x) + 1));
            let loud = wave
                .get(a..b.min(wave.len()))
                .and_then(|w| w.iter().max())
                .copied()
                .unwrap_or(0) as f32
                / 128.
                * volume as f32;
            let high = (loud.min(1.) * r.height()).max(1.);
            p.vline(x, r.max.y - high..=r.max.y, Stroke::new(1.5_f32, color));
            x += 2.;
        }
    }
    /// Applies what the mouse has done since it took hold, always from the state it began with.
    fn drag(&mut self, ui: &Ui) {
        let Some(h) = &mut self.hold else { return };
        let (by, down) = ui.input(|i| (i.pointer.delta().x, i.pointer.any_down()));
        h.gone += (by / self.zoom) as f64;
        let gone = h.gone;
        let near = 8. / self.zoom as f64;
        match (h.pick, h.grip) {
            (Pick::Clip(i), grip) if i < self.p.clips.len() => {
                let Some(was) = h.clip.clone() else { return };
                let c = &mut self.p.clips[i];
                match grip {
                    Grip::Begin if !was.still => {
                        c.from = (was.from + gone * was.speed).clamp(0., was.to - 0.1 * was.speed)
                    }
                    // A picture begins at nothing, so that it becomes shorter at the end.
                    Grip::Begin => c.to = (was.to - gone).max(0.2),
                    Grip::End => {
                        let most = if was.still { 600. } else { was.full };
                        c.to = (was.to + gone * was.speed).clamp(was.from + 0.1 * was.speed, most);
                    }
                    Grip::Move if !down => {
                        let at = self.p.starts()[i] + gone + was.length() / 2.;
                        let to = place(&self.p, i, at);
                        if gone.abs() > near && to != i {
                            let c = self.p.clips.remove(i);
                            self.p.clips.insert(to, c);
                            self.pick = Some(Pick::Clip(to));
                        }
                    }
                    Grip::Move => {}
                }
            }
            (Pick::Item(i), grip) if i < self.p.items.len() => {
                let Some(was) = h.item.clone() else { return };
                // It sticks to the line, to the clips and to the others.
                let mut marks = vec![0., self.head];
                for (s, c) in self.p.starts().iter().zip(&self.p.clips) {
                    marks.extend([*s, s + c.length()]);
                }
                for (n, o) in self.p.items.iter().enumerate() {
                    if n != i {
                        marks.extend([o.at, o.end()]);
                    }
                }
                let stick = |t: f64| {
                    marks
                        .iter()
                        .copied()
                        .filter(|m| (m - t).abs() < near)
                        .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
                };
                let item = &mut self.p.items[i];
                match grip {
                    Grip::Move => {
                        let at = was.at + gone;
                        item.at = stick(at)
                            .or(stick(at + was.length).map(|e| e - was.length))
                            .unwrap_or(at)
                            .max(0.);
                    }
                    Grip::Begin => {
                        let least = if was.most().is_finite() {
                            (was.at - was.from).max(0.)
                        } else {
                            0.
                        };
                        let at = (was.at + gone).clamp(least, was.end() - 0.2);
                        item.at = stick(at)
                            .filter(|t| (least..was.end() - 0.2).contains(t))
                            .unwrap_or(at);
                        item.length = was.end() - item.at;
                        if was.most().is_finite() {
                            item.from = was.from + item.at - was.at;
                        }
                    }
                    Grip::End => {
                        let end = was.end() + gone;
                        item.length = (stick(end).unwrap_or(end) - was.at).clamp(0.2, was.most());
                    }
                }
            }
            _ => {}
        }
        if !down {
            self.hold = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn items_do_not_cover_each_other() {
        let items = [
            Item::new(Kind::Sound, 0., 5.),
            Item::new(Kind::Picture, 0., 2.),
            Item::new(Kind::Picture, 1., 2.),
            Item::new(Kind::Picture, 2., 2.),
        ];
        assert_eq!(rows(&items), (vec![2, 0, 1, 0], 3));
    }
    #[test]
    fn clips_change_places() {
        let clip = || Clip {
            to: 2.,
            ..Clip::default()
        };
        let p = Project {
            clips: vec![clip(), clip(), clip()],
            ..Project::default()
        };
        // The first, dropped behind the middle of the second and then behind all.
        assert_eq!(
            (place(&p, 0, 3.5), place(&p, 0, 9.), place(&p, 0, 1.)),
            (1, 2, 0)
        );
        assert_eq!(place(&p, 2, 0.5), 0);
    }
}
