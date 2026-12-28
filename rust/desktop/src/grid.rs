// The grid desktop widgets stand on. A screen is divided into cells of about the same size, from edge to
// edge, and a widget covers whole cells. Counting in cells makes an arrangement fit other screens too.

/// Left, top, width and height; in pixels, or in cells.
pub type Rect = (i32, i32, i32, i32);

/// A cell and the space between two widgets, before the screen's scale.
const CELL: f64 = 80.;
const GAP: f64 = 12.;
/// No widget is smaller than this many cells.
const LEAST: (i32, i32) = (3, 2);
/// Edges this close (in cells) were meant to be in line.
const CLOSE: f64 = 0.3;

pub fn hit(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

pub struct Grid {
    area: Rect,
    gap: f64,
    /// A cell's width and height with the gap after it.
    step: (f64, f64),
    pub cols: i32,
    pub rows: i32,
}

impl Grid {
    /// Over a screen without its taskbar.
    pub fn new(area: Rect, scale: f64) -> Self {
        let gap = GAP * scale;
        let count = |side: i32, least: i32| {
            (((f64::from(side) - gap) / (CELL * scale)).round() as i32).max(least)
        };
        let (cols, rows) = (count(area.2, LEAST.0), count(area.3, LEAST.1));
        let step = (
            (f64::from(area.2) - gap) / f64::from(cols),
            (f64::from(area.3) - gap) / f64::from(rows),
        );
        Self {
            area,
            gap,
            step,
            cols,
            rows,
        }
    }

    pub fn pixels(&self, (x, y, w, h): Rect) -> Rect {
        let line = |n: i32, step: f64| (self.gap + f64::from(n) * step).round() as i32;
        let (left, top) = (line(x, self.step.0), line(y, self.step.1));
        let gap = self.gap.round() as i32;
        (
            self.area.0 + left,
            self.area.1 + top,
            line(x + w, self.step.0) - gap - left,
            line(y + h, self.step.1) - gap - top,
        )
    }

    /// The four edges in cells, not rounded: left, top, right, bottom.
    fn edges(&self, (x, y, w, h): Rect) -> [f64; 4] {
        let (x, y) = (f64::from(x - self.area.0), f64::from(y - self.area.1));
        [
            (x - self.gap) / self.step.0,
            (y - self.gap) / self.step.1,
            (x + f64::from(w)) / self.step.0,
            (y + f64::from(h)) / self.step.1,
        ]
    }

    /// Large enough and inside the screen.
    pub fn fit(&self, (x, y, w, h): Rect) -> Rect {
        let w = w.clamp(LEAST.0, self.cols);
        let h = h.clamp(LEAST.1, self.rows);
        (x.clamp(0, self.cols - w), y.clamp(0, self.rows - h), w, h)
    }

    /// The cells for a widget of this size, whichever place it has.
    pub fn size(&self, (w, h): (i32, i32)) -> (i32, i32) {
        let n = |side: i32, step: f64| ((f64::from(side) + self.gap) / step).round() as i32;
        let (_, _, w, h) = self.fit((0, 0, n(w, self.step.0), n(h, self.step.1)));
        (w, h)
    }

    /// The free place nearest to `at`; of equal ones the higher, then the one further right.
    fn nearest(&self, (x, y, w, h): Rect, taken: &[Rect]) -> Option<Rect> {
        (0..=self.rows - h)
            .flat_map(|r| (0..=self.cols - w).rev().map(move |c| (c, r, w, h)))
            .filter(|a| !taken.iter().any(|b| hit(*a, *b)))
            .min_by_key(|a| (a.0 - x).pow(2) + (a.1 - y).pow(2))
    }

    /// `want`, or the nearest place that is free; made smaller when the screen has no room for it.
    pub fn put(&self, want: Rect, taken: &[Rect]) -> Rect {
        let want = self.fit(want);
        let mut size = want;
        loop {
            if let Some(found) = self.nearest(size, taken) {
                return found;
            }
            let (w, h) = (size.2, size.3);
            if h > LEAST.1 && (h >= w || w == LEAST.0) {
                size.3 -= 1;
            } else if w > LEAST.0 {
                size.2 -= 1;
            } else {
                return want;
            }
        }
    }

    /// The first free place for a new widget: down the right edge, then further to the left.
    pub fn free(&self, size: (i32, i32), taken: &[Rect]) -> Rect {
        let (w, h) = self.size(size);
        (0..=self.cols - w)
            .rev()
            .flat_map(|c| (0..=self.rows - h).map(move |r| (c, r, w, h)))
            .find(|a| !taken.iter().any(|b| hit(*a, *b)))
            .unwrap_or_else(|| self.put((self.cols - w, 0, w, h), taken))
    }

    /// Brings widgets that stand anywhere onto the grid. Those already on it stay as they are.
    pub fn tidy(&self, widgets: &[Rect]) -> Vec<Rect> {
        let edges: Vec<_> = widgets.iter().map(|w| self.edges(*w)).collect();
        let (xs, ys) = (
            lines(edges.iter().flat_map(|e| [e[0], e[2]]).collect()),
            lines(edges.iter().flat_map(|e| [e[1], e[3]]).collect()),
        );
        let wanted: Vec<_> = (0..widgets.len())
            .map(|i| {
                let ((l, r), (t, b)) = ((xs[i * 2], xs[i * 2 + 1]), (ys[i * 2], ys[i * 2 + 1]));
                self.fit((l, t, r - l, b - t))
            })
            .collect();
        // Those in nobody's way first, so that one that has to move does not push the others along.
        let mut out: Vec<Option<Rect>> = wanted
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let alone = wanted
                    .iter()
                    .enumerate()
                    .all(|(j, b)| i == j || !hit(*a, *b));
                alone.then_some(*a)
            })
            .collect();
        for (i, want) in wanted.iter().enumerate() {
            if out[i].is_none() {
                let taken: Vec<_> = out.iter().flatten().copied().collect();
                out[i] = Some(self.squeeze(*want, &taken));
            }
        }
        out.into_iter().flatten().collect()
    }

    /// Overlapping by one row or column is rounding: that one is given up before the place is.
    fn squeeze(&self, want: Rect, taken: &[Rect]) -> Rect {
        let (x, y, w, h) = want;
        [
            want,
            (x, y, w, h - 1),
            (x, y + 1, w, h - 1),
            (x, y, w - 1, h),
            (x + 1, y, w - 1, h),
        ]
        .into_iter()
        .find(|a| a.2 >= LEAST.0 && a.3 >= LEAST.1 && !taken.iter().any(|b| hit(*a, *b)))
        .unwrap_or_else(|| self.put(want, taken))
    }

    /// Where a widget goes that was moved or resized by hand from `before` (its size in pixels and its
    /// cells) to `now`. Resizing stops at the other widgets; moving onto one ends beside it.
    pub fn drop(&self, now: Rect, before: Option<(Rect, Rect)>, taken: &[Rect]) -> Rect {
        let e = self.edges(now).map(|v| v.round() as i32);
        let Some((old, cells)) = before else {
            return self.put((e[0], e[1], e[2] - e[0], e[3] - e[1]), taken);
        };
        // A few pixels are the rounding of another screen's scale.
        if (old.2 - now.2).abs() <= 3 && (old.3 - now.3).abs() <= 3 {
            return self.put((e[0], e[1], cells.2, cells.3), taken);
        }
        let sides = |r: Rect| [r.0, r.1, r.0 + r.2, r.1 + r.3];
        let rect = |s: [i32; 4]| (s[0], s[1], s[2] - s[0], s[3] - s[1]);
        let (from, was) = (sides(cells), sides(old));
        let moved = sides(now);
        // Only the edges that were pulled; the others keep their line.
        let mut to: [i32; 4] = std::array::from_fn(|i| {
            if (moved[i] - was[i]).abs() <= 3 {
                from[i]
            } else {
                e[i]
            }
        });
        if to[2] - to[0] < LEAST.0 {
            if to[0] == from[0] {
                to[2] = to[0] + LEAST.0
            } else {
                to[0] = to[2] - LEAST.0
            }
        }
        if to[3] - to[1] < LEAST.1 {
            if to[1] == from[1] {
                to[3] = to[1] + LEAST.1
            } else {
                to[1] = to[3] - LEAST.1
            }
        }
        while to != from && taken.iter().any(|b| hit(rect(to), *b)) {
            for i in 0..4 {
                to[i] += (from[i] - to[i]).signum();
            }
        }
        self.put(rect(to), taken)
    }

    /// Cells of an arrangement made on a screen of `from` columns: what stood on its right stays right.
    pub fn moved(&self, (x, y, w, h): Rect, from: i32) -> Rect {
        let right = x * 2 + w > from;
        self.fit((if right { self.cols - (from - x) } else { x }, y, w, h))
    }

    /// Places a whole arrangement at once; `None`: it was on a screen that is not here. Without room for
    /// all of them, all get smaller by the same number of cells.
    pub fn arrange(&self, wanted: &[Option<Rect>], sizes: &[(i32, i32)]) -> Vec<Rect> {
        let wanted: Vec<_> = wanted
            .iter()
            .zip(sizes)
            .map(|(at, (w, h))| at.unwrap_or((self.cols - w, 0, *w, *h)))
            .collect();
        (0..self.cols + self.rows)
            .find_map(|cut| {
                self.arranged(&wanted, |(x, y, w, h)| {
                    let smaller = (w - cut / 2).max(LEAST.0.min(w));
                    // What ends at the right edge still does.
                    let x = if x + w == self.cols {
                        x + w - smaller
                    } else {
                        x
                    };
                    self.fit((x, y, smaller, h - (cut + 1) / 2))
                })
            })
            .unwrap_or_else(|| wanted.iter().map(|w| self.fit(*w)).collect())
    }

    fn arranged(&self, wanted: &[Rect], cut: impl Fn(Rect) -> Rect) -> Option<Vec<Rect>> {
        let mut taken: Vec<Rect> = vec![];
        let mut out: Vec<Option<Rect>> = vec![];
        for want in wanted {
            let at = Some(cut(*want)).filter(|a| !taken.iter().any(|b| hit(*a, *b)));
            taken.extend(at);
            out.push(at);
        }
        for (at, want) in out.iter_mut().zip(wanted) {
            if at.is_none() {
                *at = self.nearest(cut(*want), &taken);
                taken.push((*at)?);
            }
        }
        Some(out.into_iter().flatten().collect())
    }
}

