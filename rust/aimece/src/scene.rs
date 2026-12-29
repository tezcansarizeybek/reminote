//! Şirketin gökdelen kesiti. En üstte dinlenme odası, altında CTO, yöneticiler ve çalışanlar bulunur.
//! Herkesin kendi renginde bir odası vardır. Sahne durum üretmez, yalnızca koordinatörün kaydını çizer.
use crate::{
    model::{Agent, AgentSettings, Avatar, Level, Seat, Session, Stage, Status},
    office::Talk,
};
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};
use std::collections::HashMap;

pub const SKINS: [u32; 6] = [0xf3c7a5, 0xf8d6bb, 0xd99f7c, 0xe9b592, 0xa9714f, 0x7a4c38];
pub const HAIRS: [u32; 7] = [
    0x2c2530, 0x7a4030, 0x1f2030, 0x5d3c2e, 0xd2a55a, 0xa7a7b2, 0xb8502f,
];
/// Kişinin rengi: kıyafeti, odası, masadaki adı ve konuşma balonu bu rengi taşır.
pub const COLORS: [u32; 16] = [
    0x14a08c, 0xe0583f, 0x3f74e8, 0x9a55d6, 0xe39a12, 0xdb4b83, 0x6d9c2f, 0x1c95c9, 0xb06f36,
    0x6358d8, 0x0f7f5f, 0xc23b5a, 0x4a5f8f, 0xc05bc4, 0x8a8420, 0x2f6f86,
];

const CELL: Vec2 = vec2(178.0, 204.0);
const BODY: f32 = 1.18;
const SLAB: f32 = 9.0;
/// Sol taraftaki kat adı sütunu ve sağdaki asansör boşluğu.
const SIDE: f32 = 112.0;
const SHAFT: f32 = 46.0;
/// Odanın altındaki ad etiketi.
const LABEL: f32 = 44.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Selection {
    Agent(Agent),
    Table,
    Board,
}

/// Çizim için gereken kayıtlar.
pub struct Cast<'a> {
    pub session: &'a Session,
    pub org: &'a [Seat],
    pub settings: &'a [AgentSettings],
    pub live: &'a HashMap<Agent, String>,
    pub talks: &'a HashMap<Agent, Talk>,
    pub dark: bool,
}

/// Kişiden kişiye uçan kâğıt: görev aşağı, teslim yukarı gider.
struct Flight {
    from: Agent,
    to: Option<Agent>,
    start: f32,
}

#[derive(Default)]
pub struct Scene {
    zoom: f32,
    pan: Vec2,
    positions: HashMap<Agent, Pos2>,
    messages_seen: Option<usize>,
    message_session: i64,
    flights: Vec<Flight>,
    /// Son durum ve değiştiği an. Bitti işareti bu anda belirir.
    moods: HashMap<Agent, (Status, f32)>,
    lift: f32,
    lift_floor: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Lounge,
    Office(Level),
}
struct Floor {
    kind: Kind,
    label: String,
    people: Vec<Agent>,
    top: f32,
}
struct Tower {
    floors: Vec<Floor>,
    width: f32,
    height: f32,
}
impl Tower {
    fn new(org: &[Seat], columns: usize) -> Self {
        let mut floors = vec![(Kind::Lounge, "Dinlenme\nodası".to_owned(), Vec::new())];
        for level in Level::CHAIN {
            // Aynı yöneticinin ekibi yan yana oturur.
            let mut people: Vec<&Seat> = org.iter().filter(|s| s.level == level).collect();
            people.sort_by_key(|s| (s.reports_to, s.agent));
            for group in people.chunks(columns) {
                let label = match level {
                    Level::Director => "Bölge\nyöneticileri",
                    Level::Lead => "Alt bölge\nyöneticileri",
                    Level::Worker => "Çalışanlar",
                    _ => "CTO",
                };
                floors.push((
                    Kind::Office(level),
                    label.to_owned(),
                    group.iter().map(|s| s.agent).collect(),
                ));
            }
        }
        let height = floors.len() as f32 * (CELL.y + SLAB) + SLAB;
        Self {
            floors: floors
                .into_iter()
                .enumerate()
                .map(|(i, (kind, label, people))| Floor {
                    kind,
                    label,
                    people,
                    top: SLAB + i as f32 * (CELL.y + SLAB),
                })
                .collect(),
            width: SIDE + columns as f32 * CELL.x + SHAFT,
            height,
        }
    }
    /// Pencereye sığan en büyük ölçeği arar, yakın sonuçlar arasında en ince uzun kuleyi seçer.
    fn fit(org: &[Seat], area: Vec2) -> (Self, f32) {
        let options: Vec<_> = (3..=14)
            .map(|columns| {
                let tower = Self::new(org, columns);
                let scale = (area.x / (tower.width + 70.0)).min(area.y / (tower.height + 130.0));
                (tower, scale)
            })
            .collect();
        let best = options.iter().map(|(_, scale)| *scale).fold(0.0, f32::max);
        options
            .into_iter()
            .find(|(_, scale)| *scale >= best * 0.9)
            .unwrap_or_else(|| (Self::new(org, 4), 1.0))
    }
    fn inner(&self) -> f32 {
        self.width - SIDE - SHAFT
    }
    /// Kişinin odası. CTO solda oturur, aynı katın gerisi toplantı odasıdır.
    fn room(&self, floor: &Floor, slot: usize) -> Rect {
        let (left, width) = if floor.kind == Kind::Office(Level::Cto) {
            (SIDE, CELL.x)
        } else {
            let width = self.inner() / floor.people.len().max(1) as f32;
            (SIDE + slot as f32 * width, width)
        };
        Rect::from_min_size(pos2(left, floor.top), vec2(width, CELL.y))
    }
    fn desk(&self, floor: &Floor, slot: usize) -> Pos2 {
        let room = self.room(floor, slot);
        pos2(room.center().x, room.bottom() - LABEL - 8.0)
    }
    fn meeting_room(&self) -> Option<Rect> {
        let floor = self
            .floors
            .iter()
            .find(|f| f.kind == Kind::Office(Level::Cto))?;
        Some(Rect::from_min_max(
            pos2(SIDE + CELL.x, floor.top),
            pos2(self.width - SHAFT, floor.top + CELL.y),
        ))
    }
    fn meeting(&self, slot: usize, count: usize) -> Option<Pos2> {
        let room = self.meeting_room()?;
        let width = room.width() - 40.0;
        let gap = (width / count.max(1) as f32).min(76.0);
        let start = room.center().x - gap * count as f32 * 0.5;
        Some(pos2(
            start + (slot as f32 + 0.5) * gap,
            room.bottom() - LABEL - 8.0,
        ))
    }
}

/// Dinlenme odasının köşeleri. Her köşede iki kişi birlikte vakit geçirir.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Corner {
    Coffee,
    PingPong,
    Arcade,
    Sofa,
    Chess,
}
impl Corner {
    const ALL: [Self; 5] = [
        Self::Coffee,
        Self::PingPong,
        Self::Arcade,
        Self::Sofa,
        Self::Chess,
    ];
    /// İki kişinin köşe ortasına uzaklığı.
    fn reach(self) -> f32 {
        match self {
            Self::Coffee => 34.0,
            Self::PingPong => 66.0,
            Self::Arcade => 36.0,
            Self::Sofa => 27.0,
            Self::Chess => 44.0,
        }
    }
}
/// Dinlenen kişinin yeri: köşesi ve yanı. Köşelere sığmayanlar arkada ayakta sohbet eder.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Spot {
    at: Pos2,
    corner: Option<(usize, usize)>,
}
/// Köşelerin değişme aralığı. Kimse bütün gün aynı oyunda kalmaz.
const TURN: f32 = 50.0;

impl Tower {
    fn corners(&self) -> usize {
        (self.inner() / CELL.x).round() as usize
    }
    fn corner(&self, index: usize) -> (Corner, Pos2) {
        let floor = &self.floors[0];
        (
            Corner::ALL[index % Corner::ALL.len()],
            pos2(
                SIDE + (index as f32 + 0.5) * CELL.x,
                floor.top + CELL.y - 26.0,
            ),
        )
    }
    /// Kadrodaki sıraya göre sabit yer. `turn` arttıkça ikililer yandaki köşeye geçer.
    fn lounge(&self, slot: usize, count: usize, turn: usize) -> Spot {
        let corners = self.corners();
        if slot < corners * 2 {
            let index = (slot / 2 + turn) % corners;
            let side = slot % 2;
            let (corner, at) = self.corner(index);
            let away = corner.reach() * if side == 0 { -1.0 } else { 1.0 };
            return Spot {
                at: at + vec2(away, 0.0),
                corner: Some((index, side)),
            };
        }
        let behind = (count - corners * 2).max(1) as f32;
        let place = (slot - corners * 2) as f32 + 0.5;
        Spot {
            at: pos2(
                SIDE + self.inner() * place / behind,
                self.floors[0].top + CELL.y - 46.0,
            ),
            corner: None,
        }
    }
}
/// İşi olmayan veya sırasını bekleyen kişi dinlenme odasındadır.
fn rests(status: Status) -> bool {
    status.group() == 2 || matches!(status, Status::Queued | Status::Waiting | Status::Offline)
}

#[derive(Clone, Copy)]
struct View {
    origin: Pos2,
    scale: f32,
}
impl View {
    fn at(self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }
    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(pos2(x, y)), vec2(w, h) * self.scale)
    }
    fn map(self, rect: Rect) -> Rect {
        Rect::from_min_max(self.at(rect.min), self.at(rect.max))
    }
}

pub fn rgb(code: u32) -> Color32 {
    Color32::from_rgb((code >> 16) as u8, (code >> 8) as u8, code as u8)
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}
fn gradient(p: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}
pub fn status_color(group: usize) -> Color32 {
    rgb([0x0f9d6c, 0xd08312, 0x8a95ad, 0xd64545, 0xb3bccd][group])
}
pub fn level_color(level: Level) -> u32 {
    match level {
        Level::Cto => 0xb87a00,
        Level::Director => 0x0f8a6a,
        Level::Lead => 0x2f6fd0,
        _ => 0x5d6a88,
    }
}
/// Kişinin rengi ve beyaz üstünde okunan koyu hâli.
pub fn identity(agent: Agent) -> Color32 {
    rgb(COLORS[usize::from(look(agent).jacket) % COLORS.len()])
}
pub fn ink_of(agent: Agent) -> Color32 {
    mix(identity(agent), rgb(0x10182e), 0.32)
}

/// Model etiketinin kısa adı ve sağlayıcı rengi.
pub fn brand(label: &str) -> (String, Color32) {
    let (provider, model) = label.split_once(" · ").unwrap_or((label, ""));
    let short = model.rsplit('/').next().unwrap_or(model);
    let (name, color) = match (provider, model) {
        ("Claude Code", _) => ("Claude", 0xc8623f),
        ("Kademe sırası", _) => return ("Demo".into(), rgb(0x66728f)),
        ("Codex", _) => ("Codex", 0x3a4256),
        ("Antigravity", _) => ("Antigravity", 0x1b87b8),
        (_, m) if m.starts_with("nvidia/") || m.starts_with("Nvidia") => ("Nvidia", 0x4c8a00),
        (_, m) if m.starts_with("ollama/") || m.starts_with("yerel") => ("Yerel", 0x8a6a2f),
        ("OpenCode", m) if m.starts_with("opencode/") => ("Ücretsiz", 0x7a55d8),
        (other, _) => (other, 0x66728f),
    };
    let text = if short.is_empty() {
        name.to_owned()
    } else {
        format!("{name} · {short}")
    };
    (text, rgb(color))
}

