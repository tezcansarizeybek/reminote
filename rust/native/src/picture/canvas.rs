//! The sheet on the screen and what the mouse does on it.
use super::{doc::Node, *};
use tiny_skia::Transform;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Move,
    Node,
    Pen,
    Pencil,
    Rect,
    Ellipse,
    Polygon,
    Star,
    Line,
    Arrow,
    Text,
    Eraser,
    Crop,
    Drop,
}
pub fn tools() -> [(Tool, &'static str, Key, &'static str); 14] {
    [
        (
            Tool::Move,
            "⬉",
            Key::V,
            tr("Seç ve taşı", "Select and move"),
        ),
        (Tool::Node, "💠", Key::A, tr("Düğümler", "Points")),
        (Tool::Pen, "✒", Key::P, tr("Kalem (eğri)", "Pen (curves)")),
        (
            Tool::Pencil,
            "✏",
            Key::B,
            tr("Serbest çizim", "Free drawing"),
        ),
        (Tool::Rect, "⬜", Key::R, tr("Dikdörtgen", "Rectangle")),
        (Tool::Ellipse, "⭕", Key::E, tr("Elips", "Ellipse")),
        (Tool::Polygon, "⬟", Key::G, tr("Çokgen", "Polygon")),
        (Tool::Star, "★", Key::S, tr("Yıldız", "Star")),
        (Tool::Line, "∕", Key::L, tr("Çizgi", "Line")),
        (Tool::Arrow, "↗", Key::W, tr("Ok", "Arrow")),
        (Tool::Text, "T", Key::T, tr("Yazı", "Text")),
        (Tool::Eraser, "🚫", Key::X, tr("Silgi", "Eraser")),
        (Tool::Crop, "⛶", Key::C, tr("Kırp", "Crop")),
        (Tool::Drop, "💧", Key::I, tr("Renk al", "Take a colour")),
    ]
}
/// What the mouse holds, with the layer as it was then.
pub enum Hold {
    Move(Box<Layer>, [f32; 2]),
    /// By a corner or a side, in parts of the box.
    Scale(Box<Layer>, [f32; 2]),
    Turn,
    /// A new shape from here.
    Shape([f32; 2]),
    /// The node, its handle before it or the one after it.
    Node(usize, usize),
    Handle,
    Draw(Vec<[f32; 2]>),
    Erase([f32; 2]),
    Crop([f32; 2]),
    Pan,
}
/// The layer after the corner `by` was pulled to `to`; the opposite corner stays where it is.
pub fn pulled(was: &Layer, by: [f32; 2], to: [f32; 2], even: bool) -> Layer {
    let q = was.inside(to);
    let mut size = was.size;
    for k in 0..2 {
        if by[k] == 1. {
            size[k] = q[k];
        } else if by[k] == 0. {
            size[k] = was.size[k] - q[k];
        }
        size[k] = size[k].max(1.);
    }
    if even && by.iter().all(|b| *b != 0.5) {
        let s = (size[0] / was.size[0]).max(size[1] / was.size[1]);
        size = was.size.map(|v| v * s);
    }
    let mut l = was.clone();
    if let Body::Text(t) = &mut l.body {
        t.size = (t.size * size[0] / was.size[0]).clamp(4., 2000.);
        l.measure();
    } else {
        l.size = size;
    }
    let far = by.map(|b| 1. - b);
    let fixed = was.outside([far[0] * was.size[0], far[1] * was.size[1]]);
    let now = l.outside([far[0] * l.size[0], far[1] * l.size[1]]);
    l.at = [l.at[0] + fixed[0] - now[0], l.at[1] + fixed[1] - now[1]];
    l
}
fn erase(image: &mut RgbaImage, at: [f32; 2], r: [f32; 2], restore: bool) {
    let (w, h) = image.dimensions();
    let range = |c: f32, r: f32, n: u32| {
        ((c - r).floor().max(0.) as u32).min(n)..((c + r).ceil().max(0.) as u32).min(n)
    };
    for y in range(at[1], r[1], h) {
        for x in range(at[0], r[0], w) {
            let d = ((x as f32 + 0.5 - at[0]) / r[0]).hypot((y as f32 + 0.5 - at[1]) / r[1]);
            // Soft in the last fifth
            let much = ((1. - d) / 0.2).clamp(0., 1.);
            let a = &mut image.get_pixel_mut(x, y)[3];
            *a = if restore {
                (*a).max((much * 255.) as u8)
            } else {
                (*a).min(((1. - much) * 255.) as u8)
            };
        }
    }
}
impl Editor {
    pub(super) fn canvas(&mut self, ui: &mut Ui) {
        let (r, res) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point();
        let room = r.size() * ppp;
        let sheet = vec2(self.doc.size[0] as f32, self.doc.size[1] as f32);
        if self.fit {
            self.zoom = ((room.x - 48.) / sheet.x)
                .min((room.y - 48.) / sheet.y)
                .clamp(0.01, 8.);
            self.pan = (room - sheet * self.zoom) / 2.;
            // Until the sheet is moved by hand, it stays in the middle.
        }
        // The wheel zooms at the pointer.
        if let Some(at) = res.hover_pos() {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let by = (wheel * 0.004).exp() * pinch;
            if by != 1. {
                let at = (at - r.min) * ppp;
                let zoom = (self.zoom * by).clamp(0.01, 64.);
                self.pan = at - (at - self.pan) * (zoom / self.zoom);
                self.zoom = zoom;
                self.fit = false;
            }
        }
        let (zoom, pan) = (self.zoom, self.pan);
        let to = |p: [f32; 2]| r.min + (pan + vec2(p[0], p[1]) * zoom) / ppp;
        let from = |p: Pos2| {
            let v = ((p - r.min) * ppp - pan) / zoom;
            [v.x, v.y]
        };
        self.mouse(ui, &res, &to, &from);
        self.paint(ui, r, room);
        self.marks(ui, r, &to, &from, res.hover_pos());
    }
    fn paint(&mut self, ui: &Ui, r: Rect, room: Vec2) {
        let size = [room.x.round() as u32, room.y.round() as u32];
        let same = self.drawn.as_ref().is_some_and(|(d, s, p, z)| {
            *s == size && *p == self.pan && *z == self.zoom && *d == self.doc
        });
        if !same {
            let view =
                Transform::from_scale(self.zoom, self.zoom).post_translate(self.pan.x, self.pan.y);
            self.map = self.doc.draw(size, view, &mut self.cache);
            if let Some(map) = &self.map {
                let image = ColorImage::from_rgba_premultiplied(
                    [map.width() as usize, map.height() as usize],
                    map.data(),
                );
                match &mut self.texture {
                    Some(t) => t.set(image, TextureOptions::NEAREST),
                    None => {
                        self.texture = Some(ui.ctx().load_texture(
                            "sheet",
                            image,
                            TextureOptions::NEAREST,
                        ))
                    }
                }
            }
            self.drawn = Some((self.doc.clone(), size, self.pan, self.zoom));
        }
        let p = ui.painter_at(r);
        let ppp = ui.ctx().pixels_per_point();
        let sheet = Rect::from_min_size(
            r.min + self.pan / ppp,
            vec2(self.doc.size[0] as f32, self.doc.size[1] as f32) * self.zoom / ppp,
        );
        if self.doc.back[3] < 255 {
            // What is transparent shows squares.
            let seen = sheet.intersect(r);
            p.rect_filled(seen, 0., Color32::from_gray(205));
            let mut mesh = Mesh::default();
            let step = 10.;
            for row in 0..(seen.height() / step).ceil().max(0.) as usize {
                for col in (row % 2..(seen.width() / step).ceil().max(0.) as usize).step_by(2) {
                    let at = seen.min + vec2(col as f32, row as f32) * step;
                    mesh.add_colored_rect(
                        Rect::from_min_size(at, Vec2::splat(step)).intersect(seen),
                        Color32::from_gray(160),
                    );
                }
            }
            p.add(mesh);
        }
        if let Some(t) = &self.texture {
            p.image(
                t.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
    }
    /// Handles around the chosen layer, guides, the path being drawn.
    fn marks(
        &self,
        ui: &Ui,
        r: Rect,
        to: &impl Fn([f32; 2]) -> Pos2,
        from: &impl Fn(Pos2) -> [f32; 2],
        mouse: Option<Pos2>,
    ) {
        let p = ui.painter_at(r);
        let line = Stroke::new(1.5_f32, ACCENT);
        let dot = |at: Pos2, size: f32| {
            p.rect(
                Rect::from_center_size(at, Vec2::splat(size)),
                2.,
                Color32::WHITE,
                line,
                StrokeKind::Middle,
            );
        };
        for (k, g) in self.guides.iter().enumerate() {
            if let Some(v) = g {
                let at = to([*v, *v]);
                let s = Stroke::new(1_f32, Color32::from_rgb(255, 80, 160));
                if k == 0 {
                    p.vline(at.x, r.y_range(), s)
                } else {
                    p.hline(r.x_range(), at.y, s)
                };
            }
        }
        if let Some(l) = self.pick.and_then(|i| self.doc.layers.get(i)) {
            let [w, h] = l.size;
            let corner = |x: f32, y: f32| to(l.outside([x * w, y * h]));
            let ring = [
                corner(0., 0.),
                corner(1., 0.),
                corner(1., 1.),
                corner(0., 1.),
            ];
            match (&l.body, self.tool) {
                (
                    Body::Shape(Shape {
                        form: Form::Free { nodes, closed },
                        ..
                    }),
                    Tool::Node,
                ) => {
                    let last = if *closed {
                        nodes.len()
                    } else {
                        nodes.len() - 1
                    };
                    for i in 0..last {
                        let points = (0..=24)
                            .map(|n| doc::along(nodes, i, n as f32 / 24.))
                            .map(|q| corner(q[0], q[1]))
                            .collect();
                        p.line(points, line);
                    }
                    for (i, n) in nodes.iter().enumerate() {
                        let at = corner(n.at[0], n.at[1]);
                        for d in [n.before, n.after] {
                            if d != [0.; 2] {
                                let end = corner(n.at[0] + d[0], n.at[1] + d[1]);
                                p.line_segment(
                                    [at, end],
                                    Stroke::new(1_f32, Color32::from_gray(150)),
                                );
                                p.circle(end, 4., ACCENT, Stroke::new(1_f32, Color32::WHITE));
                            }
                        }
                        dot(at, if self.node == Some(i) { 11. } else { 8. });
                    }
                }
                (_, Tool::Move) => {
                    p.add(Shape2::closed_line(ring.to_vec(), line));
                    if !l.locked {
                        let top = corner(0.5, 0.);
                        let away = self.turner(l, to);
                        p.line_segment([top, away], line);
                        p.circle(away, 5., Color32::WHITE, line);
                        for [x, y] in grips(l) {
                            dot(corner(x, y), 9.);
                        }
                    }
                }
                _ => drop(p.add(Shape2::closed_line(
                    ring.to_vec(),
                    Stroke::new(1_f32, ACCENT.gamma_multiply(0.5)),
                ))),
            }
        }
        if let Some(c) = self.crop {
            let c = Rect::from_min_max(to([c.min.x, c.min.y]), to([c.max.x, c.max.y]));
            let shade = Color32::from_black_alpha(150);
            for dark in [
                Rect::from_min_max(r.min, pos2(r.max.x, c.min.y)),
                Rect::from_min_max(pos2(r.min.x, c.max.y), r.max),
                Rect::from_min_max(pos2(r.min.x, c.min.y), pos2(c.min.x, c.max.y)),
                Rect::from_min_max(pos2(c.max.x, c.min.y), pos2(r.max.x, c.max.y)),
            ] {
                p.rect_filled(dark, 0., shade);
            }
            p.rect_stroke(
                c,
                0.,
                Stroke::new(1.5_f32, Color32::WHITE),
                StrokeKind::Outside,
            );
        }
        if let Some(Hold::Draw(points)) = &self.hold {
            p.line(points.iter().map(|q| to(*q)).collect(), line);
        }
        if !self.path.is_empty() {
            let mut nodes = self.path.clone();
            if let (Some(at), false) = (mouse, matches!(self.hold, Some(Hold::Handle))) {
                nodes.push(Node::corner(from(at)));
            }
            for i in 0..nodes.len() - 1 {
                p.line(
                    (0..=24)
                        .map(|n| to(doc::along(&nodes, i, n as f32 / 24.)))
                        .collect(),
                    line,
                );
            }
            for n in &self.path {
                let at = to(n.at);
                if n.after != [0.; 2] {
                    let end = |d: [f32; 2]| to([n.at[0] + d[0], n.at[1] + d[1]]);
                    p.line_segment(
                        [end(n.before), end(n.after)],
                        Stroke::new(1_f32, Color32::from_gray(150)),
                    );
                }
                dot(at, 8.);
            }
        }
        if let (Tool::Eraser, Some(at)) = (self.tool, mouse) {
            let size = self.brush / 2. * self.zoom / ui.ctx().pixels_per_point();
            p.circle_stroke(at, size, Stroke::new(1.5_f32, Color32::WHITE));
            p.circle_stroke(at, size + 1.5, Stroke::new(1_f32, Color32::BLACK));
        }
    }
    /// Where the handle for turning is: outside of the box, always equally far on the screen.
    fn turner(&self, l: &Layer, to: &impl Fn([f32; 2]) -> Pos2) -> Pos2 {
        let (top, middle) = (to(l.outside([l.size[0] / 2., 0.])), to(l.at));
        let out = (top - middle).normalized();
        top + if out == Vec2::ZERO {
            vec2(0., -26.)
        } else {
            out * 26.
        }
    }
    fn mouse(
        &mut self,
        ui: &Ui,
        res: &Response,
        to: &impl Fn([f32; 2]) -> Pos2,
        from: &impl Fn(Pos2) -> [f32; 2],
    ) {
        let (shift, space, origin) = ui.input(|i| {
            (
                i.modifiers.shift,
                i.key_down(Key::Space),
                i.pointer.press_origin(),
            )
        });
        if space || self.hold.as_ref().is_some_and(|h| matches!(h, Hold::Pan)) {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        } else if res.hovered() && !matches!(self.tool, Tool::Move | Tool::Node) {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if res.drag_started()
            && let Some(at) = origin
        {
            let middle = ui.input(|i| i.pointer.button_down(PointerButton::Middle));
            self.hold = if middle || space {
                Some(Hold::Pan)
            } else {
                self.take(at, to, from)
            };
        }
        if let Some(at) = res.interact_pointer_pos().filter(|_| res.dragged()) {
            self.pull(ui, at, from, shift);
        }
        if res.drag_stopped() {
            self.let_go();
        }
        if res.clicked()
            && let Some(at) = res.interact_pointer_pos()
        {
            self.click(at, to, from);
        }
        if res.double_clicked()
            && let Some(at) = res.interact_pointer_pos()
        {
            self.double_click(at, to, from);
        }
    }
    /// The node or handle under the mouse.
    fn node_at(&self, at: Pos2, to: &impl Fn([f32; 2]) -> Pos2) -> Option<(usize, usize)> {
        let l = self.doc.layers.get(self.pick?)?;
        let Body::Shape(Shape {
            form: Form::Free { nodes, .. },
            ..
        }) = &l.body
        else {
            return None;
        };
        let near =
            |q: [f32; 2]| to(l.outside([q[0] * l.size[0], q[1] * l.size[1]])).distance(at) < 9.;
        let handle = nodes.iter().enumerate().find_map(|(i, n)| {
            let part = [n.before, n.after]
                .iter()
                .position(|d| *d != [0.; 2] && near([n.at[0] + d[0], n.at[1] + d[1]]))?;
            Some((i, part + 1))
        });
        nodes
            .iter()
            .position(|n| near(n.at))
            .map(|i| (i, 0))
            .or(handle)
    }
    fn layer_at(&self, at: [f32; 2]) -> Option<usize> {
        let slack = 5. / self.zoom;
        self.doc
            .layers
            .iter()
            .rposition(|l| l.visible && !l.locked && l.hit(at, slack))
    }
    fn take(
        &mut self,
        at: Pos2,
        to: &impl Fn([f32; 2]) -> Pos2,
        from: &impl Fn(Pos2) -> [f32; 2],
    ) -> Option<Hold> {
        let q = from(at);
        match self.tool {
            Tool::Move => {
                if let Some(l) = self.pick.map(|i| &self.doc.layers[i]).filter(|l| !l.locked) {
                    if self.turner(l, to).distance(at) < 10. {
                        return Some(Hold::Turn);
                    }
                    let grip = grips(l).into_iter().find(|g| {
                        to(l.outside([g[0] * l.size[0], g[1] * l.size[1]])).distance(at) < 9.
                    });
                    if let Some(g) = grip {
                        return Some(Hold::Scale(l.clone().into(), g));
                    }
                }
                // The chosen one goes first, even below others.
                let own = self
                    .pick
                    .filter(|i| !self.doc.layers[*i].locked && self.doc.layers[*i].hit(q, 0.));
                self.pick = own.or_else(|| self.layer_at(q));
                Some(match self.pick {
                    Some(i) => Hold::Move(self.doc.layers[i].clone().into(), q),
                    None => Hold::Pan,
                })
            }
            Tool::Node => match self.node_at(at, to) {
                Some((i, part)) => {
                    self.node = Some(i);
                    Some(Hold::Node(i, part))
                }
                None => Some(Hold::Pan),
            },
            Tool::Pen => {
                self.pen(at, to, q);
                (!self.path.is_empty()).then_some(Hold::Handle)
            }
            Tool::Pencil => Some(Hold::Draw(vec![q])),
            Tool::Eraser => {
                self.rub(q, q);
                Some(Hold::Erase(q))
            }
            Tool::Crop => Some(Hold::Crop(q)),
            Tool::Text | Tool::Drop => None,
            _ => {
                let (form, name) = match self.tool {
                    Tool::Rect => (Form::Rect { round: 0. }, tr("Dikdörtgen", "Rectangle")),
                    Tool::Polygon => (Form::Polygon { sides: 6 }, tr("Çokgen", "Polygon")),
                    Tool::Star => (
                        Form::Star {
                            points: 5,
                            inner: 0.45,
                        },
                        tr("Yıldız", "Star"),
                    ),
                    Tool::Line => (Form::Line, tr("Çizgi", "Line")),
                    Tool::Arrow => (Form::Arrow, tr("Ok", "Arrow")),
                    _ => (Form::Ellipse, tr("Elips", "Ellipse")),
                };
                let mut s = Shape {
                    form,
                    ..self.style.clone()
                };
                if matches!(s.form, Form::Line | Form::Arrow) && s.width == 0. {
                    s.width = self.line_width();
                }
                self.add(Layer::new(name, q, [1., 1.], Body::Shape(s)));
                Some(Hold::Shape(q))
            }
        }
    }
    /// A line that can be seen on a sheet of this size.
    fn line_width(&self) -> f32 {
        (self.doc.size[0].max(self.doc.size[1]) as f32 / 250.)
            .max(2.)
            .round()
    }
    fn pull(&mut self, ui: &Ui, at: Pos2, from: &impl Fn(Pos2) -> [f32; 2], shift: bool) {
        let q = from(at);
        let Some(mut hold) = self.hold.take() else {
            return;
        };
        let sheet = self.doc.size.map(|n| n as f32);
        let near = 7. / self.zoom;
        let layer = self.pick.and_then(|i| self.doc.layers.get_mut(i));
        match (&mut hold, layer) {
            (Hold::Pan, _) => {
                self.pan += ui.input(|i| i.pointer.delta()) * ui.ctx().pixels_per_point();
                self.fit = false;
            }
            (Hold::Move(was, start), Some(l)) => {
                self.guides = [None; 2];
                // The box as it stands on the sheet
                let ring = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]]
                    .map(|c: [f32; 2]| was.outside([c[0] * was.size[0], c[1] * was.size[1]]));
                for k in 0..2 {
                    let half = ring
                        .iter()
                        .map(|c| (c[k] - was.at[k]).abs())
                        .fold(0., f32::max);
                    let mut v = was.at[k] + q[k] - start[k];
                    let snap = [0., sheet[k] / 2., sheet[k]]
                        .into_iter()
                        .flat_map(|g| [-half, 0., half].map(|h| (g, g - h)))
                        .min_by(|a, b| (a.1 - v).abs().total_cmp(&(b.1 - v).abs()));
                    if let Some((g, to)) = snap.filter(|s| (s.1 - v).abs() < near && !shift) {
                        v = to;
                        self.guides[k] = Some(g);
                    }
                    l.at[k] = v;
                }
            }
            (Hold::Scale(was, by), Some(l)) => {
                let even = matches!(was.body, Body::Text(_))
                    || matches!(was.body, Body::Image { .. }) != shift;
                *l = pulled(was, *by, q, even);
            }
            (Hold::Turn, Some(l)) => {
                let a = (q[1] - l.at[1]).atan2(q[0] - l.at[0]).to_degrees() + 90.;
                let step = if shift { 15. } else { 1. };
                l.angle = ((a / step).round() * step).rem_euclid(360.);
                // Nearly straight is meant to be straight.
                if let Some(s) = [0., 90., 180., 270., 360.]
                    .into_iter()
                    .find(|s| (l.angle - s).abs() < 2.5)
                {
                    l.angle = s % 360.;
                }
            }
            (Hold::Shape(start), Some(l)) => {
                let mut d = [q[0] - start[0], q[1] - start[1]];
                if matches!(
                    l.body,
                    Body::Shape(Shape {
                        form: Form::Line | Form::Arrow,
                        ..
                    })
                ) {
                    let mut a = d[1].atan2(d[0]).to_degrees();
                    if shift {
                        a = (a / 15.).round() * 15.;
                    }
                    let long = d[0].hypot(d[1]).max(1.);
                    d = [a.to_radians().cos() * long, a.to_radians().sin() * long];
                    (l.size, l.angle) = ([long, 1.], a);
                } else {
                    if shift {
                        let most = d[0].abs().max(d[1].abs());
                        d = d.map(|v| most.copysign(v));
                    }
                    l.size = d.map(|v| v.abs().max(1.));
                }
                l.at = [start[0] + d[0] / 2., start[1] + d[1] / 2.];
            }
            (Hold::Node(i, part), Some(l)) => {
                let (p, size) = (l.inside(q), l.size);
                if let Body::Shape(Shape {
                    form: Form::Free { nodes, .. },
                    ..
                }) = &mut l.body
                    && let Some(n) = nodes.get_mut(*i)
                {
                    let p = [p[0] / size[0], p[1] / size[1]];
                    let d = [p[0] - n.at[0], p[1] - n.at[1]];
                    let free = ui.input(|i| i.modifiers.alt);
                    match part {
                        0 => n.at = p,
                        1 => {
                            n.before = d;
                            if !free {
                                n.after = d.map(|v| -v);
                            }
                        }
                        _ => {
                            n.after = d;
                            if !free {
                                n.before = d.map(|v| -v);
                            }
                        }
                    }
                }
            }
            (Hold::Handle, _) => {
                if let Some(n) = self.path.last_mut() {
                    let d = [q[0] - n.at[0], q[1] - n.at[1]];
                    (n.after, n.before) = (d, d.map(|v| -v));
                }
            }
            (Hold::Draw(points), _) => points.push(q),
            (Hold::Erase(last), _) => {
                let before = std::mem::replace(last, q);
                self.rub(before, q);
            }
            (Hold::Crop(start), _) => {
                let r = Rect::from_two_pos(pos2(start[0], start[1]), pos2(q[0], q[1]));
                self.crop = Some(r.intersect(Rect::from_min_size(Pos2::ZERO, sheet.into())))
                    .filter(Rect::is_positive);
            }
            _ => {}
        }
        self.hold = Some(hold);
        ui.ctx().request_repaint();
    }
    fn let_go(&mut self) {
        self.guides = [None; 2];
        match self.hold.take() {
            Some(Hold::Shape(_)) => {
                // A slip of the hand is no shape.
                if let Some(i) = self.pick
                    && self.doc.layers[i].size.iter().all(|v| *v * self.zoom < 4.)
                {
                    self.doc.layers.remove(i);
                    self.pick = None;
                }
                self.tool = Tool::Move;
            }
            Some(Hold::Node(..)) => {
                if let Some(i) = self.pick {
                    doc::refit(&mut self.doc.layers[i]);
                }
            }
            Some(Hold::Draw(points)) if points.len() > 2 => {
                let nodes = doc::smooth(&points, 1.5 / self.zoom);
                self.free(nodes, false, tr("Çizim", "Drawing"));
            }
            _ => {}
        }
    }
    fn free(&mut self, nodes: Vec<Node>, closed: bool, name: &str) {
        let mut s = Shape {
            form: Form::Free { nodes, closed },
            ..self.style.clone()
        };
        if !closed {
            s.fill[3] = 0;
            s.second = None;
        }
        if s.width == 0. && !closed {
            s.width = self.line_width();
        }
        // In a box of one pixel the parts are the picture's own places.
        let mut l = Layer::new(name, [0.5, 0.5], [1., 1.], Body::Shape(s));
        doc::refit(&mut l);
        self.add(l);
    }
    pub(super) fn finish_path(&mut self, closed: bool) {
        let nodes = std::mem::take(&mut self.path);
        if nodes.len() > 1 {
            self.free(nodes, closed, tr("Yol", "Path"));
            self.tool = Tool::Move;
        }
    }
    /// Sets the next point of the path, or closes it at the first one.
    fn pen(&mut self, at: Pos2, to: &impl Fn([f32; 2]) -> Pos2, q: [f32; 2]) {
        if self.path.len() > 2 && to(self.path[0].at).distance(at) < 10. {
            self.finish_path(true);
        } else {
            self.path.push(Node::corner(q));
        }
    }
    /// Erases along a line, or brings back.
    fn rub(&mut self, a: [f32; 2], b: [f32; 2]) {
        let (r, restore) = (self.brush / 2., self.restore);
        let Some(l) = self
            .pick
            .map(|i| &mut self.doc.layers[i])
            .filter(|l| !l.locked)
        else {
            return;
        };
        let own = l.clone();
        let Body::Image { pic, .. } = &mut l.body else {
            return;
        };
        // The copy is only made when undo still needs the old pixels.
        let old = std::mem::replace(pic, Pic::new(RgbaImage::new(1, 1)));
        let mut image = Arc::try_unwrap(old).map_or_else(|p| p.image.clone(), |p| p.image);
        let scale = [
            image.width() as f32 / own.size[0],
            image.height() as f32 / own.size[1],
        ];
        let steps = ((b[0] - a[0]).hypot(b[1] - a[1]) / (r * 0.3).max(0.5))
            .ceil()
            .max(1.) as usize;
        for n in 1..=steps {
            let t = n as f32 / steps as f32;
            let q = own.inside([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            erase(
                &mut image,
                [q[0] * scale[0], q[1] * scale[1]],
                [r * scale[0], r * scale[1]],
                restore,
            );
        }
        *pic = Pic::new(image);
    }
    fn click(
        &mut self,
        at: Pos2,
        to: &impl Fn([f32; 2]) -> Pos2,
        from: &impl Fn(Pos2) -> [f32; 2],
    ) {
        let q = from(at);
        match self.tool {
            Tool::Move => self.pick = self.layer_at(q),
            Tool::Node => match self.node_at(at, to) {
                Some((i, _)) => self.node = Some(i),
                None => {
                    self.node = None;
                    self.pick = self.layer_at(q).or(self.pick);
                }
            },
            Tool::Pen => self.pen(at, to, q),
            Tool::Text => self.write_text(q),
            Tool::Eraser => self.rub(q, q),
            Tool::Drop => {
                let [x, y] = [0, 1].map(|k| (q[k] * self.zoom + self.pan[k]).max(0.) as u32);
                if let Some(c) = self
                    .map
                    .as_ref()
                    .and_then(|m| m.pixel(x, y))
                    .map(|c| c.demultiply())
                {
                    let c = [c.red(), c.green(), c.blue(), 255];
                    self.style.fill = c;
                    match self.pick.map(|i| &mut self.doc.layers[i].body) {
                        Some(Body::Shape(s)) if matches!(s.form, Form::Line | Form::Arrow) => {
                            s.stroke = c
                        }
                        Some(Body::Shape(s)) => s.fill = c,
                        Some(Body::Text(t)) => t.color = c,
                        _ => {}
                    }
                    self.say(format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]));
                }
            }
            _ => {}
        }
    }
    fn double_click(
        &mut self,
        at: Pos2,
        to: &impl Fn([f32; 2]) -> Pos2,
        from: &impl Fn(Pos2) -> [f32; 2],
    ) {
        let found = self.node_at(at, to).filter(|n| n.1 == 0);
        let Some(i) = self.pick else { return };
        if self.tool == Tool::Move {
            match &self.doc.layers[i].body {
                Body::Shape(Shape {
                    form: Form::Free { .. },
                    ..
                }) => self.tool = Tool::Node,
                Body::Text(_) => self.write = true,
                _ => {}
            }
            return;
        }
        if self.tool != Tool::Node {
            return;
        }
        let l = &mut self.doc.layers[i];
        let (own, q) = (l.clone(), from(at));
        let Body::Shape(Shape {
            form: Form::Free { nodes, closed },
            ..
        }) = &mut l.body
        else {
            return;
        };
        if let Some((n, _)) = found {
            let count = nodes.len();
            if nodes[n].after != [0.; 2] || nodes[n].before != [0.; 2] {
                nodes[n] = Node::corner(nodes[n].at);
            } else {
                // Along the neighbours
                let (a, b) = (nodes[(n + count - 1) % count].at, nodes[(n + 1) % count].at);
                nodes[n].after = [(b[0] - a[0]) / 6., (b[1] - a[1]) / 6.];
                nodes[n].before = nodes[n].after.map(|v| -v);
            }
        } else {
            let last = if *closed {
                nodes.len()
            } else {
                nodes.len() - 1
            };
            let place = (0..last)
                .flat_map(|i| (1..40).map(move |n| (i, n as f32 / 40.)))
                .map(|(i, t)| {
                    let p = doc::along(nodes, i, t);
                    let p = own.outside([p[0] * own.size[0], p[1] * own.size[1]]);
                    ((p[0] - q[0]).hypot(p[1] - q[1]), i, t)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, i, t)) = place.filter(|p| p.0 * self.zoom < 10.) {
                doc::insert(nodes, i, t);
                self.node = Some(i + 1);
            }
        }
        doc::refit(l);
    }
}
use epaint::Shape as Shape2;
/// The places a layer can be pulled by. A line has only its ends, a text only its corners.
fn grips(l: &Layer) -> Vec<[f32; 2]> {
    match &l.body {
        Body::Shape(Shape {
            form: Form::Line | Form::Arrow,
            ..
        }) => vec![[0., 0.5], [1., 0.5]],
        Body::Text(_) => vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
        _ => vec![
            [0., 0.],
            [0.5, 0.],
            [1., 0.],
            [1., 0.5],
            [1., 1.],
            [0.5, 1.],
            [0., 1.],
            [0., 0.5],
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::doc::tests::shape;
    #[test]
    fn the_other_corner_stays() {
        let mut l = Layer::new("a", [50., 50.], [40., 20.], shape(Form::Ellipse));
        l.angle = 33.;
        l.mirror = [true, false];
        let fixed = l.outside([0., 0.]);
        let to = l.outside([80., 30.]);
        let p = pulled(&l, [1., 1.], to, false);
        assert!(
            (p.size[0] - 80.).abs() < 0.01 && (p.size[1] - 30.).abs() < 0.01,
            "{:?}",
            p.size
        );
        let now = p.outside([0., 0.]);
        assert!((now[0] - fixed[0]).abs() < 0.01 && (now[1] - fixed[1]).abs() < 0.01);
        assert_eq!(pulled(&l, [1., 1.], to, true).size, [80., 40.]);
        assert_eq!(pulled(&l, [1., 0.5], to, true).size[1], 20.);
    }
    #[test]
    fn erases_and_brings_back() {
        let mut image = RgbaImage::from_pixel(20, 20, image::Rgba([9, 8, 7, 255]));
        erase(&mut image, [10., 10.], [5., 5.], false);
        assert_eq!(
            (image.get_pixel(10, 10).0, image.get_pixel(1, 1).0),
            ([9, 8, 7, 0], [9, 8, 7, 255])
        );
        erase(&mut image, [10., 10.], [9., 9.], true);
        assert_eq!(image.get_pixel(10, 10)[3], 255);
    }
}
