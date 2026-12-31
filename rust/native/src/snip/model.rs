use super::*;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tool {
    Select,
    Arrow,
    Line,
    Rectangle,
    Oval,
    Pen,
    Highlight,
    Text,
    Step,
    Blur,
}
#[derive(Clone, PartialEq)]
pub(super) struct Mark {
    pub tool: Tool,
    pub a: Pos2,
    pub b: Pos2,
    pub path: Vec<Pos2>,
    pub text: String,
    pub color: Color32,
    pub width: f32,
}
impl Mark {
    pub fn new(tool: Tool, a: Pos2, color: Color32, width: f32) -> Self {
        Self {
            tool,
            a,
            b: a,
            path: vec![a],
            text: String::new(),
            color,
            width,
        }
    }
    pub fn font(&self) -> f32 {
        if self.tool == Step {
            13. + self.width
        } else {
            14. + self.width * 2.
        }
    }
    pub fn radius(&self) -> f32 {
        match self.tool {
            Step => self.font() * 0.85,
            Highlight => self.width * 2.5,
            _ => self.width * 0.5,
        }
    }
    pub fn bounds(&self) -> Rect {
        let mut r = Rect::from_two_pos(self.a, self.b);
        if self.tool == Text {
            r = Rect::from_min_size(
                self.a,
                vec2(self.text.chars().count().max(1) as f32 * 0.55, 1.2) * self.font(),
            );
        }
        if matches!(self.tool, Pen | Highlight) {
            for p in &self.path {
                r.extend_with(*p);
            }
        }
        r.expand(self.radius())
    }
    pub fn hit(&self, p: Pos2, t: f32) -> bool {
        let near = |a, b| paint::distance(p, a, b) <= self.radius() + t;
        match self.tool {
            Arrow | Line => near(self.a, self.b),
            Pen | Highlight => {
                self.path.windows(2).any(|w| near(w[0], w[1])) || near(self.a, self.a)
            }
            _ => self.bounds().expand(t).contains(p),
        }
    }
    pub fn shift(&mut self, d: Vec2) {
        self.a += d;
        self.b += d;
        for p in &mut self.path {
            *p += d;
        }
    }
}
#[derive(Clone, PartialEq)]
pub(super) struct Doc {
    pub crop: Rect,
    pub marks: Vec<Mark>,
}
#[derive(Default)]
pub(super) struct History {
    past: Vec<Doc>,
    future: Vec<Doc>,
}
impl History {
    pub fn push(&mut self, doc: Doc) {
        self.future.clear();
        if self.past.len() >= 80 {
            self.past.remove(0);
        }
        self.past.push(doc);
    }
    pub fn apply(&mut self, doc: &mut Doc, redo: bool) {
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some(next) = from.pop() {
            to.push(std::mem::replace(doc, next));
        }
    }
}
pub(super) fn handles(r: Rect) -> [Pos2; 8] {
    [
        r.left_top(),
        r.center_top(),
        r.right_top(),
        r.right_center(),
        r.right_bottom(),
        r.center_bottom(),
        r.left_bottom(),
        r.left_center(),
    ]
}
pub(super) fn adjust(mut r: Rect, h: usize, d: Vec2, limit: Rect) -> Rect {
    if h == 8 {
        return r.translate(d.clamp(limit.min - r.min, limit.max - r.max));
    }
    if matches!(h, 0 | 6 | 7) {
        r.min.x = (r.min.x + d.x).clamp(limit.min.x, r.max.x - 1.);
    }
    if (2..=4).contains(&h) {
        r.max.x = (r.max.x + d.x).clamp(r.min.x + 1., limit.max.x);
    }
    if h <= 2 {
        r.min.y = (r.min.y + d.y).clamp(limit.min.y, r.max.y - 1.);
    }
    if (4..=6).contains(&h) {
        r.max.y = (r.max.y + d.y).clamp(r.min.y + 1., limit.max.y);
    }
    r
}
pub(super) fn place(screen: Rect, crop: Rect, size: Vec2) -> Rect {
    let size = size.min(screen.size());
    let mut y = crop.bottom() + 14.;
    if y + size.y > screen.bottom() {
        y = crop.top() - size.y - 14.;
        if y < screen.top() {
            y = screen.bottom() - size.y - 8.;
        }
    }
    Rect::from_min_size(
        pos2(crop.center().x - size.x / 2., y).clamp(screen.min, screen.max - size),
        size,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits() {
        let screen = Rect::from_min_max(Pos2::ZERO, pos2(800., 600.));
        let r = screen.shrink(60.);
        for (i, p) in handles(r).iter().enumerate() {
            let d = (*p - r.center()).normalized() * 10.;
            assert_eq!(handles(adjust(r, i, d, screen))[i], *p + d);
            assert!(screen.contains_rect(place(
                screen,
                Rect::from_center_size(*p, vec2(40., 40.)),
                vec2(640., 95.)
            )));
        }
        assert_eq!(adjust(r, 8, Vec2::splat(900.), screen).max, screen.max);
        assert_eq!(
            adjust(r, 0, Vec2::splat(900.), screen).size(),
            Vec2::splat(1.)
        );
    }
    #[test]
    fn history() {
        let mut h = History::default();
        let mut doc = Doc {
            crop: Rect::ZERO,
            marks: vec![],
        };
        h.push(doc.clone());
        doc.marks
            .push(Mark::new(Step, Pos2::ZERO, Color32::RED, 4.));
        h.apply(&mut doc, false);
        assert!(doc.marks.is_empty());
        h.apply(&mut doc, true);
        assert_eq!(doc.marks.len(), 1);
    }
}