pub fn look(agent: Agent) -> Avatar {
    let i = agent.index();
    Avatar {
        skin: ((i * 5 + i / 6) % SKINS.len()) as u8,
        hair: ((i * 3 + i / 7) % HAIRS.len()) as u8,
        style: ((i + i / 5) % 4) as u8,
        jacket: (i % COLORS.len()) as u8,
        accessory: [0, 2, 3, 0, 4, 2, 0][(i + i / 16) % 7],
    }
}

/// Karakterin o anki hareketi. Boştayken de nefes alır, göz kırpar ve etrafa bakar.
#[derive(Clone, Copy, Default)]
pub struct Pose {
    breath: f32,
    blink: bool,
    typing: f32,
    walk: f32,
    gaze: f32,
    sip: f32,
    /// Sol ve sağ kolun kalkıklığı, 0 aşağıda 1 omuz hizasında.
    lift: [f32; 2],
    hold: Hold,
    /// Sırtı dönük: bilgisayar veya oyun makinesi başında.
    back: bool,
    /// Ofis koltuğunda oturuyor, oyun makinesinde ayakta durur.
    chair: bool,
}
/// Elde tutulan eşya.
#[derive(Clone, Copy, Default, PartialEq)]
enum Hold {
    #[default]
    Nothing,
    Cup,
    /// Raketi hangi elin tuttuğu.
    Paddle(usize),
}
impl Pose {
    /// Bilgisayar başında iki elle yazar, arada durup ekrana bakar ve kahvesinden içer.
    fn work(time: f32, seed: usize) -> Self {
        let mut pose = Self::idle(time, seed, false);
        let beat = (time + seed as f32 * 1.9).rem_euclid(11.0);
        pose.back = true;
        pose.chair = true;
        pose.gaze = (time * 0.7 + seed as f32).sin();
        if beat < 8.4 {
            pose.typing = (time * 15.0 + seed as f32).sin();
        } else {
            let t = (beat - 8.4) / 2.6;
            pose.lift[1] = (t * std::f32::consts::PI).sin().max(0.0);
        }
        pose
    }
    /// Dinlenme köşesindeki hareket. Eşi yoksa oyun yerine çayını içer.
    fn rest(time: f32, seed: usize, corner: Option<(Corner, usize)>, paired: bool) -> Self {
        let mut pose = Self::idle(time, seed, false);
        let inward = |side: usize| if side == 0 { 1.0 } else { -1.0 };
        match corner {
            Some((Corner::PingPong, side)) if paired => {
                // Top kendi tarafına gelince raket kalkar.
                let near = if side == 0 {
                    1.0 - ball(time)
                } else {
                    ball(time)
                };
                let hand = 1 - side;
                pose.lift[hand] = 0.35 + ((near - 0.7) / 0.3).clamp(0.0, 1.0) * 0.55;
                pose.hold = Hold::Paddle(hand);
                pose.gaze = inward(side);
                pose.walk = (time * 5.0 + seed as f32).sin() * 0.4;
            }
            Some((Corner::Arcade, _)) => {
                pose.back = true;
                pose.typing = (time * 9.0 + seed as f32).sin() * (time * 1.3).sin().signum();
            }
            Some((Corner::Chess, side)) if paired => {
                let turn = (time / 3.0) as usize % 2;
                let step = (time / 3.0).fract();
                pose.gaze = inward(side) * 0.8;
                if turn == side {
                    pose.lift[1 - side] = (step * std::f32::consts::PI).sin().max(0.0) * 0.45;
                }
            }
            place => {
                pose = pose.coffee(time, seed);
                pose.hold = Hold::Cup;
                if let Some((_, side)) = place {
                    pose.gaze = (pose.gaze + inward(side)).clamp(-1.0, 1.0);
                }
            }
        }
        pose
    }
    pub fn idle(time: f32, seed: usize, reduced: bool) -> Self {
        if reduced {
            return Self::default();
        }
        let shift = seed as f32 * 1.37;
        Self {
            breath: (time * 1.7 + shift).sin() * 0.5 + 0.5,
            blink: (time + shift * 2.1).rem_euclid(4.3) < 0.13,
            gaze: ((time * 0.45 + shift).sin() * 2.4).clamp(-1.0, 1.0),
            ..Self::default()
        }
    }
    /// Toplantıda oturan kişi. Söz alan elleriyle anlatır.
    pub fn talk(time: f32, seed: usize, talks: bool) -> Self {
        let mut pose = Self::idle(time, seed, false);
        if talks {
            pose.typing = (time * 5.0).sin() * 2.2;
            pose.gaze = (time * 0.9).sin();
        } else if seed.is_multiple_of(2) {
            pose = pose.coffee(time, seed);
        }
        pose
    }
    /// Bekleyen kişi arada kahvesinden içer.
    fn coffee(mut self, time: f32, seed: usize) -> Self {
        let step = (time + seed as f32 * 2.3).rem_euclid(9.0);
        self.sip = (1.0 - (step - 1.5).abs() / 1.5).clamp(0.0, 1.0);
        self.sip = self.sip * self.sip * (3.0 - 2.0 * self.sip);
        self
    }
}

/// Masa tenisi topunun yeri: 0 solda, 1 sağda.
fn ball(time: f32) -> f32 {
    1.0 - ((time * 0.85).fract() * 2.0 - 1.0).abs()
}
/// Omuzdan ele uzanan kol.
fn arm(
    p: &Painter,
    from: Pos2,
    elbow: Pos2,
    hand: Pos2,
    scale: f32,
    sleeve: Color32,
    skin: Color32,
) {
    let line = Stroke::new(7.6 * scale, sleeve);
    p.line_segment([from, elbow], line);
    p.line_segment([elbow, hand], line);
    for joint in [from, elbow] {
        p.circle_filled(joint, 3.8 * scale, sleeve);
    }
    p.circle_filled(hand, 4.0 * scale, skin);
}

/// Koltuğunda sırtı dönük oturan kişi. Elleri önündeki masaya uzanır.
fn seated_back(p: &Painter, foot: Pos2, scale: f32, look: Avatar, pose: Pose) {
    let pick = |colors: &[u32], index: u8| rgb(colors[usize::from(index) % colors.len()]);
    let jacket = pick(&COLORS, look.jacket);
    let shade = mix(jacket, Color32::BLACK, 0.2);
    let (skin, hair) = (pick(&SKINS, look.skin), pick(&HAIRS, look.hair));
    let rise = pose.breath * 1.4;
    let at = |x: f32, y: f32| foot + vec2(x, y) * scale;
    let block = |x: f32, y: f32, w: f32, h: f32, round: f32, color: Color32| {
        p.rect_filled(
            Rect::from_min_size(at(x, y), vec2(w, h) * scale),
            round * scale,
            color,
        );
    };
    let ball = |x: f32, y: f32, r: f32, color: Color32| {
        p.circle_filled(at(x, y), r * scale, color);
    };
    p.add(Shape::ellipse_filled(
        at(0.0, 1.0),
        vec2(20.0, 4.5) * scale,
        Color32::from_black_alpha(60),
    ));
    if !pose.chair {
        for x in [-9.0, 1.0] {
            block(x, -26.0, 8.0, 24.0, 3.0, rgb(0x2f3854));
            block(x - 0.5, -4.0, 9.0, 5.0, 2.5, rgb(0xe8e4e2));
        }
    }
    for (side, index) in [(-1.0, 0), (1.0, 1)] {
        let press = pose.typing * side * 2.6;
        let up = pose.lift[index];
        let hand = at(
            side * (17.0 - up * 9.0),
            -40.0 - press.max(0.0) - rise * 0.3 - up * 20.0,
        );
        let elbow = at(side * 21.0, -36.0 - rise * 0.5 + press * 0.3);
        arm(
            p,
            at(side * 11.5, -48.0 - rise),
            elbow,
            hand,
            scale,
            shade,
            skin,
        );
        if up > 0.15 {
            let cup = Rect::from_center_size(hand - vec2(0.0, 4.0) * scale, vec2(8.0, 8.0) * scale);
            p.rect_filled(cup, 2.0 * scale, Color32::WHITE);
        }
    }
    block(-13.0, -53.0 - rise, 26.0, 33.0 + rise, 8.0, jacket);
    let head = -66.0 - rise;
    let turn = pose.gaze * 1.4;
    block(
        -4.0,
        -58.0 - rise,
        8.0,
        9.0,
        3.0,
        mix(skin, Color32::BLACK, 0.12),
    );
    ball(-12.2 + turn, head + 1.5, 2.8, skin);
    ball(12.2 + turn, head + 1.5, 2.8, skin);
    if look.style % 5 == 4 {
        ball(turn * 0.5, head, 12.8, skin);
    } else {
        ball(turn * 0.5, head - 0.6, 13.4, hair);
        match look.style % 5 {
            1 => block(-13.0, head, 26.0, 21.0, 9.0, hair),
            2 => ball(turn, head - 15.0, 6.0, hair),
            3 => {
                for i in 0..7 {
                    let angle = std::f32::consts::PI * (1.0 + i as f32 / 6.0);
                    ball(angle.cos() * 11.5, head + angle.sin() * 11.0, 4.8, hair);
                }
            }
            _ => {}
        }
    }
    headwear(p, foot, scale, head, look.accessory);
    if !pose.chair {
        return;
    }
    // Koltuk sırtı gövdenin altını kapatır.
    let chair = rgb(0x39425f);
    block(-2.5, -20.0, 5.0, 17.0, 1.0, rgb(0x7c879f));
    block(-14.0, -5.0, 28.0, 4.0, 2.0, rgb(0x5a6480));
    for x in [-12.0, 0.0, 12.0] {
        ball(x, -0.5, 2.4, rgb(0x2a3350));
    }
    block(-17.0, -42.0, 34.0, 27.0, 7.0, chair);
    block(
        -13.0,
        -38.0,
        26.0,
        19.0,
        5.0,
        mix(chair, Color32::WHITE, 0.12),
    );
}
/// Önden ve arkadan aynı görünen kulaklık ve şapka.
fn headwear(p: &Painter, foot: Pos2, scale: f32, head: f32, accessory: u8) {
    let at = |x: f32, y: f32| foot + vec2(x, y) * scale;
    let block = |x: f32, y: f32, w: f32, h: f32, round: f32, color: Color32| {
        p.rect_filled(
            Rect::from_min_size(at(x, y), vec2(w, h) * scale),
            round * scale,
            color,
        );
    };
    let dark = rgb(0x39415c);
    match accessory % 5 {
        3 => {
            let band: Vec<_> = (0..=14)
                .map(|i| {
                    let angle = std::f32::consts::PI * (1.0 + i as f32 / 14.0);
                    at(angle.cos() * 14.6, head + angle.sin() * 15.0)
                })
                .collect();
            p.add(Shape::line(band, Stroke::new(2.4 * scale, dark)));
            block(-16.5, head - 3.5, 5.5, 9.5, 2.5, dark);
            block(11.0, head - 3.5, 5.5, 9.5, 2.5, dark);
        }
        4 => {
            block(-9.0, head - 20.0, 18.0, 12.0, 4.0, dark);
            block(-16.0, head - 10.5, 32.0, 3.6, 1.8, dark);
            block(-9.0, head - 12.5, 18.0, 2.4, 0.0, rgb(0xc89b52));
        }
        _ => {}
    }
}

