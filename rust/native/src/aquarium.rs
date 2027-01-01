use crate::common::{self, tr};
use eframe::egui::*;
use serde::{Deserialize, Serialize};

const FILE: &str = "aquarium.json";
const DAY: f64 = 86400.;
struct Species {
    names: (&'static str, &'static str),
    lo: f32,
    hi: f32,
    cm: f32,
    years: f32,
    waste: f32,
    school: bool,
    cost: i32,
}
macro_rules! species {
    ($a:literal,$b:literal,$l:literal,$h:literal,$c:literal,$y:literal,$w:literal,$s:literal,$p:literal) => {
        Species {
            names: ($a, $b),
            lo: $l,
            hi: $h,
            cm: $c,
            years: $y,
            waste: $w,
            school: $s,
            cost: $p,
        }
    };
}
const TYPES: [Species; 8] = [
    species!(
        "Japon balığı",
        "Goldfish",
        18.,
        24.,
        20.,
        15.,
        4.,
        false,
        30
    ),
    species!("Beta", "Betta", 24., 28., 7., 4., 0.8, false, 25),
    species!("Neon tetra", "Neon tetra", 21., 26., 4., 5., 0.4, true, 8),
    species!("Lepistes", "Guppy", 22., 28., 5., 3., 0.6, true, 9),
    species!("Ramirezi", "Blue ram", 26., 30., 7., 3., 1., false, 24),
    species!("Melek", "Angelfish", 24., 29., 15., 10., 2., false, 35),
    species!("Çöpçü", "Corydoras", 22., 26., 6., 6., 0.8, true, 12),
    species!(
        "Zebra danio",
        "Zebra danio",
        18.,
        25.,
        5.,
        5.,
        0.6,
        true,
        10
    ),
];
fn label(pair: (&'static str, &'static str)) -> &'static str {
    tr(pair.0, pair.1)
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Fish {
    kind: usize,
    name: String,
    age: f32,
    size: f32,
    hunger: f32,
    fast: f32,
    health: f32,
    stress: f32,
}
impl Default for Fish {
    fn default() -> Self {
        Self {
            kind: 0,
            name: "Limon".into(),
            age: 90.,
            size: 0.58,
            hunger: 0.42,
            fast: 0.42,
            health: 1.,
            stress: 0.,
        }
    }
}
impl Fish {
    fn alive(&self) -> bool {
        self.health > 0.
    }
    fn eat(&mut self, amount: f32) -> f32 {
        let eaten = amount.min(self.hunger);
        self.hunger -= eaten;
        self.fast = (self.fast - eaten * 2.).max(self.hunger);
        amount - eaten
    }
}
#[derive(Serialize, Deserialize, Clone, Copy)]
struct Decor {
    k: usize,
    x: f32,
    y: f32,
    s: f32,
    flip: bool,
    front: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Tank {
    last: f64,
    fish: Vec<Fish>,
    log: Vec<(f64, String)>,
    coins: i32,
    feeder: bool,
    stock: u32,
    ammonia: f32,
    nitrite: f32,
    nitrate: f32,
    bacteria: f32,
    oxygen: f32,
    temp: f32,
    heater: f32,
    algae: f32,
    dirt: f32,
    food: f32,
    clog: f32,
    lit: usize,
    hours: f32,
    volume: f32,
    scene: usize,
    sand: usize,
    bed: [u8; 3],
    tint: [u8; 3],
    lamp: [u8; 3],
    decor: Vec<Decor>,
    dose: f64,
    offset: f64,
}
impl Default for Tank {
    fn default() -> Self {
        Self {
            last: 0.,
            fish: [(0, "Limon"), (3, "Mercan"), (2, "Mavi")]
                .into_iter()
                .map(|(kind, name)| Fish {
                    kind,
                    name: name.into(),
                    ..Fish::default()
                })
                .collect(),
            log: vec![],
            coins: 120,
            feeder: false,
            stock: 0,
            ammonia: 0.,
            nitrite: 0.,
            nitrate: 4.,
            bacteria: 0.55,
            oxygen: 8.,
            temp: 24.,
            heater: 24.,
            algae: 0.03,
            dirt: 0.04,
            food: 0.,
            clog: 0.,
            lit: 0,
            hours: 10.,
            volume: 120.,
            scene: 0,
            sand: 0,
            bed: [207, 175, 127],
            tint: [10, 119, 145],
            lamp: [255, 248, 217],
            dose: 0.,
            offset: 0.,
            decor: [
                (0, 0.08, 1.9),
                (2, 0.18, 1.1),
                (4, 0.12, 0.85),
                (3, 0.80, 1.3),
                (1, 0.92, 1.7),
                (10, 0.72, 0.5),
                (2, 0.86, 0.85),
            ]
            .into_iter()
            .map(|(k, x, s)| Decor {
                k,
                x,
                s,
                y: 0.84,
                flip: false,
                front: false,
            })
            .collect(),
        }
    }
}
impl Tank {
    fn light(&self) -> bool {
        self.lit == 0
            || self.lit == 2
                && (self.last + self.offset - 8. * 3600.).rem_euclid(DAY)
                    < self.hours as f64 * 3600.
    }
    fn bad(&self) -> bool {
        self.ammonia > 0.25
            || self.nitrite > 0.25
            || self.nitrate > 40.
            || self.oxygen < 5.
            || self.dirt > 0.65
    }
    fn record(&mut self, msg: String) {
        if self.log.len() >= 100 {
            self.log.remove(0);
        }
        self.log.push((self.last, msg))
    }
    fn change(&mut self) {
        self.ammonia *= 0.75;
        self.nitrite *= 0.75;
        self.nitrate *= 0.75;
        self.oxygen = self.oxygen * 0.75 + 2.;
        self.dirt *= 0.85;
        self.record(tr("Su değişimi %25", "25% water change").into())
    }
    fn advance(&mut self, end: f64) {
        if self.last <= 0. {
            self.last = end;
            return;
        }
        if end <= self.last {
            return;
        }
        self.last = self.last.max(end - 60. * DAY);
        while self.last < end {
            let dt = (end - self.last).min(600.);
            let day = ((self.last + self.offset) / DAY).floor();
            self.last += dt;
            self.step((dt / DAY) as f32);
            if ((self.last + self.offset) / DAY).floor() > day {
                if !self.bad()
                    && self.fish.iter().any(Fish::alive)
                    && self
                        .fish
                        .iter()
                        .filter(|f| f.alive())
                        .all(|f| f.fast < 1.5 && f.health > 0.75)
                {
                    self.coins += 12;
                    self.record(tr("İyi bakım +12", "Good care +12").into())
                }
                if self.feeder && self.stock > 0 && self.fish.iter().any(Fish::alive) {
                    self.stock -= 1;
                    for f in self.fish.iter_mut().filter(|f| f.alive()) {
                        f.eat(1.);
                    }
                    self.record(format!(
                        "{} · {}",
                        tr("Otomatik yem", "Auto feed"),
                        self.stock
                    ))
                }
            }
        }
    }
    fn step(&mut self, d: f32) {
        let mut waste = 0.;
        for f in &self.fish {
            waste += if f.alive() {
                TYPES[f.kind].waste * f.size
            } else {
                12.
            }
        }
        let decay = self.food * 3. * d;
        self.food -= decay;
        let load = 120. / self.volume;
        self.dirt = (self.dirt + (waste * 0.009 * d + decay * 0.05) * load).min(1.);
        self.clog = (self.clog + d * (0.015 + self.dirt * 0.04)).min(1.);
        self.temp += (self.heater - self.temp) * 8. * d;
        self.bacteria += (1. - self.bacteria) * d * 0.12;
        let filter = self.bacteria * (1. - self.clog * 0.95) * self.oxygen.min(6.) / 6.;
        self.ammonia += (waste * 0.32 * d + decay * 1.8 + self.dirt * d) * load;
        let a = self.ammonia * (20. * filter * d);
        self.ammonia -= a;
        self.nitrite += a;
        let b = self.nitrite * (17. * filter * d);
        self.nitrite -= b;
        self.nitrate += b;
        let light = if self.light() { 1. } else { 0. };
        self.algae = (self.algae
            + d * (light * (0.015 + 0.003 * self.nitrate) - 0.018 * self.algae))
            .min(1.);
        let air = if self.decor.iter().any(|v| v.k == 10) {
            1.
        } else {
            0.
        };
        self.oxygen = (self.oxygen
            + d * (4. * (8. - self.oxygen + air - self.clog * 3. - self.dirt * 2. - self.algae)
                - waste * load * 0.16)
            - decay * load)
            .clamp(0., 10.);
        let harm = (self.ammonia - 0.2).max(0.)
            + (self.nitrite - 0.2).max(0.)
            + (self.nitrate - 40.).max(0.) * 0.015
            + (5. - self.oxygen).max(0.) * 0.6;
        let mut counts = [0; 8];
        for f in self.fish.iter().filter(|f| f.alive()) {
            counts[f.kind] += 1;
        }
        for i in 0..self.fish.len() {
            let f = &mut self.fish[i];
            if !f.alive() {
                continue;
            }
            let s = &TYPES[f.kind];
            f.age += d;
            f.fast += d;
            f.hunger = (f.hunger + d).min(1.);
            f.size += (1. - f.size) * d * 0.012 * (1. - f.hunger);
            let cold = (self.temp - self.temp.clamp(s.lo, s.hi)).abs();
            let social = if s.school && counts[f.kind] < 5 {
                0.12
            } else {
                0.
            };
            f.stress += ((harm + cold * 0.24 + social).min(1.) - f.stress) * d * 3.;
            let starving = f.fast > 2.;
            let loss = if starving {
                if s.cm <= 5. { 0.31 } else { 0.22 }
            } else {
                0.
            };
            let old = f.age > s.years * 365.;
            let damage = loss + (harm * 0.18 + cold * 0.055).min(0.8) + if old { 0.3 } else { 0. };
            let before = f.health;
            f.health = (before + d * if damage > 0. { -damage } else { 0.12 }).clamp(0., 1.);
            let message = if !f.alive() {
                Some(if starving {
                    tr("açlıktan öldü", "died of hunger")
                } else if old {
                    tr("yaşlılıktan öldü", "died of old age")
                } else {
                    tr("su koşullarından öldü", "died from poor water conditions")
                })
            } else if before >= 0.85 && f.health < 0.85 {
                Some(tr("hasta", "is ill"))
            } else {
                None
            };
            if let Some(m) = message {
                let msg = format!("{} {}", f.name, m);
                self.record(msg)
            }
        }
    }
}

type C = Color32;
fn rgb(a: [u8; 3]) -> C {
    C::from_rgb(a[0], a[1], a[2])
}
fn mix(a: C, b: C, t: f32) -> C {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    C::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}
fn alpha(c: C, a: u8) -> C {
    C::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}
fn noise(i: usize) -> f32 {
    (i as f32 * 91.73).sin().mul_add(1457.3, 0.).rem_euclid(1.)
}
fn grid(m: &mut Mesh, n: u32, h: u32, mut f: impl FnMut(f32, f32) -> (Pos2, C)) {
    let mut i = m.vertices.len() as u32;
    for y in 0..=h {
        for x in 0..=n {
            let (p, c) = f(x as f32 / n as f32, y as f32 / h as f32);
            m.colored_vertex(p, c);
            if x < n && y < h {
                m.add_triangle(i, i + 1, i + n + 1);
                m.add_triangle(i + 1, i + n + 2, i + n + 1)
            }
            i += 1;
        }
    }
}
fn oval(m: &mut Mesh, p: Pos2, w: f32, h: f32, c: C, edge: C) {
    grid(m, 18, 1, |x, y| {
        let a = x * std::f32::consts::TAU;
        (
            p + vec2(w * a.cos(), h * a.sin()) * y,
            if y == 0. { c } else { edge },
        )
    })
}
#[derive(Clone, Copy)]
struct Swim {
    p: Vec2,
    v: Vec2,
    face: f32,
    z: f32,
    phase: f32,
}
impl Swim {
    fn new(i: usize) -> Self {
        let dir = if i.is_multiple_of(2) { 1. } else { -1. };
        Self {
            p: vec2([0.31, 0.76, 0.47][i % 3], 0.35 + (i % 3) as f32 * 0.15),
            v: vec2(dir * 0.04, 0.),
            face: dir,
            z: (i % 3) as f32,
            phase: i as f32,
        }
    }
}
fn fish_mesh(m: &mut Mesh, f: &Fish, b: Swim, p: Pos2, len: f32, haze: C) {
    let k = f.kind;
    let base = rgb([
        [254, 117, 13],
        [32, 103, 208],
        [26, 126, 177],
        [245, 159, 42],
        [252, 184, 43],
        [194, 204, 210],
        [171, 140, 98],
        [164, 181, 144],
    ][k]);
    let shade = |c| mix(c, haze, b.z * 0.105);
    let dark = rgb([20, 29, 49]);
    let pearl = rgb([255, 246, 206]);
    let h = [0.231, 0.154, 0.14, 0.16, 0.24, 0.32, 0.18, 0.12][k];
    let turn = b.face.abs();
    let dir = b.face.signum();
    let at = |x: f32, y: f32| {
        let wave = (b.phase - 5. * x).sin() * x * x * (0.032 + 0.18 * b.v.length());
        p + vec2(
            dir * ((0.5 - x) * turn + wave * (1. - turn) * 1.6),
            (y + wave) * if f.alive() { 1. } else { -1. },
        ) * len
    };
    let height =
        |x: f32| h * ((x * (1. - x) * 4.).max(0.).sqrt() * (1.22 - 0.77 * x) + 0.12 * x.powi(5));
    let fin = |m: &mut Mesh, x: f32, y: f32, w: f32, a: f32, d: f32| {
        grid(m, 24, 8, |u, v| {
            let scallop = 1. + 0.035 * (u * 31.).sin();
            let reach = v * scallop;
            let xx = x
                + reach
                    * (w + if x > 0.8 { -0.052 } else { 0.09 } * (u * std::f32::consts::PI).sin())
                + 0.04 * u;
            let yy = y + reach * (a + d * u + 0.026 * (b.phase - xx * 6.).sin() * v);
            let c = if k == 3 || k == 1 {
                rgb([244, 55, 41])
            } else {
                base
            };
            let ray = if ((u * 24.).round() as usize).is_multiple_of(2) {
                0.42
            } else {
                0.06
            };
            (
                at(xx, yy),
                alpha(shade(mix(c, pearl, ray * v)), (210. - v * 75.) as u8),
            )
        })
    };
    let tail = [0.33, 0.47, 0.26, 0.39, 0.27, 0.27, 0.25, 0.26][k];
    fin(m, 0.88, 0., tail, -tail * 0.81, tail * 1.62);
    fin(
        m,
        0.32,
        -h * 0.65,
        0.38,
        if k == 5 { -0.55 } else { -h },
        h * 0.94,
    );
    fin(
        m,
        0.51,
        h * 0.58,
        0.29,
        h * 0.85,
        if k == 5 { 0.35 } else { -h * 0.65 },
    );
    grid(m, 48, 20, |x, v| {
        let y = v * 2. - 1.;
        let mut c = if y < 0. {
            mix(base, dark, -y * 0.76)
        } else {
            mix(base, pearl, y.powi(2) * 0.98)
        };
        if k == 2 {
            if y.abs() < 0.23 {
                c = rgb([48, 247, 255])
            } else if y > 0. && x > 0.42 {
                c = rgb([248, 36, 53])
            }
        }
        if k == 7 && (y * 11.).cos() > 0.1 {
            c = dark
        }
        if (k == 5 && (x * 21.).sin() < -0.52)
            || (k == 4 && (x - 0.47).abs() < 0.065)
            || (k == 6 && y.abs() < 0.26)
        {
            c = mix(c, dark, 0.85)
        }
        if k == 3 && x > 0.33 {
            c = mix(c, rgb([18, 137, 155]), 0.8)
        }
        if k == 0 && ((x * 13. + y * 2.).sin() > 0.68 && x > 0.3) {
            c = mix(c, pearl, 0.78)
        }
        if k == 0 && x > 0.78 {
            c = mix(c, rgb([255, 119, 35]), 0.32)
        }
        let spec = (-((y + 0.36) * 5.).powi(2)).exp() * 0.45;
        (at(x, height(x) * y), shade(mix(c, pearl, spec)))
    });
    for j in 0..6 {
        for i in 0..13 {
            let x = 0.32 + i as f32 * 0.042 + 0.021 * (j % 2) as f32;
            let y = (j as f32 - 3.) * 0.22 * height(x);
            oval(
                m,
                at(x, y),
                len * 0.018 * turn,
                len * 0.013,
                alpha(if k == 4 { C::LIGHT_BLUE } else { pearl }, 92),
                C::TRANSPARENT,
            )
        }
    }
    grid(m, 12, 1, |u, v| {
        (
            at(
                0.23 + 0.047 * (u * std::f32::consts::PI).sin() + v * 0.009,
                h * (u * 1.18 - 0.58),
            ),
            alpha(dark, 125),
        )
    });
    fin(m, 0.28, 0.035, 0.18, 0.02, 0.108);
    let eye = at(0.119, -h * 0.18);
    for (r, c) in [(0.043, dark), (0.036, pearl), (0.028, C::BLACK)] {
        oval(m, eye, len * r, len * r, shade(c), shade(c))
    }
    oval(
        m,
        eye - vec2(0.011, 0.014) * len,
        len * 0.01,
        len * 0.01,
        C::WHITE,
        C::WHITE,
    );
    grid(m, 5, 1, |u, v| {
        (
            at(
                0.006 + 0.068 * u,
                0.017 + 0.009 * (u * 3.).sin() + 0.006 * v,
            ),
            dark,
        )
    })
}
fn bubble(m: &mut Mesh, p: Pos2, r: f32) {
    oval(m, p, r, r, C::TRANSPARENT, C::from_white_alpha(64));
    oval(
        m,
        p - vec2(0.32, 0.45) * r,
        r * 0.25,
        r * 0.16,
        C::WHITE,
        C::TRANSPARENT,
    )
}
fn ornament(m: &mut Mesh, d: Decor, p: Pos2, scale: f32, t: f32) {
    let size = d.s * scale;
    let at = |x: f32, y: f32| p + vec2(if d.flip { -x } else { x }, -y) * size;
    let stone = rgb([86, 91, 94]);
    let clay = rgb([176, 83, 46]);
    let wood = rgb([107, 58, 36]);
    let block = |m: &mut Mesh, x: f32, y: f32, w: f32, h: f32, c: C| {
        grid(m, 4, 2, |u, v| {
            (
                at(x + u * w, y + h * v),
                mix(c, C::BLACK, 0.55 * u + 0.25 * (1. - v)),
            )
        })
    };
    let rock = |m: &mut Mesh, x: f32, y: f32, r: f32| {
        grid(m, 12, 4, |u, v| {
            let a = u * std::f32::consts::TAU;
            let q = v * r * (0.91 + 0.09 * (a * 5.).sin());
            (
                at(x + q * a.cos(), y + 0.68 * q * a.sin()),
                mix(stone, C::BLACK, 0.42 - 0.38 * a.sin() + 0.13 * v),
            )
        })
    };
    match d.k {
        0..=2 => {
            for i in 0..23 {
                let a = noise(i + 42) - 0.5;
                let l = 0.48 + noise(i + 17) * 1.15;
                grid(m, 3, 14, |u, v| {
                    let w =
                        (v * std::f32::consts::PI).sin().sqrt().max(0.) * [0.078, 0.045, 0.19][d.k];
                    let x =
                        a * (0.36 + v * v) + 0.1 * v * (t * 1.4 + v * 5. + a).sin() + w * (u - 0.5);
                    let c = mix(
                        rgb([7, 55, 48]),
                        [
                            rgb([121, 204, 60]),
                            rgb([48, 195, 136]),
                            rgb([189, 201, 72]),
                        ][d.k],
                        v * (0.45 + noise(i) * 0.55),
                    );
                    (at(x, v * l), mix(c, C::BLACK, u * 0.44))
                })
            }
        }
        3 => {
            for i in 0..6 {
                grid(m, 12, 6, |u, v| {
                    let a = i as f32;
                    (
                        at(
                            0.62 - u * (0.58 + a * 0.16),
                            u * (0.12 + noise(i) * 0.72)
                                + 0.07 * (u * 8. + a).sin()
                                + v * 0.28 * (1. - u),
                        ),
                        mix(wood, C::BLACK, 0.25 + noise((v * 6.) as usize) * 0.44),
                    )
                })
            }
        }
        4 => {
            rock(m, 0., 0.3, 0.62);
            rock(m, -0.42, 0.12, 0.42);
            rock(m, 0.5, 0.16, 0.38)
        }
        5 => {
            for i in 0..11 {
                let a = i as f32 * 0.314159;
                (rock)(m, 0.65 * a.cos(), a.sin(), 0.24)
            }
        }
        6 => {
            oval(m, at(0., 0.45), size * 0.39, size * 0.5, clay, wood);
            block(m, -0.18, 0.78, 0.36, 0.24, clay);
            block(m, -0.23, 1., 0.46, 0.07, clay);
            oval(m, at(0., 0.4), size * 0.15, size * 0.22, wood, C::BLACK)
        }
        7 => {
            block(m, -0.52, 0., 1.04, 0.64, stone);
            for x in [-0.56, 0., 0.56] {
                block(m, x - 0.18, 0., 0.36, 1., stone);
                for z in [-0.18, 0., 0.12] {
                    block(m, x + z, 1., 0.08, 0.1, stone)
                }
                block(m, x - 0.05, 0.67, 0.1, 0.18, C::BLACK)
            }
        }
        8 => {
            block(m, -0.08, 0., 0.065, 1.35, wood);
            block(m, -0.47, 0.93, 0.83, 0.06, wood);
            grid(m, 8, 4, |u, v| {
                (
                    at(
                        (u - 0.5) * (1. + v * 0.5),
                        v * 0.39 + 0.44 * (u - 0.5).powi(2),
                    ),
                    mix(wood, C::BLACK, v * 0.69),
                )
            });
            for i in 0..5 {
                block(m, -0.47 + i as f32 * 0.22, 0.21, 0.09, 0.09, C::BLACK)
            }
        }
        9 => {
            block(m, -0.48, 0., 0.96, 0.45, wood);
            let open = (t * 0.85).sin().max(0.);
            block(m, -0.48, 0.45, 0.96, 0.24 * open, C::GOLD);
            block(m, -0.48, 0.45 + 0.24 * open, 0.96, 0.18, wood);
            for x in [-0.34, 0.26] {
                block(m, x, 0., 0.08, 0.63, C::GOLD)
            }
        }
        10 => rock(m, 0., 0., 0.5),
        11 => grid(m, 16, 6, |u, v| {
            (
                at((u - 0.5) * (1.6 - v * 1.25), v * 0.94),
                mix(stone, clay, v.powi(6)),
            )
        }),
        12 => {
            block(m, -0.33, 0., 0.66, 1.24, stone);
            block(m, -0.38, 0.85, 0.76, 0.17, stone);
            block(m, -0.08, 0.45, 0.16, 0.47, stone);
            block(m, -0.17, 0.28, 0.34, 0.05, C::BLACK)
        }
        _ => grid(m, 32, 5, |u, v| {
            let a = (u - 0.5) * 1.8;
            (
                at(v * a.sin(), v * a.cos()),
                mix(clay, C::WHITE, 0.52 + 0.25 * (u * 100.).cos()),
            )
        }),
    }
    if matches!(d.k, 9..=11) && (d.k != 9 || (t * 0.85).sin() > 0.) {
        for i in 0..19 {
            let v = (noise(i) + t * 0.13) % 1.;
            bubble(
                m,
                at(
                    0.1 * (v * 26. + i as f32).sin(),
                    v * 9. + if d.k == 11 { 1. } else { 0. },
                ),
                2. + noise(i + 11) * 4.,
            )
        }
    }
}

struct DropFood {
    p: Vec2,
    amount: f32,
    kind: usize,
}
struct App {
    tank: Tank,
    swim: Vec<Swim>,
    drops: Vec<DropFood>,
    tab: usize,
    selected: usize,
    item: usize,
    mode: usize,
    meal: usize,
    time: f32,
    saved: f64,
    dirty: bool,
    tap: Option<(Vec2, f32)>,
    clean: Vec<Vec2>,
    error: bool,
}
impl App {
    fn persist(&mut self) {
        self.error = common::save(FILE, &self.tank).is_err();
        self.saved = common::now();
        self.dirty = false
    }
    fn motion(&mut self, dt: f32) {
        let t = self.time;
        for d in &mut self.drops {
            d.p.y += dt * [0.024, 0.085, 0.05][d.kind];
            d.p.x += dt * 0.008 * (t * 2. + d.p.y).sin()
        }
        for i in 0..self.swim.len() {
            let mut b = self.swim[i];
            let f = &self.tank.fish[i];
            if !f.alive() {
                b.p.y = (b.p.y - dt * 0.13).max(0.121);
                b.v = Vec2::ZERO;
                b.face = b.face.signum();
                self.swim[i] = b;
                continue;
            }
            let mut v = vec2(
                (0.058 + 0.016 * (t * 0.64 + i as f32).sin()) * b.face.signum(),
                0.032 * (t * 0.81 + i as f32 * 4.).sin(),
            );
            if f.kind == 6 {
                v.y = 0.7 * (0.77 - b.p.y)
            }
            for (j, o) in self.swim.iter().enumerate() {
                if i == j {
                    continue;
                }
                let delta = o.p - b.p;
                if delta.length() < 0.14 {
                    v -= delta.normalized() * 0.09
                } else if TYPES[f.kind].school && self.tank.fish[j].kind == f.kind {
                    v += delta * 0.14 + o.v * 0.22
                }
            }
            let mut depth = (i % 3) as f32;
            v *= 1. - 0.12 * depth;
            if !self.tank.light() {
                v *= 0.28
            }
            if f.hunger > 0.01
                && let Some(d) = self
                    .drops
                    .iter_mut()
                    .filter(|d| d.amount > 0.)
                    .min_by(|a, c| (a.p - b.p).length_sq().total_cmp(&(c.p - b.p).length_sq()))
            {
                depth = 0.;
                let delta = d.p - b.p;
                v = delta.normalized() * 0.27;
                if (delta - vec2(0.046 * b.face, 0.)).length() < 0.043 || delta.length() < 0.025 {
                    let left = self.tank.fish[i].eat(d.amount);
                    self.tank.food = (self.tank.food - d.amount + left).max(0.);
                    d.amount = left;
                    self.dirty = true
                }
            } else if let Some((pt, start)) = self.tap
                && t - start < 1.2
                && (pt - b.p).length() < 0.36
            {
                v += (b.p - pt).normalized() * 0.21
            }
            if b.p.x < 0.13 {
                v.x = 0.1
            }
            if b.p.x > 0.87 {
                v.x = -0.1
            }
            if b.p.y < 0.17 {
                v.y = 0.08
            }
            if b.p.y > 0.76 {
                v.y = -0.08
            }
            b.v += (v - b.v) * dt * 3.;
            b.p += b.v * dt;
            b.p = b.p.clamp(vec2(0.12, 0.12), vec2(0.88, 0.79));
            b.face += (b.v.x.signum() - b.face).clamp(-dt * 3., dt * 3.);
            b.phase += dt * (3. + b.v.length() * 32.);
            b.z += (depth - b.z) * dt * 2.;
            self.swim[i] = b
        }
        self.drops.retain(|d| d.amount > 0.001 && d.p.y < 0.84)
    }
    fn paint(&self, p: &Painter, r: Rect) {
        let t = self.time;
        let tank = &self.tank;
        let w = r.width();
        let h = r.height();
        let pt = |x: f32, y: f32| r.min + vec2(x * w, y * h);
        let mut m = Mesh::default();
        m.vertices.reserve(35000);
        m.indices.reserve(110000);
        let tint = mix(rgb(tank.tint), rgb([103, 133, 51]), tank.algae * 0.85);
        let deep = [rgb([3, 28, 48]), rgb([12, 44, 37]), rgb([40, 27, 68])][tank.scene];
        let lamp = rgb(tank.lamp);
        grid(&mut m, 24, 14, |u, v| {
            let glow = (1. - (u - 0.38).powi(2) * 2.).max(0.) * (1. - v);
            let c = mix(mix(deep, tint, glow.sqrt()), lamp, 0.38 * glow.powi(6));
            (pt(u, v), mix(c, rgb([127, 120, 86]), tank.dirt * 0.55))
        });
        for i in 0..16 {
            let x = noise(i) + 0.025 * (t * 0.42 + i as f32).sin();
            grid(&mut m, 6, 1, |u, v| {
                (
                    pt(x + (u - 0.5) * (0.045 + 0.17 * v) - 0.23 * v, v),
                    alpha(lamp, ((1. - v) * (0.5 - (u - 0.5).abs()) * 49.) as u8),
                )
            })
        }
        for j in 0..3 {
            grid(&mut m, 64, 1, |x, y| {
                let z = j as f32;
                let a = x * 16. + z * 12. + 0.012 * t.sin();
                let ridge = 0.69 + 0.056 * z + 0.034 * a.sin() + 0.023 * (a * 2.4).cos()
                    - 0.16 * (2. * x - 1.).abs().powi(3);
                (pt(x, ridge + y * 0.29), alpha(deep, (25. + z * 16.) as u8))
            })
        }
        for i in 0..180 {
            let x = (noise(i) + t * 0.004) % 1.;
            let y = (noise(i + 50) + t * 0.01) % 1.;
            oval(
                &mut m,
                pt(x, y),
                1.6,
                1.6,
                C::from_white_alpha(95),
                C::TRANSPARENT,
            )
        }
        grid(&mut m, 96, 8, |u, v| {
            let y = 0.8 + 0.017 * (u * 12.).sin() + 0.2 * v + 0.025 * v;
            let sparkle = ((u * 35. + t * 0.6 + v * 4.).sin() + (u * 23. - v * 29. + t).cos())
                .abs()
                .powi(6)
                / 64.;
            (
                pt(u, y),
                mix(
                    mix(deep, rgb(tank.bed), 0.35 + 0.6 * v),
                    lamp,
                    sparkle * 0.43,
                ),
            )
        });
        for i in 0..1300 {
            let x = noise(i);
            let y = 0.82 + 0.19 * noise(i + 189) + 0.017 * (x * 12.).sin();
            let s = (0.4 + noise(i + 21) * 1.7) * (1. + tank.sand as f32);
            grid(&mut m, 1, 1, |u, v| {
                (
                    pt(x, y) + vec2(u - 0.5, v * 0.61) * s * 1.65,
                    alpha(mix(deep, lamp, noise(i + 31)), (118. - 96. * v) as u8),
                )
            })
        }
        for b in &self.swim {
            oval(
                &mut m,
                pt(b.p.x, 0.87),
                w * 0.09,
                9.,
                C::from_black_alpha(65),
                C::TRANSPARENT,
            )
        }
        for front in [false, true] {
            for (i, d) in tank
                .decor
                .iter()
                .enumerate()
                .filter(|(_, d)| d.front == front)
            {
                let pos = pt(d.x, d.y);
                oval(
                    &mut m,
                    pos,
                    w * 0.065 * d.s,
                    8.,
                    C::from_black_alpha(118),
                    C::TRANSPARENT,
                );
                ornament(&mut m, *d, pos, h * 0.165, t);
                if self.mode == 2 && i == self.item {
                    oval(&mut m, pos, 9., 9., C::WHITE, C::TRANSPARENT)
                }
            }
            if !front {
                for layer in (0..3).rev() {
                    for (i, b) in self.swim.iter().enumerate() {
                        if b.z.round() as usize != layer {
                            continue;
                        }
                        let f = &tank.fish[i];
                        let size = h.min(w * 0.79)
                            * (0.135 + 0.006 * TYPES[f.kind].cm)
                            * (0.68 + f.size * 0.56)
                            * (1. - b.z * 0.1)
                            * (120. / tank.volume).sqrt();
                        fish_mesh(&mut m, f, *b, pt(b.p.x, b.p.y), size, tint)
                    }
                }
            }
        }
        for d in &self.drops {
            oval(&mut m, pt(d.p.x, d.p.y), 4., 3., C::GOLD, C::BROWN)
        }
        for i in 0..260 {
            let x = noise(i + 99);
            let y = noise(i);
            if self.clean.iter().any(|v| (*v - vec2(x, y)).length() < 0.08) {
                continue;
            }
            oval(
                &mut m,
                pt(x, y),
                48.,
                48.,
                alpha(rgb([80, 120, 24]), (tank.algae * 130.) as u8),
                C::TRANSPARENT,
            )
        }
        grid(&mut m, 24, 16, |u, v| {
            (
                pt(u, v),
                C::from_black_alpha((105. * ((u * 2. - 1.).powi(4) + (v * 2. - 1.).powi(6))) as u8),
            )
        });
        grid(&mut m, 180, 3, |u, v| {
            (
                pt(
                    u,
                    0.022 + 0.004 * (u * 42. + t).sin() + 0.003 * (u * 85. - t).cos() + v * 0.012,
                ),
                alpha(lamp, if v < 0.4 { 113 } else { 12 }),
            )
        });
        for x in [0.03, 0.067, 0.95] {
            grid(&mut m, 1, 1, |u, v| {
                (
                    pt(x + 0.025 * u - 0.14 * v, v),
                    C::from_white_alpha((22. * (1. - v)) as u8),
                )
            })
        }
        p.add(Shape::mesh(m));
        if !tank.light() {
            p.rect_filled(r, 0, C::from_rgba_unmultiplied(3, 9, 36, 158));
        }
    }

