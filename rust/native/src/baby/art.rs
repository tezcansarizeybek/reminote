use super::*;
pub fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub struct Art<'a> {
    pub p: &'a Painter,
    pub o: Pos2,
    pub s: f32,
}
impl Art<'_> {
    pub fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.o + vec2(x, y) * self.s
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, v: u32) {
        self.p.rect_filled(
            Rect::from_center_size(self.pt(x, y), vec2(w, h) * self.s),
            r * self.s,
            c(v),
        );
    }
    pub fn line(&self, a: [f32; 2], b: [f32; 2], w: f32, v: u32) {
        self.p.line_segment(
            [self.pt(a[0], a[1]), self.pt(b[0], b[1])],
            (w * self.s, c(v)),
        );
    }
    pub fn arc(&self, x: f32, y: f32, w: f32, h: f32, d: f32, v: u32) {
        self.p.add(Shape::line(
            (-16..=16)
                .map(|i| {
                    let t = i as f32 / 16.;
                    self.pt(x + t * w, y + h * (1. - t * t))
                })
                .collect(),
            (d * self.s, c(v)),
        ));
    }
    pub fn ball(&self, x: f32, y: f32, w: f32, h: f32, a: u32, b: u32) {
        let mut m = Mesh::default();
        let n = if w > 25. { 64 } else { 28 };
        m.colored_vertex(self.pt(x - w * 0.13, y - h * 0.25), c(a));
        for (j, r) in [0.54, 0.84, 1.].into_iter().enumerate() {
            let col = if b == 0 {
                c(a).gamma_multiply([0.54, 0.17, 0.][j])
            } else {
                Color32::from(
                    eframe::egui::Rgba::from(c(a)) * (1. - r * r)
                        + eframe::egui::Rgba::from(c(b)) * (r * r),
                )
            };
            for i in 0..n {
                let (sin, cos) = (i as f32 * std::f32::consts::TAU / n as f32).sin_cos();
                m.colored_vertex(
                    self.pt(
                        x + w * (cos * r - 0.13 * (1. - r)),
                        y + h * (sin * r - 0.25 * (1. - r)),
                    ),
                    col,
                );
                let k = 1 + j as u32 * n + i;
                let next = 1 + j as u32 * n + (i + 1) % n;
                if j == 0 {
                    m.add_triangle(0, k, next)
                } else {
                    m.add_triangle(k - n, k, next);
                    m.add_triangle(k - n, next, next - n)
                }
            }
        }
        self.p.add(Shape::mesh(m));
    }
    pub fn room(&self, b: &Baby, night: bool, bath: bool) {
        let palette = [0xead7c5, 0xbfd7cd, 0xd6cfe7, 0xe6bbaf];
        let shade = |i: usize| palette[b.decor[i]];
        self.rect(0., 0., 4000., 2000., 0., shade(0));
        for i in -16..17 {
            for j in -5..4 {
                self.ball(i as f32 * 55., j as f32 * 55., 3., 4., 0xfff4da, 0)
            }
        }
        self.rect(0., 580., 4000., 900., 0., shade(1));
        self.rect(0., 122., 4000., 18., 2., 0xffefda);
        for i in 0..6 {
            self.line(
                [-900., 150. + i as f32 * 48.],
                [900., 150. + i as f32 * 48.],
                2.,
                0xc9ad97,
            )
        }
        self.ball(0., 244., 345., 81., 0x96705e, 0);
        self.ball(0., 230., 317., 75., 0xfff1da, shade(4));
        self.rect(-234., -34., 154., 183., 26., 0xfff6e6);
        self.rect(
            -234.,
            -34.,
            136.,
            165.,
            19.,
            if night { 0x46517a } else { 0x94d6eb },
        );
        self.ball(-259., -79., 19., 19., 0xfffeda, 0xffdb91);
        for i in 0..9 {
            self.ball(
                -292. + (i * 37 % 116) as f32,
                -104. + (i * 49 % 137) as f32,
                2.,
                2.,
                0xffffff,
                0,
            )
        }
        self.rect(-234., -34., 7., 165., 1., 0xfff6e6);
        self.rect(-234., -34., 136., 7., 1., 0xfff6e6);
        self.rect(-234., 56., 174., 12., 5., 0xc78e69);
        for i in 0..11 {
            self.rect(
                135. + i as f32 * 16.,
                120.,
                8.,
                125.,
                4.,
                if b.decor[2] == 0 { 0xd29c76 } else { shade(2) },
            )
        }
        self.rect(215., 125., 180., 39., 14., 0xfffaf0);
        self.rect(215., 62., 185., 13., 6., 0xb58567);
        self.rect(215., 148., 185., 14., 5., 0xb58567);
        self.rect(227., -164., 4., 155., 2., 0x916950);
        self.ball(227., -70., 113., 119., 0xffdf98, 0);
        self.ball(227., -84., 48., 36., shade(3), 0xc28350);
        if bath {
            return;
        }
        self.ball(-202., 203., 65., 12., 0x876053, 0);
        self.ball(-202., 176., 30., 30., shade(5), 0xbf6659);
        self.arc(-202., 165., 27., 15., 4., 0xffedbe);
        for x in [166., 198.] {
            self.ball(x, 154., 10., 11., 0xfadcb1, 0x936044)
        }
        self.ball(182., 171., 26., 25., shade(6), 0xab7255);
        for x in [172., 192.] {
            self.ball(x, 168., 3., 4., 0x493230, 0x302020)
        }
        self.ball(182., 179., 6., 4., 0x664337, 0x332222);
    }
    pub fn baby(&self, b: &Baby, t: f32, g: Vec2, e: [f32; 6], water: Option<f32>, pat: f32) {
        let bath = water.is_some();
        let foam = water.unwrap_or_default();
        let [joy, sleep, cry, ill, yuck, eat] = e;
        let (light, edge, fold) = [
            (0xffdfc3, 0xd68c72, 0xb96655),
            (0xeeb487, 0xad6349, 0x864033),
            (0xb67552, 0x663528, 0x552724),
            (0xffe5d3, 0xe9a18b, 0xca7868),
        ][b.look[0]];
        let hair = [0x623e30, 0x35292a, 0xc88945, 0x92462f][b.look[2]];
        let iris = [0x97603a, 0x6299ba, 0x749577, 0x52404a][b.look[1]];
        let color = |i: usize| [0xfff9ed, 0x72b7ae, 0xf39992, 0x90a9e4, 0xf1bb56][b.clothes[i]];
        let age = b.stage() as f32;
        let leg = if age >= 3. { 32. } else { 0. };
        let body = 1. + age * 0.045;
        let breath = (t * 3.).sin() * 1.7;
        self.ball(0., 230. + leg, 145., 24., 0x865544, 0);
        if !bath {
            for d in [-1., 1.] {
                let x = d * (49. + age.min(2.) * 8. - leg * 0.95);
                self.ball(x, 187. + leg * 0.55, 34., 41. + leg * 0.5, light, edge);
                self.ball(
                    x + d * 9.,
                    210. + leg,
                    32.,
                    25.,
                    if b.clothes[4] > 0 { color(4) } else { light },
                    if b.clothes[4] > 0 { 0x927575 } else { edge },
                );
                self.arc(x + d * 9., 199. + leg, 23., 5., 3., 0xfff6e6);
            }
            self.ball(0., 146., 76. * body, 55., color(2), 0xb9abb0);
            for d in [-1., 1.] {
                self.ball(d * 70., 120., 25., 51., light, edge);
                self.arc(d * 74., 141., 13., 3., 1., fold);
                let y = 153. - pat * 18.;
                self.ball(d * 84., y, 22., 21., light, edge);
                for i in 0..4 {
                    let f = i as f32;
                    self.ball(
                        d * (72. + 8. * f),
                        y + 12. - (f - 2.).abs() * 2.,
                        5.6,
                        10.,
                        light,
                        edge,
                    )
                }
                self.ball(66. * d, y, 8., 12., light, edge);
            }
        }
        let slot = if b.clothes[3] > 0 {
            3
        } else if b.clothes[1] > 0 {
            1
        } else {
            0
        };
        let shirt = !bath && b.clothes[slot] > 0;
        let fabric = if shirt { color(slot) } else { light };
        self.ball(
            0.,
            110. + breath,
            70. * body,
            if slot == 3 { 87. } else { 63. },
            fabric,
            if shirt { 0x796474 } else { edge },
        );
        if shirt {
            if slot == 3 {
                for k in 0..44 {
                    let f = k as f32;
                    self.arc(0., 129. + f, 61. + f * 0.61, 15., 3., fabric)
                }
                self.arc(0., 173., 87., 15., 3., 0xffe8d8);
                for k in -3..=3 {
                    let x = k as f32 * 21.;
                    self.line([x * 0.72, 140.], [x, 174.], 2., 0xffb7aa)
                }
            }
            for d in [-1., 1.] {
                self.ball(d * 63., 91., 28., 28., fabric, 0x806d75)
            }
            self.arc(0., 136., 62., 12., 2., 0xffebdc);
            for i in -2..=2 {
                self.ball(
                    i as f32 * 19.,
                    123. + (i % 2) as f32 * 6.,
                    3.,
                    3.,
                    0xffedc6,
                    0xfff7ec,
                )
            }
            for i in 0..3 {
                self.arc(
                    0.,
                    101. + i as f32 * 5.,
                    30. - i as f32 * 4.,
                    5.,
                    1.,
                    0xf1ddc8,
                )
            }
            if b.clothes[7] > 0 {
                self.ball(0., 96., 41., 40., color(7), 0xfff1de)
            }
        }
        self.ball(0., 80., 81., 36., 0x88503f, 0);
        let a = Art {
            p: self.p,
            o: self.pt((t * 1.4).sin() * 2. + g.x * 3., breath + sleep * 7.),
            s: self.s * (1. - age * 0.017),
        };
        let z = &a;
        for d in [-1., 1.] {
            z.ball(d * 100., 15., 18., 27., light, edge);
            z.ball(d * 105., 16., 9., 15., fold, 0)
        }
        z.ball(0., -8., 107., 107., light, edge);
        z.ball(0., 20., 94., 72., light, 0);
        let blink = ((t % 4.1 - 3.8).abs() * 10.).min(1.);
        for d in [-1., 1.] {
            let x = d * 41.;
            z.ball(
                d * 65.,
                36.,
                34.,
                26.,
                if ill > 0.2 { 0xf07269 } else { 0xf69784 },
                0,
            );
            let brow = (-12..=12)
                .map(|i| {
                    let u = i as f32 / 12.;
                    z.pt(
                        x + u * 17.,
                        -29. + 5. * u * u + (cry + ill * 0.7) * (3. + d * u * 9.),
                    )
                })
                .collect();
            z.p.add(Shape::line(brow, (2.2 * z.s, c(hair))));
            let h = 14. * blink * (1. - sleep) * (1. - joy * 0.17 - ill * 0.35);
            z.ball(x, 4., 30., 16., edge, 0);
            if sleep > 0.5 {
                z.ball(x, 3., 23., 10., light, 0)
            }
            if h > 2. {
                z.ball(x, 5., 21., h, 0xfffdf6, 0xd8babc);
                let u = x + g.x * 5.;
                let y = 5. + g.y * 2.;
                z.ball(u, y, 13., h, 0x473633, 0x271e20);
                z.ball(u, y, 11., h * 0.89, iris, 0x372d2a);
                z.ball(u, y, 7., h * 0.63, 0x19151b, 0x201b20);
                z.ball(u - 4., y - h * 0.39, 3.5, 3.2, 0xffffff, 0xfffaff);
                z.ball(u + 5., y + h * 0.35, 1.6, 1.6, 0xffffff, 0xfffaff);
            }
            z.arc(x, 6., 21., 5. - h * 1.34, 2.5, 0x503333);
            for k in 0..3 {
                let v = k as f32;
                z.line(
                    [x + d * (20. - v * 2.), 5. - h * v * 0.15],
                    [x + d * (24. - v * 2.), 2. - h * v * 0.16],
                    1.2,
                    hair,
                )
            }
            if cry > 0.05 {
                let yy = 20. + (t * 37.) % 38.;
                z.ball(x + d * 10., yy, 5. * cry, 9. * cry, 0xe2f8ff, 0x80bddc);
                z.ball(
                    x + d * 10. - 1.,
                    yy - 3.,
                    1.7 * cry,
                    2.1 * cry,
                    0xffffff,
                    0xffffff,
                )
            }
            if b.clothes[6] > 0 {
                z.p.circle_stroke(z.pt(x, 5.), 29. * z.s, (4. * z.s, c(color(6))));
                z.line([-12., 3.], [12., 3.], 4., color(6))
            }
        }
        z.ball(0., 30., 15., 8., fold, 0);
        z.ball(0., 25., 12., 9., light, edge);
        for d in [-1., 1.] {
            z.ball(d * 7., 30., 3., 2., fold, 0)
        }
        let w = 15. + joy * 9. - eat * 6.;
        let open = joy * 8. + cry * 13. + eat * (6. + 4. * (t * 14.).sin());
        let smile = 5. - sleep * 3. - ill * 10. + joy * 5. - cry * 12. - yuck * 9.;
        z.ball(0., 57., 24., 10., 0xf39789, 0);
        z.arc(0., 51., w, smile, 3., 0xc8716a);
        z.arc(0., 50., w, smile, 1.6, 0x80393e);
        if open > 1. {
            z.ball(0., 55., w, open, 0x742f39, 0x542335);
            z.ball(
                0.,
                55. + open * 0.55,
                w * 0.6,
                open * 0.36,
                0xf08c89,
                0xb95661,
            )
        }
        z.ball(-3., 61. + open * 0.6, 7., 2., 0xffdaca, 0);
        for i in 0..(85 + b.look[3] * 38) {
            let f = i as f32;
            let x = (f * 4.3).sin() * 62.;
            let y = -106. + x * x * 0.005 + (f * 8.).sin() * 6.;
            let pts = (0..18)
                .map(|k| {
                    let u = k as f32 / 17.;
                    z.pt(
                        x + u * (19. - x * 0.21 + (f * 1.8).sin() * 7.),
                        y + u * u * (17. + b.look[3] as f32 * 7. + (f * 2.4).cos() * 6.) - u * 8.,
                    )
                })
                .collect();
            z.p.add(Shape::line(pts, (z.s * 0.83, c(hair).gamma_multiply(0.55))));
        }
        if b.clothes[5] > 0 {
            z.ball(0., -83., 101., 55., color(5), 0x83636a);
            z.rect(0., -63., 199., 26., 12., color(5));
            z.ball(0., -134., 16., 16., 0xfff5df, color(5))
        }
        if b.clothes[8] > 0 {
            for d in [-1., 1.] {
                z.ball(62. + d * 15., -80., 18., 16., color(8), 0xa24c54)
            }
            z.ball(62., -80., 9., 9., 0xffefba, color(8))
        }
        if bath {
            self.rect(0., 210., 340., 155., 65., 0xa6d6dc);
            for i in 0..45 {
                let x = (i * 53 % 302) as f32 - 151.;
                let y = 131. - foam * 16. + (i as f32).sin() * 10.;
                self.ball(x, y, 19., 20., 0xffffff, 0xd2eff6)
            }
            self.rect(0., 158., 363., 28., 14., 0xfffdf5);
        }
    }
}