/// Ayak noktasından yukarı çizilen karakter. Ayarlardaki önizleme de bunu kullanır.
pub fn figure(p: &Painter, foot: Pos2, scale: f32, look: Avatar, pose: Pose) {
    if pose.back {
        return seated_back(p, foot, scale, look, pose);
    }
    let pick = |colors: &[u32], index: u8| rgb(colors[usize::from(index) % colors.len()]);
    let jacket = pick(&COLORS, look.jacket);
    let shade = mix(jacket, Color32::BLACK, 0.2);
    let skin = pick(&SKINS, look.skin);
    let hair = pick(&HAIRS, look.hair);
    let rise = pose.breath * 1.8;
    let at = |x: f32, y: f32| foot + vec2(x, y) * scale;
    let block = |x: f32, y: f32, w: f32, h: f32, round: f32, color: Color32| {
        p.rect_filled(
            Rect::from_min_size(at(x, y), vec2(w, h) * scale),
            round * scale,
            color,
        );
    };
    let ball = |x: f32, y: f32, r: f32, color: Color32| {
        p.circle_filled(at(x, y), r * scale, color);
    };
    p.add(Shape::ellipse_filled(
        at(0.0, 0.0),
        vec2(17.0, 4.0) * scale,
        Color32::from_black_alpha(60),
    ));
    let step = pose.walk * 3.0;
    let trousers = rgb(0x2f3854);
    block(-9.0, -26.0, 8.0, 24.0 - step.max(0.0), 3.0, trousers);
    block(1.0, -26.0, 8.0, 24.0 + step.min(0.0), 3.0, trousers);
    block(-11.0, -4.0 - step.max(0.0), 10.0, 5.0, 2.5, rgb(0xe8e4e2));
    block(1.0, -4.0 + step.min(0.0), 10.0, 5.0, 2.5, rgb(0xe8e4e2));

    // Göğüs nefesle hafifçe genişler, baş onunla birlikte yükselir.
    let wide = 13.5 + pose.breath * 0.7;
    let head = -66.0 - rise;
    if look.style % 5 == 1 {
        block(-14.0, head - 6.0, 28.0, 30.0, 10.0, hair);
    }
    let hand = pose.typing * 1.8;
    block(
        -wide - 4.5,
        -50.0 - rise,
        8.0,
        if pose.lift[0] > 0.0 {
            8.0
        } else {
            24.0 - pose.sip * 10.0
        },
        4.0,
        shade,
    );
    let right = if pose.lift[1] > 0.0 { 8.0 } else { 24.0 };
    block(wide - 3.5, -50.0 - rise, 8.0, right, 4.0, shade);
    if pose.lift[0] <= 0.0 {
        ball(
            -wide - 0.5 + pose.sip * 9.0,
            -26.0 + hand - rise * 0.4 - pose.sip * 27.0,
            3.8,
            skin,
        );
    }
    if pose.lift[1] <= 0.0 {
        ball(wide + 0.5, -26.0 - hand - rise * 0.4, 3.8, skin);
    }
    block(-wide, -53.0 - rise, wide * 2.0, 31.0 + rise, 8.0, jacket);
    block(
        -4.0,
        -58.0 - rise,
        8.0,
        9.0,
        3.0,
        mix(skin, Color32::BLACK, 0.12),
    );

    ball(-12.4, head + 1.0, 2.8, skin);
    ball(12.4, head + 1.0, 2.8, skin);
    ball(0.0, head, 12.6, skin);
    if look.style % 5 != 4 {
        let mut cap = Vec::new();
        for i in 0..=16 {
            let angle = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
            cap.push(at(angle.cos() * 13.6, head - 1.5 + angle.sin() * 13.4));
        }
        p.add(Shape::convex_polygon(cap, hair, Stroke::NONE));
        block(-13.6, head - 4.0, 4.0, 8.0, 2.0, hair);
        block(9.6, head - 4.0, 4.0, 8.0, 2.0, hair);
        match look.style % 5 {
            2 => ball(0.0, head - 16.0, 6.0, hair),
            3 => {
                for (x, y) in [
                    (-11.0, -8.0),
                    (-6.0, -13.0),
                    (1.0, -14.5),
                    (7.5, -12.0),
                    (11.5, -6.5),
                ] {
                    ball(x, head + y, 5.0, hair);
                }
            }
            _ => {}
        }
    }
    let ink = rgb(0x2b2533);
    for x in [-4.6, 4.6] {
        if pose.blink {
            block(x - 2.0, head + 1.6, 4.0, 1.1, 0.5, ink);
        } else {
            ball(x + pose.gaze * 1.5, head + 1.8, 1.7, ink);
        }
    }
    block(
        -2.6,
        head + 7.0,
        5.2,
        1.4,
        0.7,
        mix(skin, rgb(0x8a2f33), 0.55),
    );
    match look.accessory % 5 {
        1 => {
            p.add(Shape::convex_polygon(
                vec![
                    at(-6.0, -53.0 - rise),
                    at(6.0, -53.0 - rise),
                    at(0.0, -38.0),
                ],
                rgb(0xf4f1ec),
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                vec![
                    at(-1.8, -52.0 - rise),
                    at(1.8, -52.0 - rise),
                    at(2.8, -36.0),
                    at(0.0, -32.0),
                    at(-2.8, -36.0),
                ],
                rgb(0xc23f4d),
                Stroke::NONE,
            ));
        }
        2 => {
            let line = Stroke::new(1.3 * scale, ink);
            for x in [-4.8, 4.8] {
                p.circle_stroke(at(x, head + 1.8), 3.9 * scale, line);
            }
            p.line_segment([at(-1.0, head + 1.6), at(1.0, head + 1.6)], line);
        }
        _ => {}
    }
    headwear(p, foot, scale, head, look.accessory);
    for (index, side) in [(0, -1.0), (1, 1.0)] {
        let up = pose.lift[index];
        if up <= 0.0 {
            continue;
        }
        let shoulder = at(side * (wide - 1.0), -47.0 - rise);
        let elbow = at(side * (wide + 6.0), -38.0 - rise - up * 4.0);
        let hand = at(side * (wide + 5.0 + up * 11.0), -31.0 - rise - up * 23.0);
        arm(p, shoulder, elbow, hand, scale, shade, skin);
        if pose.hold == Hold::Paddle(index) {
            let grip = hand + vec2(side * 3.0, -5.0) * scale;
            p.line_segment([hand, grip], Stroke::new(3.0 * scale, rgb(0xb98055)));
            p.circle_filled(
                grip + vec2(side * 2.0, -6.0) * scale,
                7.4 * scale,
                rgb(0xd13f3f),
            );
        }
    }
    if pose.sip > 0.05 || pose.hold == Hold::Cup {
        let (x, y) = (-wide + pose.sip * 9.0, -31.0 - rise - pose.sip * 27.0);
        block(x - 1.0, y, 8.0, 8.0, 2.0, Color32::WHITE);
        block(x - 1.0, y, 8.0, 2.0, 1.0, rgb(0x8a5a3c));
    }
}

fn plant(p: &Painter, v: View, x: f32, y: f32, sway: f32) {
    for (dx, dy, r) in [
        (-7.0, -27.0, 7.5),
        (7.0, -28.0, 7.5),
        (0.0, -36.0, 8.5),
        (0.0, -25.0, 7.0),
    ] {
        p.circle_filled(
            v.at(pos2(x + dx + sway * (-dy / 30.0), y + dy)),
            r * v.scale,
            rgb(if dx < 0.0 { 0x3f9a68 } else { 0x5cb97f }),
        );
    }
    p.rect_filled(
        v.rect(x - 7.0, y - 18.0, 14.0, 18.0),
        3.0 * v.scale,
        rgb(0xe8a77c),
    );
}

/// Duvara dönük masa: büyük ekran, klavye ve kupa. Çalışan kişi önünde sırtı dönük oturur.
fn desk(
    p: &Painter,
    v: View,
    foot: Pos2,
    tint: Color32,
    status: Option<Status>,
    seed: usize,
    time: f32,
) {
    let (x, y) = (foot.x, foot.y);
    let round = 3.0 * v.scale;
    let steel = rgb(0x7c879f);
    // Ekran ve ayağı
    p.rect_filled(v.rect(x - 4.0, y - 62.0, 8.0, 18.0), 0.0, steel);
    p.rect_filled(v.rect(x - 15.0, y - 47.0, 30.0, 3.5), round, steel);
    let screen = v.rect(x - 47.0, y - 121.0, 94.0, 61.0);
    p.rect_filled(screen, 5.0 * v.scale, rgb(0x232b45));
    let face = screen.shrink(3.0 * v.scale);
    match status {
        Some(status) => monitor(p, face, v.scale, status, seed, time),
        None => {
            p.rect_filled(face, 3.0 * v.scale, rgb(0x3d4764));
        }
    }
    // Masa
    for side in [-52.0, 45.0] {
        p.rect_filled(
            v.rect(x + side, y - 40.0, 7.0, 40.0),
            0.0,
            mix(tint, rgb(0x1c2440), 0.45),
        );
    }
    p.rect_filled(
        v.rect(x - 60.0, y - 45.0, 120.0, 8.0),
        round,
        mix(tint, Color32::WHITE, 0.24),
    );
    p.rect_filled(
        v.rect(x - 60.0, y - 38.5, 120.0, 2.5),
        0.0,
        mix(tint, rgb(0x1c2440), 0.35),
    );
    p.rect_filled(v.rect(x - 26.0, y - 47.5, 52.0, 3.5), round, rgb(0xe9edf6));
    p.rect_filled(
        v.rect(x + 45.0, y - 53.0, 7.5, 8.0),
        2.0 * v.scale,
        Color32::WHITE,
    );
}

