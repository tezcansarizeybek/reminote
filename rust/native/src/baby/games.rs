use super::*;
pub fn titles() -> [&'static str; 4] {
    [
        tr("Sepet", "Basket"),
        tr("Baloncuk", "Bubbles"),
        tr("Hafıza", "Memory"),
        tr("Renk dizisi", "Repeat"),
    ]
}
#[derive(Default)]
pub struct Game {
    pub id: usize,
    pub score: u32,
    start: f64,
    x: f32,
    round: usize,
    seed: usize,
    cards: [usize; 12],
    first: Option<usize>,
    second: Option<usize>,
    until: f64,
    index: usize,
    done: bool,
    tone: Option<usize>,
}
impl Game {
    pub fn ui_exit(&mut self, b: &mut Baby) {
        if !self.done {
            b.reward(self.id, self.score)
        }
    }
    pub fn new(id: usize, t: f64) -> Self {
        let mut a = Self {
            id,
            start: t,
            seed: (now() * 1000.) as usize,
            cards: [1, 2, 3, 4, 5, 6, 1, 2, 3, 4, 5, 6],
            until: t + 1.4,
            ..Default::default()
        };
        for i in 1..12 {
            let j = a.random(i) % (i + 1);
            a.cards.swap(i, j)
        }
        a
    }
    fn random(&self, i: usize) -> usize {
        let x = self.seed.wrapping_add(i).wrapping_mul(2654435761);
        x ^ (x >> 17)
    }
    pub fn ui(&mut self, ui: &mut Ui, b: &mut Baby, t: f64) -> bool {
        let r = ui.max_rect();
        let p = ui.painter().clone();
        let center = r.center();
        let write = |pt, s: String, h| {
            p.text(
                pt,
                Align2::CENTER_CENTER,
                s,
                FontId::proportional(h),
                c(0x493936),
            );
        };
        let elapsed = (t - self.start) as f32;
        let hint = [
            tr("Fare veya yön tuşları", "Mouse or arrows"),
            tr("Tıkla veya 1-4", "Click or 1-4"),
            tr(
                "Kart seç veya QWER / ASDF / ZXCV",
                "Click or QWER / ASDF / ZXCV",
            ),
            tr("İzle, sonra tıkla veya 1-4", "Watch, then click or 1-4"),
        ][self.id];
        write(
            center - vec2(0., 143.),
            format!(
                "{}   {}   |   {} {}   |   {} s",
                titles()[self.id],
                self.score,
                tr("Rekor", "Best"),
                b.best[self.id],
                (45. - elapsed).max(0.).ceil()
            ),
            19.,
        );
        let button = |ui: &mut Ui, x: f32, y: f32, s: &str| {
            ui.put(
                Rect::from_center_size(center + vec2(x, y), vec2(108., 33.)),
                Button::new(s),
            )
            .clicked()
        };
        let exit = button(ui, 0., 152., tr("Bitir", "Finish"));
        if self.done {
            write(
                center - vec2(0., 60.),
                format!("+{} {}", self.score, tr("altın", "coins")),
                23.,
            );
            if button(ui, 0., 0., tr("Tekrar", "Again")) && b.playable() {
                *self = Self::new(self.id, t)
            }
            return exit;
        }
        write(center - vec2(0., 115.), hint.into(), 14.);
        let keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4];
        let click = |k| ui.input(|i| i.key_pressed(k));
        let colors = [0xe97964, 0x67b8a1, 0xe6b348, 0x7894cc, 0xb786c6, 0x5995a4];
        let a = Art {
            p: &p,
            o: center,
            s: 1.,
        };
        match self.id {
            0 => {
                ui.input(|i| {
                    if i.pointer.delta() != Vec2::ZERO
                        && let Some(pt) = i.pointer.hover_pos()
                    {
                        self.x = pt.x - center.x
                    }
                    self.x += i.stable_dt
                        * 320.
                        * ((i.key_down(Key::ArrowRight) as i32 - i.key_down(Key::ArrowLeft) as i32)
                            as f32)
                });
                self.x = self.x.clamp(-185., 185.);
                let x = (self.random(self.round) % 351) as f32 - 175.;
                let y = -82. + (elapsed - self.round as f32 * 1.6) * 116.;
                a.ball(x, y, 14., 14., 0xffad65, 0xc84542);
                a.ball(x + 5., y - 14., 7., 4., 0x90c66c, 0x45754f);
                a.rect(self.x, 113., 85., 27., 12., 0xb57546);
                a.rect(self.x, 100., 96., 8., 4., 0xe2a353);
                if y >= 100. {
                    if (self.x - x).abs() < 49. {
                        self.score += 1
                    }
                    self.round += 1
                }
            }
            2 => {
                if t >= self.until
                    && let Some(j) = self.second.take()
                    && let Some(k) = self.first.take()
                    && self.cards[j] == self.cards[k]
                {
                    self.cards[j] = 0;
                    self.cards[k] = 0;
                    self.score += 3;
                    if self.score == 18 {
                        self.done = true
                    }
                }
                for (i, key) in [
                    Key::Q,
                    Key::W,
                    Key::E,
                    Key::R,
                    Key::A,
                    Key::S,
                    Key::D,
                    Key::F,
                    Key::Z,
                    Key::X,
                    Key::C,
                    Key::V,
                ]
                .into_iter()
                .enumerate()
                {
                    let v = self.cards[i];
                    if v == 0 {
                        continue;
                    }
                    let pt = center + vec2((i % 4) as f32 * 76. - 114., (i / 4) as f32 * 70. - 58.);
                    let rect = Rect::from_center_size(pt, vec2(65., 62.));
                    let visible = self.first == Some(i) || self.second == Some(i);
                    p.rect_filled(rect, 10., c(if visible { colors[v - 1] } else { 0xb7d8cf }));
                    write(
                        pt,
                        if visible {
                            v.to_string()
                        } else {
                            format!("{key:?}")
                        },
                        20.,
                    );
                    if !visible
                        && self.second.is_none()
                        && (click(key) || ui.interact(rect, Id::new(i), Sense::click()).clicked())
                    {
                        if self.first.is_none() {
                            self.first = Some(i)
                        } else {
                            self.second = Some(i);
                            self.until = t + 0.55
                        }
                    }
                }
            }
            _ => {
                let repeat = self.id == 3;
                let showing = repeat && t < self.until;
                let cue = if repeat {
                    let rem = (self.until - t) / 0.7;
                    if rem <= self.round as f64 + 1. && rem.fract() > 0.22 {
                        Some(self.random(self.round.saturating_sub(rem as usize)) % 4)
                    } else {
                        None
                    }
                } else {
                    Some(self.random(self.round) % 4)
                };
                if repeat && self.tone != cue {
                    self.tone = cue;
                    if let Some(note) = cue {
                        super::sound::play(note + 2)
                    }
                }
                for i in 0..4 {
                    let x = i as f32 * 94. - 141.;
                    let y = if repeat {
                        5.
                    } else {
                        20. + (elapsed * 3. + i as f32).sin() * 62.
                    };
                    let lit = cue == Some(i) && (!repeat || showing);
                    if lit {
                        p.circle_stroke(a.pt(x, y), 43., (4., c(colors[i])));
                    }
                    a.ball(
                        x,
                        y,
                        39.,
                        39.,
                        if lit { 0xffffff } else { 0xe7e2dc },
                        if lit || repeat { colors[i] } else { 0xbdbbb9 },
                    );
                    a.ball(x - 13., y - 16., 8., 5., 0xffffff, 0);
                    write(a.pt(x, y), (i + 1).to_string(), 22.);
                    if !showing
                        && (click(keys[i])
                            || ui
                                .interact(
                                    Rect::from_center_size(a.pt(x, y), Vec2::splat(78.)),
                                    Id::new(i),
                                    Sense::click(),
                                )
                                .clicked())
                    {
                        if repeat {
                            super::sound::play(i + 2);
                            if i != self.random(self.index) % 4 {
                                self.done = true;
                                break;
                            }
                            self.index += 1;
                            if self.index > self.round {
                                self.index = 0;
                                self.round += 1;
                                self.score += 2;
                                self.until = t + 0.45 + 0.7 * (self.round + 1) as f64;
                            }
                        } else if lit {
                            self.round += 1;
                            self.score += 1
                        }
                        break;
                    }
                }
            }
        }
        if self.done || exit || elapsed >= 45. {
            self.done = true;
            b.reward(self.id, self.score)
        }
        exit
    }
}