    fn interact(&mut self, res: &Response, r: Rect) {
        let Some(pos) = res.interact_pointer_pos() else {
            return;
        };
        let v = (pos - r.min) / r.size();
        if self.mode == 3 && (res.dragged() || res.clicked()) {
            self.clean.push(v);
            if self.clean.len() > 120 {
                self.clean.remove(0);
            }
            self.tank.algae = (self.tank.algae - res.drag_delta().length() * 0.0006).max(0.);
            self.dirty = true;
        } else if self.mode == 2 {
            if (res.drag_started() || res.clicked())
                && let Some((i, _)) = self.tank.decor.iter().enumerate().min_by(|(_, a), (_, b)| {
                    let dist = |d: &Decor| (vec2(d.x, d.y - 0.06 * d.s) - v).length_sq();
                    dist(a).total_cmp(&dist(b))
                })
            {
                self.item = i
            }
            if res.dragged()
                && let Some(d) = self.tank.decor.get_mut(self.item)
            {
                let delta = res.drag_delta() / r.size();
                d.x = (d.x + delta.x).clamp(0.04, 0.96);
                d.y = (d.y + delta.y).clamp(0.18, 0.9);
                self.dirty = true
            }
        } else if res.clicked() {
            if self.mode == 1 {
                let amount = [0.33, 0.5, 0.65][self.meal];
                for i in 0..3 {
                    self.drops.push(DropFood {
                        p: vec2(
                            v.x.clamp(0.13, 0.87) + 0.02 * (i as f32 - 1.),
                            v.y.clamp(0.15, 0.69),
                        ),
                        amount: amount / 3.,
                        kind: self.meal,
                    })
                }
                self.tank.food += amount;
                self.dirty = true
            } else if let Some(i) = self
                .swim
                .iter()
                .position(|b| ((b.p - v) * r.size()).length() < r.height() * 0.088)
            {
                self.selected = i;
                self.tab = 1
            } else {
                self.tap = Some((v, self.time))
            }
        }
    }
    fn panel(&mut self, u: &mut Ui) {
        let a = &mut self.tank;
        u.heading(format!(
            "{}   ·   {} {}",
            tabs()[self.tab - 1],
            a.coins,
            tr("altın", "coins")
        ));
        u.separator();
        match self.tab {
            1 => {
                for (i, f) in a.fish.iter().enumerate() {
                    if u.selectable_label(
                        i == self.selected,
                        format!("{}   ·   {}", f.name, label(TYPES[f.kind].names)),
                    )
                    .clicked()
                    {
                        self.selected = i
                    }
                }
                if let Some(f) = a.fish.get_mut(self.selected) {
                    u.separator();
                    self.dirty |= u.text_edit_singleline(&mut f.name).changed();
                    let s = &TYPES[f.kind];
                    facts(u, s);
                    u.label(format!(
                        "{:0.1} cm   ·   {:0.0} {}",
                        f.size * s.cm,
                        f.age,
                        tr("gün", "days")
                    ));
                    for (title, v) in [
                        (tr("Sağlık", "Health"), f.health),
                        (tr("Açlık", "Hunger"), f.hunger),
                        (tr("Stres", "Stress"), f.stress),
                    ] {
                        u.add(ProgressBar::new(v).text(format!("{title}  {:0.0}%", v * 100.)));
                    }
                    if !f.alive()
                        && u.button(tr("Ölü balığı çıkar", "Remove dead fish"))
                            .clicked()
                    {
                        a.fish.remove(self.selected);
                        self.swim.remove(self.selected);
                        self.selected = 0;
                        self.dirty = true
                    }
                }
            }
            2 => {
                for (name, x) in [
                    (tr("Amonyak", "Ammonia"), a.ammonia),
                    (tr("Nitrit", "Nitrite"), a.nitrite),
                    (tr("Nitrat", "Nitrate"), a.nitrate),
                    (tr("Oksijen", "Oxygen"), a.oxygen),
                ] {
                    u.label(format!("{name}   {x:0.2} mg/L"));
                }
                for (name, x) in [
                    (tr("Bakteri", "Bacteria"), a.bacteria),
                    (tr("Filtre doluluğu", "Filter load"), a.clog),
                    (tr("Yosun", "Algae"), a.algae),
                    (tr("Kir", "Dirt"), a.dirt),
                ] {
                    u.label(format!("{name}   {:0.0}%", x * 100.));
                }
                u.label(format!("{:0.1} °C", a.temp));
                self.dirty |= u
                    .add(Slider::new(&mut a.heater, 18.0..=31.).text(tr("Isıtıcı", "Heater")))
                    .changed();
                if u.button(tr("%25 su değiştir", "Change 25% water"))
                    .clicked()
                {
                    a.change();
                    self.dirty = true
                }
                if u.button(tr("Dip çekimi", "Siphon gravel")).clicked() {
                    a.dirt *= 0.12;
                    a.food = 0.;
                    self.drops.clear();
                    self.dirty = true
                }
                if u.button(tr("Filtre süngerini yenile", "Replace filter sponge"))
                    .clicked()
                {
                    a.clog = 0.;
                    a.bacteria *= 0.85;
                    self.dirty = true
                }
                if u.button(tr("Camı sürükleyerek sil", "Drag to scrub glass"))
                    .clicked()
                {
                    self.mode = 3;
                    self.tab = 0
                }
                if u.add_enabled(
                    a.last - a.dose > DAY,
                    Button::new(tr("İlaç · günde bir", "Medicine · daily")),
                )
                .clicked()
                {
                    for f in a.fish.iter_mut().filter(|f| f.alive()) {
                        f.health = (f.health + 0.18).min(1.)
                    }
                    a.dose = a.last;
                    self.dirty = true
                }
            }
            3 => {
                let cost = if a.feeder { 5 } else { 40 };
                if u.add_enabled(
                    a.coins >= cost && a.stock <= 23,
                    Button::new(format!("{} +7 · {cost}", tr("Otomatik yem", "Auto feeder"))),
                )
                .clicked()
                {
                    a.feeder = true;
                    a.stock += 7;
                    a.coins -= cost;
                    self.dirty = true
                }
                u.label(format!(
                    "{}  {} {}",
                    tr("Stok", "Stock"),
                    a.stock,
                    tr("gün", "days")
                ));
                for (kind, s) in TYPES.iter().enumerate() {
                    u.separator();
                    if u.add_enabled(
                        a.coins >= s.cost && a.fish.len() < 20,
                        Button::new(format!("{}   ·   {}", label(s.names), s.cost)),
                    )
                    .clicked()
                    {
                        a.coins -= s.cost;
                        self.selected = a.fish.len();
                        self.swim.push(Swim::new(self.selected));
                        a.fish.push(Fish {
                            kind,
                            name: label(s.names).into(),
                            ..Fish::default()
                        });
                        self.dirty = true
                    }
                    facts(u, s)
                }
            }
            4 => {
                for (title, c) in [
                    (tr("Su", "Water"), &mut a.tint),
                    (tr("Işık", "Light"), &mut a.lamp),
                    (tr("Taban", "Bed"), &mut a.bed),
                ] {
                    u.horizontal(|u| {
                        self.dirty |= u.color_edit_button_srgb(c).changed();
                        u.label(title);
                    });
                }
                self.dirty |= u
                    .add(Slider::new(&mut a.volume, 80.0..=300.).suffix(" L"))
                    .changed();
                for (sel, choices) in [
                    (
                        &mut a.scene,
                        [
                            tr("Göl", "Lake"),
                            tr("Nehir", "River"),
                            tr("Alacakaranlık", "Dusk"),
                        ],
                    ),
                    (
                        &mut a.sand,
                        [tr("Kum", "Sand"), tr("Çakıl", "Gravel"), tr("Taş", "Stone")],
                    ),
                    (
                        &mut a.lit,
                        [tr("Açık", "On"), tr("Kapalı", "Off"), tr("Saatli", "Timer")],
                    ),
                ] {
                    u.horizontal_wrapped(|u| {
                        for (i, n) in choices.iter().enumerate() {
                            self.dirty |= u.selectable_value(sel, i, *n).changed()
                        }
                    });
                }
                if a.lit == 2 {
                    self.dirty |= u
                        .add(
                            Slider::new(&mut a.hours, 1.0..=16.)
                                .text(tr("08.00 sonrası saat", "Hours from 08:00")),
                        )
                        .changed()
                }
                u.separator();
                u.heading(tr("Dekor", "Decor"));
                if u.selectable_label(self.mode == 2, tr("Düzenle · sürükle", "Edit · drag"))
                    .clicked()
                {
                    self.mode = if self.mode == 2 { 0 } else { 2 }
                }
                if self.mode == 2
                    && let Some(d) = a.decor.get_mut(self.item)
                {
                    self.dirty |= u
                        .add(Slider::new(&mut d.s, 0.3..=2.2).text(tr("Boy", "Size")))
                        .changed();
                    self.dirty |= u.checkbox(&mut d.flip, tr("Çevir", "Flip")).changed();
                    self.dirty |= u.checkbox(&mut d.front, tr("Önde", "Foreground")).changed();
                    if u.button(tr("Kaldır", "Remove")).clicked() {
                        a.decor.remove(self.item);
                        self.item = 0;
                        self.dirty = true
                    }
                }
                u.horizontal_wrapped(|u| {
                    for (k, n) in [
                        tr("Saz", "Reed"),
                        tr("Ot", "Grass"),
                        tr("Anubias", "Anubias"),
                        tr("Kök", "Wood"),
                        tr("Kaya", "Rock"),
                        tr("Kemer", "Arch"),
                        tr("Amfora", "Amphora"),
                        tr("Kale", "Castle"),
                        tr("Batık", "Wreck"),
                        tr("Sandık", "Chest"),
                        tr("Hava taşı", "Air stone"),
                        tr("Volkan", "Volcano"),
                        tr("Moai", "Moai"),
                        tr("Kabuk", "Shell"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        if u.add_enabled(a.coins >= 5, Button::new(format!("{n} · 5")))
                            .clicked()
                        {
                            a.coins -= 5;
                            self.item = a.decor.len();
                            a.decor.push(Decor {
                                k,
                                x: 0.5,
                                y: 0.82,
                                s: 1.,
                                front: false,
                                flip: false,
                            });
                            self.mode = 2;
                            self.dirty = true
                        }
                    }
                });
            }
            _ => {
                if a.log.is_empty() {
                    u.label(tr("Henüz kayıt yok", "No entries yet"));
                }
                for (stamp, msg) in a.log.iter().rev() {
                    if let Some(dt) = chrono::DateTime::from_timestamp(*stamp as i64, 0) {
                        u.small(
                            dt.with_timezone(&chrono::Local)
                                .format("%d.%m %H:%M")
                                .to_string(),
                        );
                        u.label(msg);
                        u.separator();
                    }
                }
            }
        }
    }
    fn warning(&self) -> &'static str {
        let a = &self.tank;
        if self.error {
            tr("Kayıt başarısız", "Save failed")
        } else if a.fish.iter().any(|f| !f.alive()) {
            tr("Balıklar: ölü balığı çıkar", "Fish: remove dead fish")
        } else if a.clog > 0.8 {
            tr("Filtre süngerini yenile", "Replace filter sponge")
        } else if a.bad() {
            tr(
                "Su değiştir ve dip çekimi yap",
                "Change water and siphon gravel",
            )
        } else if a.fish.iter().any(|f| {
            let s = &TYPES[f.kind];
            a.temp < s.lo || a.temp > s.hi
        }) {
            tr(
                "Isıtıcıyı türlere göre ayarla",
                "Adjust heater to species range",
            )
        } else if a.fish.iter().any(|f| f.hunger > 0.82) {
            tr("Aç balık var · yem ver", "Hungry fish · feed now")
        } else if a.fish.iter().any(|f| f.health < 0.85) {
            tr(
                "Hasta balık · suyu kontrol et ve ilaç ver",
                "Ill fish · check water and medicate",
            )
        } else if a.food > 2. {
            tr("Fazla yem · dip çekimi yap", "Excess food · siphon gravel")
        } else {
            ""
        }
    }
}
fn facts(u: &mut Ui, s: &Species) {
    u.label(format!(
        "{}–{} °C   ·   {} cm   ·   {} {}",
        s.lo,
        s.hi,
        s.cm,
        s.years,
        tr("yıl", "years")
    ));
    if s.school {
        u.small(tr("Sürü · en az 5", "School · at least 5"));
    }
}
fn tabs() -> [&'static str; 5] {
    [
        tr("Balıklar", "Fish"),
        tr("Su", "Water"),
        tr("Mağaza", "Shop"),
        tr("Tasarım", "Design"),
        tr("Günlük", "Log"),
    ]
}
impl eframe::App for App {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.persist()
    }
    fn update(&mut self, c: &Context, _: &mut eframe::Frame) {
        let now = common::now();
        self.tank.advance(now);
        let dt = c.input(|i| i.stable_dt.min(0.1));
        self.time += dt;
        self.motion(dt);
        if c.input(|i| i.key_pressed(Key::Escape)) {
            self.tab = 0;
            self.mode = 0
        }
        let glass = || {
            Frame::new()
                .fill(C::from_rgba_unmultiplied(6, 26, 37, 230))
                .inner_margin(12)
                .corner_radius(16)
        };
        CentralPanel::default().frame(Frame::NONE).show(c, |u| {
            let r = u.max_rect();
            let mut water = r;
            water.max.y -= 68.;
            if self.tab > 0 {
                water.max.x -= 282.
            }
            let res = u.allocate_rect(water, Sense::click_and_drag());
            let mut scene = r;
            if self.tab > 0 {
                scene.max.x -= 272.;
                u.painter().rect_filled(r, 0, rgb([5, 30, 42]));
            }
            self.interact(&res, scene);
            self.paint(&u.painter().with_clip_rect(scene), scene);
            let warning = self.warning();
            let status = if self.mode == 1 && warning.is_empty() {
                tr("Suya tıkla · yem bırak", "Click water to drop food").to_owned()
            } else if warning.is_empty() {
                format!(
                    "{:0.1} °C    /    {:0.1} mg/L O₂",
                    self.tank.temp, self.tank.oxygen
                )
            } else {
                warning.into()
            };
            let status_pos = r.min
                + vec2(
                    26.,
                    if self.tank.fish.iter().any(|f| !f.alive()) {
                        r.height() - 0.14 * r.height() - 18.
                    } else {
                        43.
                    },
                );
            let galley =
                u.painter()
                    .layout_no_wrap(status.clone(), FontId::proportional(16.), C::WHITE);
            u.painter().rect_filled(
                Rect::from_min_size(
                    status_pos - vec2(10., 15.),
                    vec2(galley.size().x + 20., 30.),
                ),
                12,
                C::from_black_alpha(108),
            );
            u.painter().text(
                status_pos,
                Align2::LEFT_CENTER,
                status,
                FontId::proportional(16.),
                if warning.is_empty() {
                    C::WHITE
                } else {
                    C::GOLD
                },
            );
        });
        if self.tab > 0 {
            Area::new(Id::new("panel"))
                .movable(false)
                .anchor(Align2::RIGHT_TOP, [-10., 12.])
                .show(c, |u| {
                    glass().show(u, |u| {
                        u.set_width(244.);
                        ScrollArea::vertical()
                            .max_height(c.screen_rect().height() - 122.)
                            .show(u, |u| self.panel(u));
                    });
                });
        }
        Area::new(Id::new("bar"))
            .movable(false)
            .anchor(Align2::CENTER_BOTTOM, [0., -12.])
            .show(c, |u| {
                glass().show(u, |u| {
                    u.horizontal(|u| {
                        let (icon, _) = u.allocate_exact_size(vec2(22., 22.), Sense::hover());
                        let p = icon.center();
                        let ink = rgb([107, 225, 207]);
                        u.painter()
                            .add(Shape::ellipse_filled(p, vec2(7., 4.5), ink));
                        u.painter().add(Shape::convex_polygon(
                            vec![p + vec2(-5., 0.), p + vec2(-11., -5.), p + vec2(-11., 5.)],
                            ink,
                            Stroke::NONE,
                        ));
                        u.painter().circle_filled(p + vec2(3., -1.), 1.3, C::BLACK);
                        if u.selectable_label(self.mode == 1, tr("Yem ver", "Feed"))
                            .clicked()
                        {
                            self.mode = if self.mode == 1 { 0 } else { 1 }
                        }
                        if self.mode == 1 {
                            for (i, n) in [
                                tr("Pul", "Flake"),
                                tr("Pelet", "Pellet"),
                                tr("Donmuş", "Frozen"),
                            ]
                            .iter()
                            .enumerate()
                            {
                                u.selectable_value(&mut self.meal, i, *n);
                            }
                        }
                        if self.mode >= 2 && u.button(tr("Bitti", "Done")).clicked() {
                            self.mode = 0
                        }
                        u.separator();
                        for (i, n) in tabs().iter().enumerate() {
                            if u.selectable_label(self.tab == i + 1, *n).clicked() {
                                self.tab = if self.tab == i + 1 { 0 } else { i + 1 };
                                self.mode = 0
                            }
                        }
                    });
                });
            });
        if (self.dirty && !c.input(|i| i.pointer.primary_down()))
            || now - self.saved >= 10.
            || now < self.saved
        {
            self.persist()
        }
        common::animate(c, 30.)
    }
}
pub fn open() -> common::Result<()> {
    let title = tr("Akvaryum", "Aquarium");
    let Some(_lock) = common::only_one("aquarium", title)? else {
        return Ok(());
    };
    let mut tank: Tank = common::load(FILE).unwrap_or_default();
    tank.fish.retain(|f| f.kind < TYPES.len());
    tank.scene = tank.scene.min(2);
    tank.volume = tank.volume.clamp(80., 300.);
    tank.offset = chrono::Local::now().offset().local_minus_utc() as f64;
    let now = common::now();
    let away = tank.last > 0. && now - tank.last > 3600.;
    tank.advance(now);
    if away {
        tank.record(tr("Tekrar hoş geldin", "Welcome back").into())
    }
    let tab = if away { 5 } else { 0 };
    let size = [1100., 720.];
    #[cfg(debug_assertions)]
    let (tab, size) = {
        let view = std::env::var("REMINOTE_VIEW").unwrap_or_default();
        (
            view.trim_start_matches("min")
                .parse::<usize>()
                .unwrap_or(tab)
                .min(5),
            if view.starts_with("min") {
                [760., 520.]
            } else {
                size
            },
        )
    };
    common::show(
        common::window(title, size).with_min_inner_size([760., 520.]),
        move |cc| {
            let mut visuals = Visuals::dark();
            visuals.override_text_color = Some(rgb([218, 239, 243]));
            visuals.widgets.inactive.bg_fill = rgb([24, 63, 76]);
            cc.egui_ctx.set_visuals(visuals);
            App {
                swim: (0..tank.fish.len()).map(Swim::new).collect(),
                tank,
                drops: vec![],
                tab,
                selected: 0,
                item: 0,
                mode: 0,
                meal: 0,
                time: 0.,
                saved: now,
                dirty: true,
                tap: None,
                clean: vec![],
                error: false,
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn start() -> Tank {
        Tank {
            last: DAY,
            ..Tank::default()
        }
    }
    #[test]
    fn fasting() {
        let mut a = start();
        for f in &mut a.fish {
            f.eat(1.);
        }
        a.advance(2. * DAY);
        assert!(a.fish[0].hunger > 0.99);
        a.advance(2.95 * DAY);
        assert_eq!(a.fish[0].health, 1.);
        a.advance(6.5 * DAY);
        assert!(a.fish[0].alive());
        assert!(!a.fish[2].alive());
        a.advance(8. * DAY);
        assert!(a.fish.iter().all(|f| !f.alive()));
        assert_eq!(a.fish.len(), 3);
        assert!(a.log.iter().any(|(_, s)| s.contains("Limon")))
    }
    #[test]
    fn clocks() {
        let mut a = start();
        a.advance(0.);
        assert_eq!(a.last, DAY);
        a.advance(1000. * DAY);
        assert_eq!(a.last, 1000. * DAY);
        assert!(a.fish[0].age < 151.);
        assert!(a.oxygen.is_finite())
    }
    #[test]
    fn filter() {
        let mut a = start();
        a.food = 10.;
        a.advance(1.2 * DAY);
        assert!(a.ammonia > 0.25 && a.nitrite > 0. && a.nitrate > 4. && a.bacteria > 0.55);
        let before = a.ammonia;
        a.change();
        assert_eq!(a.ammonia, before * 0.75)
    }
    #[test]
    fn feeder() {
        let mut a = start();
        a.feeder = true;
        a.stock = 3;
        a.advance(4. * DAY);
        assert_eq!(a.stock, 0);
        assert!(a.coins > 120);
        assert!(a.fish[0].hunger < 0.01);
        a.advance(5. * DAY);
        assert!(a.fish[0].hunger > 0.98)
    }
    #[test]
    fn environment() {
        let mut a = start();
        let mut b = start();
        a.heater = 31.;
        a.lit = 1;
        a.advance(DAY * 2.);
        b.advance(DAY * 2.);
        assert!(a.temp > 30. && a.algae < b.algae && a.fish[0].health < b.fish[0].health)
    }
    #[test]
    fn leftovers() {
        let mut f = Fish::default();
        let excess = f.eat(0.8);
        assert!((excess - 0.38).abs() < 0.001);
        assert_eq!(f.hunger, 0.);
        let mut a = start();
        let mut b = start();
        a.fish[0].health = 0.;
        a.advance(1.5 * DAY);
        b.advance(1.5 * DAY);
        assert!(a.ammonia > b.ammonia && a.oxygen < b.oxygen)
    }
    #[test]
    fn persistence() {
        let a: Tank = serde_json::from_str("{}").unwrap();
        let b: Tank = serde_json::from_slice(&serde_json::to_vec(&a).unwrap()).unwrap();
        assert_eq!(b.fish.len(), 3);
        assert_eq!(b.decor.len(), 7)
    }
}