/// Ekranda yapılan iş: kod yazılır, plan kartları dizilir, inceleme satır satır ilerler.
fn monitor(p: &Painter, face: Rect, scale: f32, status: Status, seed: usize, time: f32) {
    const INKS: [u32; 4] = [0x62e6b1, 0x7fb2ff, 0xffc76b, 0xf08fb4];
    let p = &p.with_clip_rect(face.intersect(p.clip_rect()));
    let bar = |x: f32, y: f32, w: f32, h: f32, color: Color32| {
        p.rect_filled(
            Rect::from_min_size(face.min + vec2(x, y) * scale, vec2(w, h) * scale),
            1.0,
            color,
        );
    };
    let clock = time + seed as f32 * 3.7;
    match status {
        Status::Planning | Status::Meeting => {
            p.rect_filled(face, 3.0 * scale, rgb(0xf4f7fd));
            let filled = (clock * 0.8) as usize % 10;
            for column in 0..3 {
                bar(4.0 + column as f32 * 28.5, 4.0, 25.0, 3.0, rgb(0xaab8d2));
                for row in 0..3 {
                    if column + row * 3 <= filled {
                        let color = mix(rgb(INKS[(column + row) % 4]), Color32::BLACK, 0.08);
                        bar(
                            4.0 + column as f32 * 28.5,
                            10.0 + row as f32 * 14.0,
                            25.0,
                            11.0,
                            color,
                        );
                    }
                }
            }
        }
        Status::Reviewing => {
            p.rect_filled(face, 3.0 * scale, rgb(0xf4f7fd));
            let at = (clock * 0.9) % 7.0;
            for row in 0..7 {
                let y = 5.0 + row as f32 * 7.0;
                if row as f32 <= at {
                    let good = !(row + seed).is_multiple_of(5);
                    bar(
                        5.0,
                        y,
                        5.0,
                        4.0,
                        rgb(if good { 0x27ae78 } else { 0xe0583f }),
                    );
                }
                let wide = 34.0 + ((row * 7 + seed) % 5) as f32 * 8.0;
                bar(14.0, y + 0.8, wide, 2.6, rgb(0x9aa7c2));
            }
            let y = 3.0 + at.floor() * 7.0;
            bar(
                2.0,
                y,
                84.0,
                8.0,
                Color32::from_rgba_unmultiplied(255, 199, 107, 70),
            );
        }
        _ => {
            p.rect_filled(face, 3.0 * scale, rgb(0x132038));
            // Son satır harf harf uzar, dolunca metin yukarı kayar.
            let typed = clock * 1.1;
            let line = typed as usize;
            for row in 0..8 {
                let n = line + row;
                let indent = [0.0, 6.0, 12.0, 12.0, 6.0][n % 5];
                let full = 22.0 + (n * 7 % 6) as f32 * 7.0;
                let last = row == 7;
                let wide = if last { full * typed.fract() } else { full };
                let y = 4.0 + row as f32 * 6.4;
                bar(4.0, y, 2.5, 2.6, rgb(0x3b4a6b));
                let head = wide.min(12.0);
                bar(10.0 + indent, y, head, 2.6, rgb(INKS[n % 4]));
                bar(
                    12.0 + indent + head,
                    y,
                    (wide - head).max(0.0),
                    2.6,
                    rgb(0xb9c6e4),
                );
                if last && (time * 2.5).fract() < 0.6 {
                    bar(14.0 + indent + wide, y - 1.2, 1.8, 5.0, Color32::WHITE);
                }
            }
        }
    }
}

/// Buhar: sıcak içeceğin üstünde dalgalanıp kaybolur.
fn steam(p: &Painter, v: View, at: Pos2, time: f32) {
    for i in 0..3 {
        let t = (time * 0.45 + i as f32 / 3.0).fract();
        p.circle_filled(
            v.at(at + vec2((time * 1.6 + i as f32 * 2.0).sin() * 3.0, -t * 18.0)),
            (1.8 + t * 2.6) * v.scale,
            Color32::from_white_alpha(((1.0 - t) * 110.0) as u8),
        );
    }
}
/// Dinlenme odasının duvarı, ışıkları ve zemini.
fn lounge_wall(p: &Painter, v: View, hall: Rect, time: f32) {
    gradient(p, v.map(hall), rgb(0xfff3df), rgb(0xf7dcbb));
    let floor = Rect::from_min_max(pos2(hall.left(), hall.bottom() - 52.0), hall.max);
    p.rect_filled(v.map(floor), 0.0, rgb(0xd9a878));
    for i in 1..4 {
        let y = floor.top() + i as f32 * 13.0;
        p.line_segment(
            [v.at(pos2(floor.left(), y)), v.at(pos2(floor.right(), y))],
            Stroke::new(1.0 * v.scale, rgb(0xc99565)),
        );
    }
    let mut x = hall.left();
    let mut n = 0;
    while x < hall.right() {
        let sag = |t: f32| hall.top() + 9.0 + (t * std::f32::consts::PI).sin() * 11.0;
        let wide = CELL.x.min(hall.right() - x);
        let wire: Vec<_> = (0..=10)
            .map(|i| v.at(pos2(x + wide * i as f32 / 10.0, sag(i as f32 / 10.0))))
            .collect();
        p.add(Shape::line(wire, Stroke::new(1.2 * v.scale, rgb(0x8a6a4a))));
        for i in 1..6 {
            let t = i as f32 / 6.0;
            let glow = 0.6 + 0.4 * (time * 1.6 + (n * 6 + i) as f32).sin();
            let at = v.at(pos2(x + wide * t, sag(t) + 4.0));
            let color = rgb([0xffc94d, 0xff8f6b, 0x7fc8a9][i % 3]);
            p.circle_filled(at, 6.0 * v.scale, color.gamma_multiply(0.22 * glow));
            p.circle_filled(at, 2.8 * v.scale, color);
        }
        x += CELL.x;
        n += 1;
    }
}
/// Köşenin kişilerin arkasında kalan eşyası.
fn corner_back(p: &Painter, v: View, corner: Corner, at: Pos2, time: f32) {
    let (x, y) = (at.x, at.y);
    let s = v.scale;
    let block = |dx: f32, dy: f32, w: f32, h: f32, round: f32, color: u32| {
        p.rect_filled(v.rect(x + dx, y + dy, w, h), round * s, rgb(color));
    };
    match corner {
        Corner::Coffee => {
            block(-62.0, -122.0, 124.0, 5.0, 2.0, 0xa9714f);
            for i in 0..7 {
                let color = [0xe0583f, 0xffffff, 0x3f74e8, 0xf0b429][i % 4];
                block(-56.0 + i as f32 * 17.0, -131.0, 9.0, 9.0, 2.0, color);
            }
            block(-70.0, -46.0, 140.0, 46.0, 4.0, 0x9c6a45);
            block(-74.0, -51.0, 148.0, 7.0, 3.0, 0xf0dfc8);
            // Kahve makinesi
            block(-17.0, -92.0, 34.0, 41.0, 5.0, 0x4a5470);
            block(-12.0, -87.0, 24.0, 9.0, 2.0, 0x9fd2f6);
            block(-9.0, -70.0, 18.0, 17.0, 2.0, 0x232b45);
            block(-4.0, -61.0, 8.0, 8.0, 2.0, 0xffffff);
            if (time * 0.5).fract() < 0.6 {
                block(-1.0, -70.0, 2.0, 10.0, 1.0, 0x8a5a3c);
            }
            steam(p, v, pos2(x, y - 92.0), time);
            // Çaydanlık
            block(38.0, -63.0, 18.0, 13.0, 5.0, 0xd64545);
            block(43.0, -68.0, 8.0, 5.0, 2.0, 0xb23535);
            steam(p, v, pos2(x + 58.0, y - 64.0), time + 1.3);
        }
        Corner::PingPong => {
            block(-30.0, -128.0, 60.0, 30.0, 4.0, 0x2f6f86);
            block(-26.0, -124.0, 52.0, 22.0, 2.0, 0x173b48);
            // Sayı tabelası
            let score = (time / 6.0) as u32;
            for (side, points) in [(-13.0, score.div_ceil(2) % 10), (13.0, score / 2 % 10)] {
                p.text(
                    v.at(pos2(x + side, y - 113.0)),
                    Align2::CENTER_CENTER,
                    points.to_string(),
                    FontId::monospace((15.0 * s).max(4.0)),
                    rgb(0xffc94d),
                );
            }
        }
        Corner::Arcade => {
            for (dx, body, glow) in [(-36.0, 0x7a3fc4, 0x62e6b1), (36.0, 0xc23b5a, 0xffc76b)] {
                block(dx - 25.0, -158.0, 50.0, 158.0, 6.0, body);
                block(dx - 21.0, -154.0, 42.0, 10.0, 3.0, glow);
                block(dx - 20.0, -140.0, 40.0, 44.0, 3.0, 0x10182e);
                // Ekranda kaçan hedefler ve oyuncunun gemisi
                for i in 0..6 {
                    let beat = (time * 1.4 + dx).floor() as i32;
                    let slide = (beat.rem_euclid(4) as f32 - 1.5) * 2.0;
                    let on = (beat + i).rem_euclid(5) != 0;
                    if on {
                        let (cx, cy) = ((i % 3) as f32 * 11.0 - 13.0, (i / 3) as f32 * 8.0);
                        block(dx + cx + slide, -136.0 + cy, 6.0, 4.5, 1.0, glow);
                    }
                }
                let ship = (time * 2.2 + dx).sin() * 12.0;
                block(dx + ship - 4.0, -103.0, 8.0, 3.5, 1.0, 0xffffff);
                let shot = (time * 1.9).fract();
                block(
                    dx + ship - 0.7,
                    -104.0 - shot * 18.0,
                    1.6,
                    4.0,
                    0.5,
                    0xff8f6b,
                );
                block(dx - 25.0, -58.0, 50.0, 13.0, 3.0, 0x2a3350);
                for (i, color) in [0xe0583f, 0x3f74e8, 0xf0b429].into_iter().enumerate() {
                    let at = v.at(pos2(x + dx - 10.0 + i as f32 * 10.0, y - 52.0));
                    p.circle_filled(at, 2.6 * s, rgb(color));
                }
            }
        }
        Corner::Sofa => {
            block(-34.0, -130.0, 68.0, 36.0, 3.0, 0xffffff);
            block(-30.0, -126.0, 60.0, 28.0, 2.0, 0x9fd2f6);
            p.add(Shape::convex_polygon(
                vec![
                    v.at(pos2(x - 24.0, y - 98.0)),
                    v.at(pos2(x - 4.0, y - 119.0)),
                    v.at(pos2(x + 16.0, y - 98.0)),
                ],
                rgb(0x5cb97f),
                Stroke::NONE,
            ));
            p.circle_filled(v.at(pos2(x + 18.0, y - 117.0)), 5.0 * s, rgb(0xffc94d));
            block(-68.0, -58.0, 136.0, 52.0, 12.0, 0x2f8f83);
            block(-60.0, -52.0, 58.0, 30.0, 8.0, 0x3aa597);
            block(2.0, -52.0, 58.0, 30.0, 8.0, 0x3aa597);
        }
        Corner::Chess => {
            block(-60.0, -126.0, 120.0, 5.0, 2.0, 0xa9714f);
            for i in 0..11 {
                let tall = 16.0 + (i * 5 % 4) as f32 * 3.0;
                let color = [0x3f74e8, 0xe0583f, 0x0f9d6c, 0xf0b429, 0x9a55d6][i % 5];
                block(-54.0 + i as f32 * 9.6, -126.0 - tall, 7.0, tall, 1.0, color);
            }
            for dx in [-44.0, 44.0] {
                block(dx - 15.0, -44.0, 30.0, 38.0, 6.0, 0x6b4a34);
            }
        }
    }
}
/// Köşenin kişilerin önünde kalan eşyası.
fn corner_front(p: &Painter, v: View, corner: Corner, at: Pos2, players: usize, time: f32) {
    let (x, y) = (at.x, at.y);
    let s = v.scale;
    let block = |dx: f32, dy: f32, w: f32, h: f32, round: f32, color: u32| {
        p.rect_filled(v.rect(x + dx, y + dy, w, h), round * s, rgb(color));
    };
    match corner {
        Corner::PingPong => {
            for dx in [-36.0, 32.0] {
                block(dx, -26.0, 4.0, 28.0, 0.0, 0x39425f);
            }
            block(-44.0, -32.0, 88.0, 7.0, 2.0, 0x1f7a5a);
            block(-44.0, -32.0, 88.0, 1.8, 0.0, 0xffffff);
            block(-1.0, -42.0, 2.0, 11.0, 0.0, 0xffffff);
            if players == 2 {
                let t = ball(time);
                let bounce = (t * std::f32::consts::TAU).sin().abs();
                let spot = pos2(x - 40.0 + t * 80.0, y - 37.0 - bounce * 22.0);
                p.circle_filled(v.at(spot), 2.8 * s, rgb(0xff8a1f));
            } else {
                p.circle_filled(v.at(pos2(x + 14.0, y - 34.5)), 2.8 * s, rgb(0xff8a1f));
            }
        }
        Corner::Sofa => {
            block(-62.0, -24.0, 124.0, 20.0, 7.0, 0x2a8277);
            for dx in [-74.0, 60.0] {
                block(dx, -42.0, 14.0, 40.0, 6.0, 0x277a70);
            }
            block(-30.0, -6.0, 60.0, 5.0, 2.0, 0xb98055);
            block(-25.0, -1.0, 4.0, 9.0, 0.0, 0x8a5a3c);
            block(21.0, -1.0, 4.0, 9.0, 0.0, 0x8a5a3c);
            block(-9.0, -17.0, 17.0, 11.0, 5.0, 0xffffff);
            block(-3.0, -21.0, 5.0, 4.0, 2.0, 0xe0583f);
            steam(p, v, pos2(x + 11.0, y - 17.0), time);
        }
        Corner::Chess => {
            block(-3.0, -24.0, 6.0, 26.0, 0.0, 0x8a5a3c);
            block(-26.0, -30.0, 52.0, 6.0, 2.0, 0xb98055);
            for i in 0..8 {
                let color = if i % 2 == 0 { 0xf4ead8 } else { 0x5d3c2e };
                block(-16.0 + i as f32 * 4.0, -32.0, 4.0, 2.4, 0.0, color);
            }
            // Oynanan taş her hamlede yer değiştirir.
            let moves = (time / 3.0) as i32;
            for i in 0..5 {
                let dx =
                    -15.0 + ((i * 7 + if i == moves % 5 { moves } else { 0 }) % 8) as f32 * 4.0;
                let color = if i % 2 == 0 { 0xffffff } else { 0x2a2233 };
                block(dx, -38.0, 3.2, 6.0, 1.4, color);
            }
        }
        Corner::Coffee | Corner::Arcade => {}
    }
}