/// Rounds edges to lines of the grid. Edges close to each other go to the same line, even if one of them
/// is nearer to the next.
fn lines(edges: Vec<f64>) -> Vec<i32> {
    let mut order: Vec<_> = (0..edges.len()).collect();
    order.sort_by(|a, b| edges[*a].total_cmp(&edges[*b]));
    let mut out = vec![0; edges.len()];
    let mut rest = &order[..];
    while let Some(&first) = rest.first() {
        let n = rest.partition_point(|i| edges[*i] <= edges[first] + CLOSE);
        let (group, others) = rest.split_at(n);
        let line = (group.iter().map(|i| edges[*i]).sum::<f64>() / n as f64).round() as i32;
        for i in group {
            out[*i] = line;
        }
        rest = others;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apart(cells: &[Rect], grid: &Grid) {
        for (i, a) in cells.iter().enumerate() {
            assert_eq!(*a, grid.fit(*a), "inside");
            for b in &cells[i + 1..] {
                assert!(!hit(*a, *b), "{a:?} {b:?}");
            }
        }
    }

    /// Placed by hand on a 2560 × 1440 screen, a few pixels off everywhere.
    const BY_HAND: [Rect; 14] = [
        (2128, 12, 420, 190),
        (2131, 211, 417, 283),
        (2130, 501, 417, 318),
        (2130, 824, 416, 378),
        (1801, 10, 320, 340),
        (1804, 355, 320, 442),
        (1806, 803, 321, 290),
        (1807, 1096, 323, 292),
        (1499, 10, 300, 278),
        (1499, 294, 300, 190),
        (1500, 489, 300, 291),
        (1500, 788, 303, 340),
        (1501, 1131, 302, 206),
        (1197, 10, 300, 239),
    ];

    #[test]
    fn widgets_placed_by_hand_come_into_line() {
        let grid = Grid::new((0, 0, 2560, 1392), 1.);
        let cells = grid.tidy(&BY_HAND);
        apart(&cells, &grid);
        for column in [&cells[..4], &cells[4..8], &cells[8..13]] {
            for c in column {
                assert_eq!((c.0, c.2), (column[0].0, column[0].2), "{column:?}");
            }
        }
        // Nothing moved far.
        for (c, was) in cells.iter().zip(BY_HAND) {
            let now = grid.pixels(*c);
            assert!(
                (now.0 - was.0).abs() < 60 && (now.1 - was.1).abs() < 60,
                "{was:?} {now:?}"
            );
        }
        // Once on the grid they stay.
        let pixels: Vec<_> = cells.iter().map(|c| grid.pixels(*c)).collect();
        assert_eq!(grid.tidy(&pixels), cells);
    }

    #[test]
    fn the_grid_ends_at_the_edges() {
        for (area, scale) in [((0, 0, 1920, 1040), 1.), ((-2560, 40, 2560, 1400), 1.5)] {
            let g = Grid::new(area, scale);
            let gap = (12. * scale) as i32;
            let (x, y, w, h) = g.pixels((0, 0, g.cols, g.rows));
            assert_eq!((x - area.0, y - area.1), (gap, gap));
            assert_eq!((area.2 - w, area.3 - h), (gap * 2, gap * 2));
        }
    }

    #[test]
    fn an_arrangement_fits_a_smaller_screen() {
        let big = Grid::new((0, 0, 2560, 1392), 1.);
        let cells = big.tidy(&BY_HAND);
        for (w, h) in [(1920, 1040), (1536, 824), (3840, 2120)] {
            let small = Grid::new((0, 0, w, h), 1.);
            let wanted: Vec<_> = cells
                .iter()
                .map(|c| Some(small.moved(*c, big.cols)))
                .collect();
            let sizes: Vec<_> = cells.iter().map(|c| (c.2, c.3)).collect();
            let out = small.arrange(&wanted, &sizes);
            assert_eq!(out.len(), cells.len());
            apart(&out, &small);
            // The clock keeps its corner.
            assert_eq!(out[0].0 + out[0].2, small.cols);
            assert_eq!(out[0].1, 0);
        }
        let same: Vec<_> = cells
            .iter()
            .map(|c| Some(big.moved(*c, big.cols)))
            .collect();
        let sizes: Vec<_> = cells.iter().map(|c| (c.2, c.3)).collect();
        assert_eq!(big.arrange(&same, &sizes), cells);
    }

    #[test]
    fn a_drop_lands_on_free_cells() {
        let g = Grid::new((0, 0, 1920, 1040), 1.);
        let (cells, other) = ((10, 2, 4, 3), (14, 2, 4, 3));
        let old = g.pixels(cells);
        let before = Some((old, cells));
        // Moved a little: back. Onto the other: beside it, and as large as before.
        assert_eq!(
            g.drop((old.0 + 20, old.1 - 20, old.2, old.3), before, &[other]),
            cells
        );
        let on = g.pixels(other);
        let beside = g.drop((on.0 + 100, on.1, old.2, old.3), before, &[other]);
        assert!(!hit(beside, other) && (beside.2, beside.3) == (4, 3));
        // Pulled wider over the other: up to it. Pulled down: only the height changes.
        assert_eq!(
            g.drop((old.0, old.1, old.2 + 200, old.3), before, &[other]),
            cells
        );
        assert_eq!(
            g.drop((old.0, old.1, old.2, old.3 + 85), before, &[other]),
            (10, 2, 4, 4)
        );
        // Too narrow: the edge that was not pulled stays.
        assert_eq!(
            g.drop((old.0 + 200, old.1, old.2 - 200, old.3), before, &[]),
            (11, 2, 3, 3)
        );
    }

    #[test]
    fn new_widgets_take_a_free_place() {
        let g = Grid::new((0, 0, 1000, 600), 1.);
        let mut taken = vec![];
        for _ in 0..6 {
            taken.push(g.free((300, 250), &taken));
        }
        apart(&taken, &g);
        assert_eq!((taken[0].0 + taken[0].2, taken[0].1), (g.cols, 0));
        assert_eq!(taken[1].0, taken[0].0);
    }
}