fn cloud(p: &Painter, at: Pos2, size: f32, alpha: u8) {
    let color = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
    for (x, y, r) in [
        (-1.5, 0.1, 0.62),
        (-0.7, -0.35, 0.85),
        (0.35, -0.5, 1.0),
        (1.3, -0.05, 0.75),
    ] {
        p.circle_filled(at + vec2(x, y) * size, r * size, color);
    }
    p.rect_filled(
        Rect::from_min_max(at + vec2(-1.7, 0.1) * size, at + vec2(1.7, 0.72) * size),
        size * 0.3,
        color,
    );
}

/// Gündüz şehri: güneş, süzülen bulutlar, uzak binalar ve yoldan geçen arabalar.
fn city(p: &Painter, area: Rect, ground: f32, time: f32, dark: bool) {
    let pick = |day: u32, night: u32| rgb(if dark { night } else { day });
    gradient(p, area, pick(0x86c3f2, 0x0e1630), pick(0xeaf5fb, 0x37406f));
    if dark {
        for i in 0..70_u32 {
            let x = area.left() + (i * 7919 % 1000) as f32 / 1000.0 * area.width();
            let y = area.top() + (i * 4271 % 1000) as f32 / 1000.0 * area.height() * 0.6;
            let glow = 90 + ((time * 1.3 + i as f32).sin() * 50.0) as i32;
            p.circle_filled(
                pos2(x, y),
                0.8 + (i % 3) as f32 * 0.35,
                Color32::from_white_alpha(glow.clamp(0, 255) as u8),
            );
        }
    }
    let sun = area.right_top() + vec2(-area.width() * 0.1, 74.0);
    for (radius, alpha) in [(74.0, 26), (54.0, 44)] {
        let pulse = (time * 0.7).sin() * 3.0;
        p.circle_filled(
            sun,
            radius + pulse,
            Color32::from_rgba_unmultiplied(255, 244, 200, if dark { alpha / 4 } else { alpha }),
        );
    }
    p.circle_filled(sun, 33.0, pick(0xffe08a, 0xf4ecd2));
    for i in 0..6 {
        let n = i as f32;
        let span = area.width() + 260.0;
        let x = (n * 233.0 + time * (5.0 + n * 1.3)).rem_euclid(span) - 130.0;
        let y = 46.0 + (n * 71.0) % (area.height() * 0.42).max(60.0);
        let alpha = if dark {
            16 + (i * 3) as u8
        } else {
            150 + (i * 17) as u8
        };
        cloud(
            p,
            area.left_top() + vec2(x, y),
            15.0 + (n * 7.0) % 13.0,
            alpha,
        );
    }
    let layers = if dark {
        [0x2b3560, 0x222a4e]
    } else {
        [0xb9d6ec, 0x9cc2de]
    };
    for (layer, color) in layers.into_iter().enumerate() {
        let mut x = area.left() - 20.0;
        let mut i = layer as u32 * 17;
        while x < area.right() {
            let w = 38.0 + (i * 31 % 40) as f32;
            let h = area.height() * (0.15 + (i * 53 % 23) as f32 / 90.0) - layer as f32 * 34.0;
            p.rect_filled(
                Rect::from_min_max(pos2(x, ground - h), pos2(x + w, ground)),
                egui::CornerRadius {
                    nw: 5,
                    ne: 5,
                    sw: 0,
                    se: 0,
                },
                rgb(color),
            );
            for n in 0..(h / 16.0) as u32 {
                for side in 0..2 {
                    if !(i * 7 + n * 3 + side).is_multiple_of(3) {
                        p.rect_filled(
                            Rect::from_min_size(
                                pos2(
                                    x + 8.0 + side as f32 * (w * 0.45),
                                    ground - h + 9.0 + n as f32 * 16.0,
                                ),
                                vec2(w * 0.22, 6.0),
                            ),
                            1.0,
                            if dark && (i + n * 5 + side).is_multiple_of(3) {
                                Color32::from_rgba_unmultiplied(255, 212, 130, 150)
                            } else {
                                Color32::from_white_alpha(if dark { 14 } else { 70 })
                            },
                        );
                    }
                }
            }
            x += w + 6.0;
            i += 1;
        }
    }
    p.rect_filled(
        Rect::from_min_max(pos2(area.left(), ground), area.max),
        0.0,
        pick(0x7fbf86, 0x24483a),
    );
    let road = Rect::from_min_max(
        pos2(area.left(), ground + 14.0),
        pos2(area.right(), ground + 40.0),
    );
    p.rect_filled(road, 0.0, pick(0x5d6780, 0x2b3145));
    let mut x = area.left() + 10.0;
    while x < area.right() {
        p.rect_filled(
            Rect::from_min_size(pos2(x, road.center().y - 1.0), vec2(18.0, 2.0)),
            1.0,
            Color32::from_white_alpha(150),
        );
        x += 42.0;
    }
    for (i, color) in [0xe0583f, 0x3f74e8, 0xf0b429].into_iter().enumerate() {
        let n = i as f32;
        let span = area.width() + 400.0;
        let away = (n * 517.0 + time * (46.0 + n * 14.0)).rem_euclid(span) - 200.0;
        let (x, y) = if i == 1 {
            (area.right() - away, road.top() + 10.0)
        } else {
            (area.left() + away, road.bottom() - 4.0)
        };
        let body = Rect::from_min_max(pos2(x - 17.0, y - 9.0), pos2(x + 17.0, y - 1.0));
        p.rect_filled(
            Rect::from_min_max(pos2(x - 9.0, y - 15.0), pos2(x + 8.0, y - 7.0)),
            4.0,
            rgb(0xd7ecfa),
        );
        p.rect_filled(body, 4.0, rgb(color));
        for wheel in [-9.0, 9.0] {
            p.circle_filled(pos2(x + wheel, y - 1.0), 3.2, rgb(0x2a3350));
        }
    }
}

struct Pen<'a> {
    p: &'a Painter,
    v: View,
    bold: FontFamily,
}
impl Pen<'_> {
    /// Tek satır, sığmazsa üç noktayla kısalan yazı.
    fn line(&self, at: Pos2, text: &str, size: f32, bold: bool, color: Color32, width: f32) {
        let family = if bold {
            self.bold.clone()
        } else {
            FontFamily::Proportional
        };
        let mut job = egui::text::LayoutJob::simple(
            text.to_owned(),
            FontId::new(size, family),
            color,
            width.max(8.0),
        );
        job.wrap.max_rows = 1;
        job.halign = egui::Align::Center;
        let galley = self.p.layout_job(job);
        let spot = at - vec2(0.0, galley.size().y * 0.5);
        self.p.galley(spot, galley, color);
    }
}

fn shell(pen: &Pen, tower: &Tower, time: f32) {
    let (p, v) = (pen.p, pen.v);
    let frame = v.rect(-10.0, -10.0, tower.width + 20.0, tower.height + 12.0);
    for (grow, alpha) in [(7.0, 10), (3.0, 16)] {
        p.rect_filled(
            frame
                .expand(grow * v.scale)
                .translate(vec2(0.0, 6.0) * v.scale),
            18.0 * v.scale,
            Color32::from_rgba_unmultiplied(30, 60, 110, alpha),
        );
    }
    p.rect_filled(frame, 14.0 * v.scale, rgb(0xf9fbff));
    // Çatıda dalgalanan bayrak
    let pole = pos2(SIDE + 40.0, -10.0);
    p.line_segment(
        [v.at(pole), v.at(pole - vec2(0.0, 62.0))],
        Stroke::new(2.6 * v.scale, rgb(0x8d9ab8)),
    );
    let mut flag = Mesh::default();
    for i in 0..=8 {
        let x = i as f32 * 6.0;
        let wave = (time * 4.0 - i as f32 * 0.7).sin() * (i as f32 * 0.42);
        for y in [-61.0, -37.0] {
            let shade = 0.12 + 0.12 * (time * 4.0 - i as f32 * 0.7).cos();
            flag.colored_vertex(
                v.at(pole + vec2(x, y + wave)),
                mix(rgb(0x2f5df5), Color32::WHITE, shade.max(0.0)),
            );
        }
        if i > 0 {
            let n = i as u32 * 2;
            flag.add_triangle(n - 2, n - 1, n);
            flag.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(Shape::mesh(flag));
}

/// Kişinin odası: kendi renginde duvar, pencere ve ad etiketi zemini.
fn room(p: &Painter, v: View, rect: Rect, tint: Color32, lit: f32, time: f32) {
    let wall = mix(tint, Color32::WHITE, 0.74 + lit * 0.05);
    gradient(p, v.map(rect), mix(wall, Color32::WHITE, 0.45), wall);
    let glass = Rect::from_min_size(rect.min + vec2(12.0, 40.0), vec2(38.0, 58.0));
    for side in [0.0, rect.width() - 62.0] {
        let glass = v.map(glass.translate(vec2(side, 0.0)));
        p.rect_filled(glass, 6.0 * v.scale, Color32::WHITE);
        let pane = glass.shrink(2.5 * v.scale);
        gradient(p, pane, rgb(0x9fd2f6), rgb(0xe3f3fc));
        p.line_segment(
            [pane.center_top(), pane.center_bottom()],
            Stroke::new(2.0 * v.scale, Color32::WHITE),
        );
    }
    if lit > 0.0 {
        // Çalışan odanın lambası yanar.
        let lamp = v.at(pos2(rect.center().x, rect.top()));
        let glow = 0.8 + (time * 2.0).sin() * 0.2;
        for (radius, alpha) in [(70.0, 26.0), (42.0, 40.0)] {
            p.circle_filled(
                lamp + vec2(0.0, 12.0) * v.scale,
                radius * v.scale,
                Color32::from_rgba_unmultiplied(255, 226, 140, (alpha * lit * glow) as u8),
            );
        }
        p.rect_filled(
            Rect::from_center_size(lamp + vec2(0.0, 4.0) * v.scale, vec2(34.0, 6.0) * v.scale),
            3.0 * v.scale,
            rgb(0xffd257),
        );
    }
    p.rect_filled(
        v.map(Rect::from_min_max(
            pos2(rect.left(), rect.bottom() - LABEL - 14.0),
            rect.max,
        )),
        0.0,
        mix(tint, Color32::WHITE, 0.56),
    );
}

fn board(p: &Painter, rect: Rect, scale: f32, session: &Session) {
    p.rect_filled(rect, 6.0 * scale, Color32::WHITE);
    p.rect_stroke(
        rect,
        6.0 * scale,
        Stroke::new(2.5 * scale, rgb(0x9fb0cf)),
        StrokeKind::Inside,
    );
    let cards = session.decisions.len().max(session.tasks.len()).min(8);
    for i in 0..cards {
        let at = rect.min + vec2(9.0 + (i % 4) as f32 * 19.0, 10.0 + (i / 4) as f32 * 21.0) * scale;
        let color = session
            .tasks
            .get(i)
            .map_or(rgb(0xf0c063), |task| identity(task.owner));
        p.rect_filled(
            Rect::from_min_size(at, vec2(15.0, 16.0) * scale),
            3.0 * scale,
            mix(color, Color32::WHITE, 0.3),
        );
    }
}

fn shorten(text: &str, limit: usize) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    let mut short: String = line.chars().take(limit).collect();
    if line.chars().count() > limit {
        short.push('…');
    }
    short
}

/// Kişinin altında yazan iş: önce sürmekte olan görev, yoksa durumu.
fn activity(session: &Session, agent: Agent) -> String {
    let status = session.status(agent);
    let task = session
        .tasks
        .iter()
        .find(|t| t.owner == agent && t.state == status && status.group() < 2);
    match task {
        Some(task) if status == Status::Coding => shorten(&task.goal, 60),
        Some(task) => format!("{}: {}", status.label(), shorten(&task.goal, 40)),
        None => status.label().to_owned(),
    }
}

/// Konuşma balonunda metnin sonu, yazıldıkça kayar.
fn tail(text: &str, limit: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = line.chars().count();
    if count <= limit {
        return line;
    }
    let cut: String = line.chars().skip(count - limit).collect();
    format!("…{cut}")
}

impl Scene {
    pub fn reset(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
    }
    pub fn snap(&mut self) {
        self.positions.clear();
        self.moods.clear();
    }
    pub fn clear_bubbles(&mut self) {
        self.messages_seen = None;
        self.flights.clear();
    }
    /// Yeni mesajlar kâğıt olarak yola çıkar: görev ekibe, teslim yöneticiye.
    fn follow(&mut self, session: &Session, org: &[Seat], time: f32) {
        let count = session.messages.len();
        if self.message_session != session.id {
            self.flights.clear();
        }
        if let Some(seen) = self
            .messages_seen
            .filter(|seen| *seen <= count && self.message_session == session.id)
        {
            for message in &session.messages[seen..] {
                let Some(agent) = message.agent else { continue };
                match message.kind.as_str() {
                    "Bağlayıcı hatası" | "Sağlayıcı değişti" => {}
                    "Görevlendirme" | "Düzeltme istedi" => {
                        let mine: Vec<&str> = session
                            .tasks
                            .iter()
                            .filter(|t| t.owner == agent)
                            .map(|t| t.id.as_str())
                            .collect();
                        let team = session.tasks.iter().filter(|t| {
                            t.owner != agent
                                && t.parent.as_deref().is_some_and(|id| mine.contains(&id))
                        });
                        for (i, task) in team.take(16).enumerate() {
                            self.flights.push(Flight {
                                from: agent,
                                to: Some(task.owner),
                                start: time + i as f32 * 0.12,
                            });
                        }
                    }
                    _ => {
                        let boss = org
                            .iter()
                            .find(|s| s.agent == agent)
                            .and_then(|s| s.reports_to);
                        self.flights.push(Flight {
                            from: agent,
                            to: boss,
                            start: time,
                        });
                    }
                }
            }
        }
        self.messages_seen = Some(count);
        self.message_session = session.id;
        self.flights.retain(|flight| time - flight.start < 1.5);
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, cast: &Cast, reduced: bool) -> Option<Selection> {
        let Cast { session, org, .. } = *cast;
        let (area, response) = ui.allocate_exact_size(
            ui.available_size().max(vec2(160.0, 140.0)),
            Sense::click_and_drag(),
        );
        let painter = ui.painter_at(area);
        if self.zoom == 0.0 {
            self.reset();
        }
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        let (tower, fit) = Tower::fit(org, area.size());
        let corner = |scale: f32, pan: Vec2| {
            pos2(
                area.center().x - tower.width * scale * 0.5,
                area.bottom() - 46.0 - tower.height * scale,
            ) + pan
        };
        if let Some(pointer) = response.hover_pos() {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll != 0.0 {
                // Yakınlaştırırken imlecin altındaki kat yerinde kalır.
                let old = fit * self.zoom;
                let point = (pointer - corner(old, self.pan)) / old;
                self.zoom = (self.zoom * (scroll * 0.0017).exp()).clamp(0.6, 7.0);
                let new = fit * self.zoom;
                self.pan += pointer - (corner(new, self.pan) + point * new);
            }
        }
        let v = View {
            scale: fit * self.zoom,
            origin: corner(fit * self.zoom, self.pan),
        };
        let clock = ui.input(|i| i.time) as f32;
        let time = if reduced { 0.0 } else { clock };
        let dt = ui.input(|i| i.stable_dt).min(0.06);
        self.follow(session, org, clock);
        let heavy = FontFamily::Name("bold".into());
        let pen = Pen {
            p: &painter,
            v,
            bold: if ui.fonts(|f| f.families().contains(&heavy)) {
                heavy
            } else {
                FontFamily::Proportional
            },
        };
        city(
            &painter,
            area,
            v.at(pos2(0.0, tower.height)).y.max(area.top()),
            time,
            cast.dark,
        );
        shell(&pen, &tower, time);

        let working = |agent: Agent| session.status(agent).group() == 0;
        let text = |size: f32, low: f32, high: f32| (size * v.scale).clamp(low, high);
        let mut hits = Vec::new();

        // Görev başı ve ara toplantılarda da konuşanlar masaya gelir.
        let guests: Vec<Agent> = if session.stage == Stage::Meeting {
            session.participants.clone()
        } else {
            let org = cast.org.iter().map(|seat| seat.agent);
            org.filter(|agent| session.status(*agent) == Status::Meeting)
                .take(12)
                .collect()
        };
        // İşi olmayanlar dinlenme odasında, kadrodaki sıralarına göre köşelerdedir.
        let staff = tower.floors.iter().map(|floor| floor.people.len()).sum();
        let turn = (time / TURN) as usize;
        let resting: HashMap<Agent, Spot> = tower
            .floors
            .iter()
            .flat_map(|floor| &floor.people)
            .enumerate()
            .filter(|(_, agent)| rests(session.status(**agent)) && !guests.contains(agent))
            .map(|(slot, agent)| (*agent, tower.lounge(slot, staff, turn)))
            .collect();

        // Katlar ve odalar
        for floor in &tower.floors {
            let accent = match floor.kind {
                Kind::Lounge => 0xc9733a,
                Kind::Office(level) => level_color(level),
            };
            let label = v.rect(0.0, floor.top, SIDE, CELL.y);
            painter.rect_filled(label, 0.0, mix(rgb(accent), Color32::WHITE, 0.9));
            painter.rect_filled(v.rect(0.0, floor.top, 5.0, CELL.y), 0.0, rgb(accent));
            let title = painter.layout(
                floor.label.clone(),
                FontId::new(text(15.0, 8.0, 19.0), pen.bold.clone()),
                mix(rgb(accent), rgb(0x10182e), 0.35),
                (SIDE - 18.0) * v.scale,
            );
            painter.galley(v.at(pos2(14.0, floor.top + 16.0)), title, rgb(0x17203a));
            let crowd = if floor.kind == Kind::Lounge {
                resting.len()
            } else {
                floor.people.len()
            };
            if crowd > 1 {
                painter.text(
                    v.at(pos2(14.0, floor.top + CELL.y - 18.0)),
                    Align2::LEFT_CENTER,
                    format!("{crowd} kişi"),
                    FontId::proportional(text(12.0, 7.0, 14.0)),
                    rgb(0x66728f),
                );
            }
            for (slot, agent) in floor.people.iter().enumerate() {
                let rect = tower.room(floor, slot);
                let lit = ui.ctx().animate_bool_with_time(
                    response.id.with(("lit", agent.index())),
                    working(*agent),
                    0.5,
                );
                room(&painter, v, rect, identity(*agent), lit, time);
                if slot > 0 {
                    painter.rect_filled(
                        v.rect(rect.left() - 3.0, rect.top(), 6.0, CELL.y),
                        0.0,
                        rgb(0xf9fbff),
                    );
                }
                hits.push((Selection::Agent(*agent), v.map(rect)));
            }
            painter.rect_filled(
                v.rect(-6.0, floor.top + CELL.y, tower.width + 12.0, SLAB),
                2.0 * v.scale,
                rgb(0xc6d2e6),
            );
        }

        // Asansör, son konuşanın katına gider.
        let shaft = v.rect(tower.width - SHAFT, SLAB, SHAFT, tower.height - SLAB * 2.0);
        painter.rect_filled(shaft, 0.0, rgb(0xe3eaf5));
        painter.line_segment(
            [shaft.center_top(), shaft.center_bottom()],
            Stroke::new(1.5 * v.scale, rgb(0xaab8d2)),
        );
        if let Some(speaker) = session.messages.last().and_then(|m| m.agent)
            && let Some(at) = tower
                .floors
                .iter()
                .position(|f| f.people.contains(&speaker))
        {
            self.lift_floor = at;
        }
        let goal = self.lift_floor.min(tower.floors.len() - 1) as f32;
        let travel = goal - self.lift;
        self.lift += if reduced {
            travel
        } else {
            travel.clamp(-dt * 1.6, dt * 1.6)
        };
        let cab_top = SLAB + self.lift * (CELL.y + SLAB) + CELL.y - 82.0;
        let cab = v.rect(tower.width - SHAFT + 5.0, cab_top, SHAFT - 10.0, 80.0);
        painter.rect_filled(cab, 5.0 * v.scale, rgb(0x7f8fb3));
        let open = if travel.abs() < 0.02 { 6.0 } else { 0.0 };
        for side in [0.0_f32, 0.5] {
            let inner = cab.shrink(3.0 * v.scale);
            painter.rect_filled(
                Rect::from_min_size(
                    inner.min + vec2(inner.width() * side, 0.0),
                    vec2(inner.width() * 0.5 - (1.0 + open) * v.scale, inner.height()),
                )
                .translate(vec2(if side > 0.0 { open * v.scale } else { 0.0 }, 0.0)),
                2.0 * v.scale,
                rgb(0xcfdaee),
            );
        }

        // Toplantı odası
        if let Some(rect) = tower.meeting_room() {
            let busy =
                session.stage == Stage::Meeting || session.statuses.contains(&Status::Meeting);
            let tint = rgb(0x3f8fc4);
            let screen = v.map(rect);
            gradient(&painter, screen, rgb(0xf4f9fe), rgb(0xd9eaf7));
            painter.rect_filled(
                v.rect(rect.left() - 3.0, rect.top(), 6.0, CELL.y),
                0.0,
                rgb(0xf9fbff),
            );
            painter.rect_filled(
                v.map(Rect::from_min_max(
                    pos2(rect.left() + 3.0, rect.bottom() - LABEL - 14.0),
                    rect.max,
                )),
                0.0,
                rgb(0xb9d5ea),
            );
            hits.push((Selection::Table, screen));
            let panel = v.rect(rect.left() + 20.0, rect.top() + 26.0, 92.0, 58.0);
            board(&painter, panel, v.scale, session);
            hits.push((Selection::Board, panel));
            pen.line(
                v.at(pos2(rect.center().x, rect.bottom() - LABEL * 0.5 - 4.0)),
                if busy {
                    "Toplantı sürüyor"
                } else {
                    "Toplantı odası"
                },
                text(13.0, 8.0, 17.0),
                true,
                mix(tint, rgb(0x10182e), 0.45),
                screen.width(),
            );
            plant(
                &painter,
                v,
                rect.right() - 24.0,
                rect.bottom() - LABEL - 6.0,
                (time * 0.9).sin(),
            );
        }

        // Kişiler
        let paired = |spot: &Spot| {
            let mate = |other: &Spot| match (spot.corner, other.corner) {
                (Some((a, x)), Some((b, y))) => a == b && x != y,
                _ => false,
            };
            resting.values().any(mate)
        };
        let mut moving = false;
        let mut present = Vec::new();
        for floor in &tower.floors {
            for (slot, agent) in floor.people.iter().enumerate() {
                let desk = tower.desk(floor, slot);
                let seat = desk + vec2(0.0, 7.0);
                let guest = guests.iter().position(|guest| guest == agent);
                let spot = resting.get(agent);
                let target = guest
                    .and_then(|slot| tower.meeting(slot, guests.len()))
                    .or(spot.map(|spot| spot.at))
                    .unwrap_or(seat);
                let at = self.positions.entry(*agent).or_insert(target);
                let offset = target - *at;
                let seed = agent.index();
                let mut pose = Pose::idle(time, seed, reduced);
                let here = offset.length() < 1.5;
                if reduced || here {
                    *at = target;
                    if guest.is_some() {
                        if !reduced {
                            pose = Pose::talk(time, seed, working(*agent));
                        }
                    } else if let Some(spot) = spot {
                        if !reduced {
                            let corner = spot
                                .corner
                                .map(|(index, side)| (tower.corner(index).0, side));
                            pose = Pose::rest(time, seed, corner, paired(spot));
                        }
                    } else if working(*agent) {
                        pose = if reduced {
                            Pose {
                                back: true,
                                chair: true,
                                ..pose
                            }
                        } else {
                            Pose::work(time, seed)
                        };
                    } else if session.status(*agent).group() == 1 && !reduced {
                        pose = pose.coffee(time, seed);
                        pose.hold = Hold::Cup;
                    }
                } else {
                    let speed = offset.length().max(120.0) * 2.4;
                    *at += offset * (dt * speed / offset.length()).min(1.0);
                    pose.walk = (time * 13.0).sin();
                    pose.gaze = offset.x.signum();
                    moving = true;
                }
                let status = session.status(*agent);
                let mood = self.moods.entry(*agent).or_insert((status, clock - 10.0));
                if mood.0 != status {
                    *mood = (status, clock);
                }
                present.push((*agent, *at, pose, desk, mood.1, tower.room(floor, slot)));
            }
        }
        // Masalar kişilerin arkasında kalır, çalışan ekranına dönüktür.
        for (agent, at, _, desk_at, ..) in &present {
            let status = session.status(*agent);
            let there = at.distance(*desk_at) < 30.0 && status.group() == 0;
            let shown = there.then_some(status);
            let tint = identity(*agent);
            desk(&painter, v, *desk_at, tint, shown, agent.index(), time);
        }
        let hall =
            Rect::from_min_size(pos2(SIDE, tower.floors[0].top), vec2(tower.inner(), CELL.y));
        lounge_wall(&painter, v, hall, time);
        for index in 0..tower.corners() {
            let (corner, at) = tower.corner(index);
            corner_back(&painter, v, corner, at, time);
        }
        // Arkada duranlar önce çizilir.
        let mut order: Vec<_> = present.iter().collect();
        order.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
        for (agent, at, pose, ..) in order {
            figure(&painter, v.at(*at), v.scale * BODY, look(*agent), *pose);
        }
        for index in 0..tower.corners() {
            let (corner, at) = tower.corner(index);
            let players = resting
                .iter()
                .filter(|(agent, spot)| {
                    spot.corner.is_some_and(|(place, _)| place == index)
                        && self
                            .positions
                            .get(agent)
                            .is_some_and(|p| p.distance(spot.at) < 1.5)
                })
                .count();
            corner_front(&painter, v, corner, at, players, time);
        }
        for (agent, at, ..) in &present {
            let Some(spot) = resting.get(agent) else {
                continue;
            };
            if at.distance(spot.at) > 1.5 {
                continue;
            }
            let body = v.rect(at.x - 20.0, at.y - 96.0, 40.0, 104.0);
            hits.push((Selection::Agent(*agent), body));
            if spot.corner.is_some() && v.scale > 0.4 {
                let name = cast
                    .settings
                    .get(agent.index())
                    .map_or(agent.name(), |profile| profile.display_name(*agent));
                pen.line(
                    v.at(pos2(at.x, hall.bottom() - 9.0)),
                    &shorten(name, 12),
                    text(12.0, 7.5, 16.0),
                    true,
                    ink_of(*agent),
                    66.0 * v.scale,
                );
            }
        }
        if let Some(rect) = tower.meeting_room() {
            let left = rect.left() + 26.0;
            let y = rect.bottom() - LABEL - 34.0;
            let table = v.rect(left, y, rect.width() - 80.0, 8.0);
            painter.rect_filled(table, 4.0 * v.scale, rgb(0xd9a679));
            painter.rect_filled(
                v.rect(left + 8.0, y + 8.0, rect.width() - 96.0, 36.0),
                3.0 * v.scale,
                rgb(0xb98055),
            );
        }

        // Ad etiketi: kişinin renginde ad, altında o anki işi
        let detail = v.scale > 0.45;
        for (agent, _, _, _, since, rect) in &present {
            let status = session.status(*agent);
            let name = cast
                .settings
                .get(agent.index())
                .map_or(agent.name(), |profile| profile.display_name(*agent));
            let card = v.map(Rect::from_min_max(
                pos2(rect.left() + 8.0, rect.bottom() - LABEL - 1.0),
                pos2(rect.right() - 8.0, rect.bottom() - 5.0),
            ));
            painter.rect_filled(card, 8.0 * v.scale, Color32::from_white_alpha(238));
            painter.rect_filled(
                Rect::from_min_size(card.min, vec2(5.0 * v.scale, card.height())),
                egui::CornerRadius {
                    nw: 3,
                    sw: 3,
                    ne: 0,
                    se: 0,
                },
                identity(*agent),
            );
            let y = if detail {
                card.top() + 12.0 * v.scale
            } else {
                card.center().y
            };
            pen.line(
                pos2(card.center().x, y),
                &shorten(name, 18),
                text(16.0, 8.0, 24.0),
                true,
                ink_of(*agent),
                card.width() - 26.0 * v.scale,
            );
            let color = status_color(status.group());
            let spot = pos2(card.right() - 9.0 * v.scale, y);
            if status.group() == 0 && !reduced {
                let wave = (time * 1.3).fract();
                painter.circle_stroke(
                    spot,
                    (3.5 + wave * 6.0) * v.scale,
                    Stroke::new(1.4_f32, color.gamma_multiply(1.0 - wave)),
                );
            }
            painter.circle_filled(spot, 3.6 * v.scale.max(0.6), color);
            if detail {
                pen.line(
                    pos2(card.center().x, card.bottom() - 9.5 * v.scale),
                    &activity(session, *agent),
                    text(11.0, 7.5, 15.0),
                    false,
                    mix(color, rgb(0x10182e), 0.4),
                    card.width() - 14.0 * v.scale,
                );
            }
            // Bitti ve hata işaretleri belirirken yaylanır.
            let mark = match status {
                Status::Done | Status::AwaitingReview => Some(true),
                Status::Error => Some(false),
                _ => None,
            };
            if let Some(good) = mark {
                let age = if reduced { 1.0 } else { clock - since };
                let grow = if age < 0.6 {
                    let t = age / 0.6;
                    1.0 + (1.0 - t).powi(2) * (t * 9.0).sin() * 0.9 - (1.0 - t).powi(6)
                } else {
                    1.0
                };
                let size = 11.0 * v.scale * grow.max(0.0);
                let at = v.at(pos2(rect.right() - 22.0, rect.top() + 22.0));
                painter.circle_filled(at, size, status_color(if good { 0 } else { 3 }));
                let line = Stroke::new(2.4 * v.scale, Color32::WHITE);
                let ends = if good {
                    [(-0.45, 0.02), (-0.1, 0.36), (-0.1, 0.36), (0.48, -0.32)]
                } else {
                    [(-0.34, -0.34), (0.34, 0.34), (0.34, -0.34), (-0.34, 0.34)]
                };
                for pair in ends.chunks(2) {
                    painter.line_segment(
                        [
                            at + vec2(pair[0].0, pair[0].1) * size,
                            at + vec2(pair[1].0, pair[1].1) * size,
                        ],
                        line,
                    );
                }
            }
        }

        // Uçan kâğıtlar
        let place = |agent: Option<Agent>| match agent {
            Some(agent) => present
                .iter()
                .find(|(other, ..)| *other == agent)
                .map(|(_, at, ..)| *at - vec2(0.0, 60.0)),
            // CTO'nun teslimi karar panosuna gider.
            None => tower.meeting_room().map(|room| room.min + vec2(66.0, 55.0)),
        };
        for flight in self.flights.iter().filter(|_| !reduced) {
            let t = (clock - flight.start) / 1.2;
            let (Some(from), Some(to)) = (place(Some(flight.from)), place(flight.to)) else {
                continue;
            };
            if !(0.0..1.0).contains(&t) {
                continue;
            }
            let spot = |t: f32| {
                let ease = t * t * (3.0 - 2.0 * t);
                let bend = (ease * std::f32::consts::PI).sin() * 46.0;
                v.at(from + (to - from) * ease - vec2(bend, bend * 0.4))
            };
            let tint = identity(flight.from);
            for i in 1..7 {
                let back = t - i as f32 * 0.035;
                if back > 0.0 {
                    painter.circle_filled(
                        spot(back),
                        (4.4 - i as f32 * 0.55) * v.scale,
                        tint.gamma_multiply(0.55 - i as f32 * 0.07),
                    );
                }
            }
            let sheet = Rect::from_center_size(spot(t), vec2(24.0, 17.0) * v.scale);
            painter.rect_filled(sheet.expand(1.6 * v.scale), 3.0 * v.scale, tint);
            painter.rect_filled(sheet, 2.0 * v.scale, Color32::WHITE);
            let fold = Stroke::new(1.5 * v.scale, tint);
            painter.line_segment([sheet.left_top(), sheet.center()], fold);
            painter.line_segment([sheet.right_top(), sheet.center()], fold);
        }

        // Konuşma balonları: en yeni üç kişi metniyle, ötekiler üç noktayla
        let mut speakers: Vec<_> = present
            .iter()
            .filter(|(agent, ..)| cast.live.contains_key(agent))
            .map(|(agent, at, ..)| (*agent, *at, cast.talks.get(agent)))
            .collect();
        speakers.sort_by_key(|(_, _, talk)| {
            (
                talk.is_some_and(|t| !t.text.is_empty()),
                talk.map(|t| t.since),
            )
        });
        let quiet = speakers.len().saturating_sub(3);
        for (i, (agent, at, talk)) in speakers.iter().enumerate() {
            // Bilgisayar başındakinin balonu ekranını kapatmasın diye üstünde ve kısadır.
            let typing = !guests.contains(agent) && session.status(*agent).group() == 0;
            let tip = v.at(*at - vec2(0.0, if typing { 124.0 } else { 96.0 }));
            let edge = identity(*agent);
            let said = talk
                .filter(|_| !typing && i >= quiet && v.scale > 0.4)
                .map_or_else(String::new, |talk| {
                    if talk.text.is_empty() {
                        shorten(&talk.phase, 60)
                    } else {
                        tail(&talk.text, 84)
                    }
                });
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = 190.0;
            if i >= quiet && v.scale > 0.4 {
                let (model, color) = brand(&cast.live[agent]);
                job.append(
                    &model,
                    0.0,
                    egui::TextFormat::simple(FontId::new(10.5, pen.bold.clone()), color),
                );
            }
            if !said.is_empty() {
                job.append(
                    &format!("\n{said}"),
                    0.0,
                    egui::TextFormat::simple(FontId::proportional(12.0), rgb(0x17203a)),
                );
            }
            let dots = said.is_empty();
            let galley = painter.layout_job(job);
            let size = vec2(
                galley.size().x.max(30.0) + 18.0,
                galley.size().y + if dots { 16.0 } else { 10.0 },
            );
            let mut bubble = Rect::from_center_size(tip - vec2(0.0, size.y * 0.5 + 7.0), size);
            let shift = (area.left() + 6.0 - bubble.left()).max(0.0)
                - (bubble.right() - area.right() + 6.0).max(0.0);
            bubble = bubble.translate(vec2(shift, (area.top() + 4.0 - bubble.top()).max(0.0)));
            painter.rect_filled(
                bubble.translate(vec2(0.0, 2.0)).expand(1.0),
                11.0,
                Color32::from_rgba_unmultiplied(20, 40, 90, 34),
            );
            let base = pos2(
                tip.x.clamp(bubble.left() + 12.0, bubble.right() - 12.0),
                bubble.bottom() - 1.0,
            );
            painter.add(Shape::convex_polygon(
                vec![
                    base + vec2(0.0, 9.0),
                    base + vec2(-7.0, 0.0),
                    base + vec2(7.0, 0.0),
                ],
                edge,
                Stroke::NONE,
            ));
            painter.rect_filled(bubble, 10.0, Color32::WHITE);
            painter.rect_stroke(bubble, 10.0, Stroke::new(1.6_f32, edge), StrokeKind::Inside);
            painter.galley(bubble.min + vec2(9.0, 5.0), galley, rgb(0x17203a));
            if dots {
                for n in 0..3 {
                    let hop = ((time * 5.0 - n as f32 * 0.7).sin()).max(0.0) * 3.0;
                    painter.circle_filled(
                        pos2(
                            bubble.center().x + (n as f32 - 1.0) * 8.0,
                            bubble.bottom() - 9.0 - hop,
                        ),
                        2.5,
                        edge,
                    );
                }
            }
        }

        if !reduced && ui.input(|i| i.viewport().minimized != Some(true)) {
            let brisk = moving || travel.abs() > 0.02 || !self.flights.is_empty();
            let pace = if brisk {
                16
            } else if ui.input(|i| i.focused) {
                33
            } else {
                120
            };
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(pace));
        } else if !cast.live.is_empty() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(300));
        }
        if !response.clicked() {
            return None;
        }
        let pointer = response.interact_pointer_pos()?;
        hits.iter()
            .rev()
            .find_map(|(selection, rect)| rect.contains(pointer).then_some(*selection))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::org;

    #[test]
    fn floors_follow_rank_and_everyone_has_a_desk() {
        for count in [1, 3, 21, 64] {
            let org = org::resolve(&vec![AgentSettings::default(); count], &[]);
            let area = vec2(1000.0, 720.0);
            let (tower, scale) = Tower::fit(&org, area);
            assert!(tower.width * scale <= area.x && tower.height * scale <= area.y);
            assert_eq!(tower.floors[0].kind, Kind::Lounge);
            assert_eq!(tower.floors[1].kind, Kind::Office(Level::Cto));
            assert!(tower.meeting_room().is_some_and(|r| r.width() > 300.0));
            let ranks: Vec<_> = tower
                .floors
                .iter()
                .filter_map(|f| match f.kind {
                    Kind::Office(level) => Some(level),
                    Kind::Lounge => None,
                })
                .collect();
            assert!(ranks.is_sorted());
            let mut desks: Vec<Pos2> = Vec::new();
            for floor in &tower.floors {
                for slot in 0..floor.people.len() {
                    let at = tower.desk(floor, slot);
                    assert!(at.x > SIDE && at.x < tower.width - SHAFT);
                    assert!(desks.iter().all(|other| other.distance(at) > 120.0));
                    desks.push(at);
                }
            }
            assert_eq!(desks.len(), count);
        }
    }

    #[test]
    fn everyone_can_rest_without_overlapping() {
        for count in [1, 3, 21, 64] {
            let org = org::resolve(&vec![AgentSettings::default(); count], &[]);
            let (tower, _) = Tower::fit(&org, vec2(1000.0, 720.0));
            let hall = tower.floors[0].top..tower.floors[0].top + CELL.y;
            for turn in [0, 1, 7] {
                let spots: Vec<_> = (0..count).map(|i| tower.lounge(i, count, turn)).collect();
                for (i, spot) in spots.iter().enumerate() {
                    assert!(hall.contains(&spot.at.y));
                    assert!(spot.at.x > SIDE && spot.at.x < tower.width - SHAFT);
                    assert!(
                        spots[..i]
                            .iter()
                            .all(|other| other.at.distance(spot.at) > 15.0)
                    );
                }
            }
        }
        for status in [Status::Idle, Status::Done, Status::Waiting] {
            assert!(rests(status));
        }
        for status in [Status::Coding, Status::Reviewing, Status::Supervising] {
            assert!(!rests(status));
        }
    }

    #[test]
    fn workers_face_the_screen_and_games_need_two() {
        assert!(Pose::work(2.0, 3).back);
        let game = Some((Corner::PingPong, 0));
        assert!(Pose::rest(1.0, 0, game, true).hold == Hold::Paddle(1));
        assert!(Pose::rest(1.0, 0, game, false).hold == Hold::Cup);
    }

    #[test]
    fn neighbours_are_easy_to_tell_apart() {
        let team: Vec<_> = Agent::roster(64).map(look).collect();
        for (i, one) in team.iter().enumerate() {
            for other in &team[i + 1..] {
                assert_ne!(one, other);
            }
            let next = &team[(i + 1).min(63)];
            assert!(i == 63 || one.jacket != next.jacket);
        }
    }

    #[test]
    fn model_names_show_who_really_answered() {
        for (label, short) in [
            (
                "OpenCode · nvidia/nvidia/nemotron-3.5-super",
                "Nvidia · nemotron-3.5-super",
            ),
            ("OpenCode · opencode/mimo-free", "Ücretsiz · mimo-free"),
            ("OpenCode · ollama/qwen3.5:4b", "Yerel · qwen3.5:4b"),
            ("Claude Code · opus", "Claude · opus"),
            ("Demo", "Demo"),
        ] {
            assert_eq!(brand(label).0, short);
        }
    }

    #[test]
    fn idle_people_breathe_unless_motion_is_reduced() {
        let breaths: Vec<_> = (0..20)
            .map(|i| Pose::idle(i as f32 * 0.2, 3, false).breath)
            .collect();
        let spread = breaths.iter().copied().fold(0.0, f32::max)
            - breaths.iter().copied().fold(1.0, f32::min);
        assert!(spread > 0.8);
        assert_eq!(Pose::idle(4.0, 3, true).breath, 0.0);
    }

    #[test]
    fn drawing_follows_company_size() {
        let ctx = egui::Context::default();
        let mut scene = Scene::default();
        let mut shapes = Vec::new();
        for count in [5, 1, 64] {
            let settings = vec![AgentSettings::default(); count];
            let org = org::resolve(&settings, &[]);
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
                ..Default::default()
            };
            scene.snap();
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let cast = Cast {
                        session: &Session::default(),
                        org: &org,
                        settings: &settings,
                        live: &HashMap::new(),
                        talks: &HashMap::new(),
                        dark: count == 5,
                    };
                    scene.draw(ui, &cast, true);
                });
            });
            assert_eq!(scene.positions.len(), count);
            shapes.push(output.shapes.len());
        }
        assert!(shapes[1] < shapes[0] && shapes[0] < shapes[2]);
    }
}
