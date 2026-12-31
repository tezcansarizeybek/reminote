mod art;
mod games;
mod sim;
mod sound;
use crate::common::{self, now, tr};
use art::{Art, c};
use chrono::Timelike;
use eframe::egui::*;
use games::Game;
use sim::Baby;
const FILE: &str = "baby.json";
fn places() -> [&'static str; 8] {
    [
        tr("Oda", "Room"),
        tr("Mutfak", "Kitchen"),
        tr("Banyo", "Bath"),
        tr("Yatak odası", "Bedroom"),
        tr("Oyun", "Play"),
        tr("Dolap", "Closet"),
        tr("Mağaza", "Shop"),
        tr("Günlük", "Diary"),
    ]
}
fn needs() -> [&'static str; 9] {
    [
        tr("Tokluk", "Food"),
        tr("Sıvı", "Milk"),
        tr("Enerji", "Energy"),
        tr("Temizlik", "Clean"),
        tr("Bez", "Diaper"),
        tr("Neşe", "Fun"),
        tr("Sevgi", "Love"),
        tr("Konfor", "Comfort"),
        tr("Sağlık", "Health"),
    ]
}
fn foods() -> [&'static str; 6] {
    [
        tr("Süt", "Milk"),
        tr("Püre", "Purée"),
        tr("Muz", "Banana"),
        tr("Çorba", "Soup"),
        tr("Yoğurt", "Yoghurt"),
        tr("Bal", "Honey"),
    ]
}
fn tools() -> [&'static str; 11] {
    [
        tr("Okşa", "Stroke"),
        tr("Gaz çıkar", "Pat back"),
        tr("Sünger", "Sponge"),
        tr("Bez değiştir", "Diaper"),
        tr("Diş fırçası", "Toothbrush"),
        tr("Tarak", "Comb"),
        tr("Duş", "Shower"),
        tr("Salla", "Rock"),
        tr("Termometre", "Thermometer"),
        tr("İlaç", "Medicine"),
        tr("Doktor", "Doctor"),
    ]
}
fn slots() -> [&'static str; 16] {
    [
        tr("Tulum", "Onesie"),
        tr("Üst", "Top"),
        tr("Alt", "Bottom"),
        tr("Elbise", "Dress"),
        tr("Çorap", "Socks"),
        tr("Şapka", "Hat"),
        tr("Gözlük", "Glasses"),
        tr("Önlük", "Bib"),
        tr("Fiyonk", "Bow"),
        tr("Duvar", "Wall"),
        tr("Zemin", "Floor"),
        tr("Beşik", "Cot"),
        tr("Lamba", "Lamp"),
        tr("Halı", "Rug"),
        tr("Top", "Ball"),
        tr("Ayıcık", "Bear"),
    ]
}
#[derive(Default)]
struct App {
    b: Baby,
    place: usize,
    edit: bool,
    shop: usize,
    game: Option<Game>,
    last_save: f64,
    dirty: bool,
    action: Option<usize>,
    active: usize,
    until: f64,
    message: String,
    msg_until: f64,
    emotion: [f32; 6],
    gaze: Vec2,
    foam: f32,
    dark: bool,
    song: bool,
    forced: Option<usize>,
    preview: bool,
    progress: f32,
}
pub fn open() -> common::Result<()> {
    let title = tr("Bebeğim", "My baby");
    let Some(_lock) = common::only_one("baby", title)? else {
        return Ok(());
    };
    let b: Baby = common::load(FILE).unwrap_or_default();
    let app = App {
        edit: !b.ready,
        b,
        ..Default::default()
    };
    let size = [980., 720.];
    #[cfg(debug_assertions)]
    let (app, size) = {
        let mut a = app;
        let mut dims = size;
        if let Ok(v) = std::env::var("REMINOTE_VIEW") {
            a.preview = true;
            a.b = Baby::default();
            a.b.ready = true;
            a.edit = false;
            for token in v.split('-') {
                if let Some(i) = [
                    "room", "kitchen", "bath", "bedroom", "play", "closet", "shop", "diary",
                ]
                .iter()
                .position(|s| *s == token)
                {
                    a.place = i
                }
                if let Some(i) = ["happy", "asleep", "crying", "ill", "disgust", "eating"]
                    .iter()
                    .position(|s| *s == token)
                {
                    if i == 3 {
                        a.b.sick = 2;
                        a.b.needs[8] = 0.45
                    }
                    a.forced = Some(i);
                    a.dark = i == 1;
                    a.emotion[i] = 1.
                }
                if let Some(i) = ["basket", "bubble", "memory", "repeat"]
                    .iter()
                    .position(|s| *s == token)
                {
                    a.place = 4;
                    a.game = Some(Game::new(i, 0.))
                }
                match token {
                    "min" => dims = [720., 540.],
                    "edit" => a.edit = true,
                    "sitting" => a.b.days = 8.,
                    "three" => a.b.days = 4.,
                    "year" => a.b.days = 15.,
                    "toddler" => a.b.days = 30.,
                    "rose" => {
                        a.b.clothes = [0, 0, 0, 2, 2, 0, 0, 0, 2];
                        a.b.look = [1, 2, 1, 1, 0]
                    }
                    "blue" => {
                        a.b.clothes = [0, 3, 3, 0, 3, 3, 3, 1, 0];
                        a.b.look = [2, 1, 0, 2, 1]
                    }
                    _ => {}
                }
            }
            a.b.last = now() - 1.;
        }
        (a, dims)
    };
    common::show(
        common::window(title, size).with_min_inner_size([720., 540.]),
        move |cc| {
            cc.egui_ctx.set_visuals(Visuals::light());
            app
        },
    )
}
fn panel() -> Frame {
    Frame::new()
        .fill(Color32::from_white_alpha(228))
        .corner_radius(17.)
        .inner_margin(11)
}
impl App {
    fn save(&mut self) {
        if !self.preview
            && let Err(err) = common::save(FILE, &self.b)
        {
            eprintln!("{err}")
        }
        self.last_save = now();
        self.dirty = false;
    }
    fn say(&mut self, s: impl Into<String>, t: f64) {
        self.message = s.into();
        self.msg_until = t + 3.;
    }
    fn use_tool(&mut self, i: usize, t: f64) {
        self.dirty = true;
        if i == 0 && !self.song && !self.b.asleep {
            sound::play(1)
        }
        self.active = i;
        self.until = t + 1.6;
        if i >= 11 {
            let msg = match self.b.feed(i - 11) {
                Ok(true) => {
                    if i == 13 {
                        tr("Muz en sevdiğim!", "Banana is my favourite!")
                    } else {
                        tr("Nefis!", "Yum!")
                    }
                }
                Ok(false) => {
                    self.active = 19;
                    tr("Çorbayı pek sevmedim.", "Soup isn't my favourite.")
                }
                Err(k) => {
                    self.active = 20;
                    [
                        tr("6. ayda deneyelim.", "Let's try at six months."),
                        tr(
                            "Bal için bir yaşımı bekleyelim.",
                            "Let's wait until my first birthday for honey.",
                        ),
                        tr("Mağazadan alalım.", "Let's visit the shop."),
                        tr("Doydum!", "I'm full!"),
                        tr("Önce gazımı çıkar.", "Pat my back first."),
                    ][k]
                }
            };
            self.say(msg, t);
            return;
        }
        match i {
            2 => self.foam = 1.,
            6 => {
                if self.foam > 0. {
                    self.b.care(2);
                    self.foam = 0.
                } else {
                    self.say(tr("Önce sünger", "Sponge first"), t)
                }
            }
            7 => {
                self.b.rock();
                self.dark = true
            }
            8 => self.say(
                match self.b.sick {
                    1 => tr("37.6 °C · Nezle", "37.6 °C · Cold"),
                    2 => tr("38.7 °C · Ateş", "38.7 °C · Fever"),
                    _ => "36.6 °C",
                },
                t,
            ),
            9 | 10 => {
                if self.b.sick > 0 {
                    self.b.care(9);
                    self.say(tr("Daha iyiyim", "Feeling better"), t)
                } else {
                    self.say(tr("İyiyim!", "I'm well!"), t)
                }
            }
            _ => self.b.care(i),
        }
    }
    fn profile(&mut self, ui: &mut Ui) {
        ui.heading(tr("Bebeğim", "My baby"));
        ui.add(
            TextEdit::singleline(&mut self.b.name)
                .char_limit(18)
                .desired_width(152.),
        );
        let labels = [
            tr("Ten", "Skin"),
            tr("Göz", "Eyes"),
            tr("Saç", "Hair"),
            tr("Model", "Style"),
            tr("Cinsiyet", "Gender"),
        ];
        for (i, v) in self.b.look.iter_mut().enumerate() {
            let choice = if i == 4 {
                [tr("Nötr", "Neutral"), tr("Kız", "Girl"), tr("Erkek", "Boy")][*v].to_string()
            } else {
                format!("{}", *v + 1)
            };
            if ui
                .add_sized(
                    [157., 29.],
                    Button::new(format!("{}    ‹  {}  ›", labels[i], choice)),
                )
                .clicked()
            {
                *v = (*v + 1) % if i < 3 { 4 } else { 3 };
                self.dirty = true
            }
        }
        if ui.button(tr("Kaydet", "Save")).clicked() {
            self.edit = false;
            self.b.ready = true;
            self.dirty = true
        }
    }
    fn catalog(&mut self, ui: &mut Ui, t: f64) {
        let shop = self.place == 6;
        if shop {
            ui.horizontal(|ui| {
                for (i, label) in [tr("Giyim", "Wear"), tr("Ev", "Home"), tr("Gıda", "Food")]
                    .iter()
                    .enumerate()
                {
                    if ui.selectable_label(self.shop == i, *label).clicked() {
                        self.shop = i
                    }
                }
            });
        }
        if shop && self.shop == 2 {
            for (i, f) in foods().iter().enumerate() {
                if ui
                    .button(format!("{} +3   ·   {}", f, if i == 0 { 0 } else { 3 }))
                    .clicked()
                    && (i == 0 || self.b.coins >= 3)
                {
                    if i != 0 {
                        self.b.coins -= 3
                    }
                    self.b.stock[i] += 3;
                    self.dirty = true
                }
            }
            return;
        }
        ui.label(if shop {
            tr("Parça başı 8 altın", "8 coins each")
        } else {
            tr("Tekrar seçerek çıkar", "Select again to remove")
        });
        for (i, label) in slots().iter().enumerate() {
            if shop && i / 9 != self.shop {
                continue;
            }
            ui.horizontal(|ui| {
                ui.add_sized([53., 18.], Label::new(*label));
                for j in 1..=if i < 9 { 4 } else { 3 } {
                    let bit = 1u64 << (i * 4 + j - 1);
                    let owned = j == 1 || self.b.owned & bit != 0;
                    let v = if i < 9 {
                        self.b.clothes[i]
                    } else {
                        self.b.decor[i - 9]
                    };
                    let (r, response) = ui.allocate_exact_size(vec2(20., 19.), Sense::click());
                    ui.painter().circle_filled(
                        r.center(),
                        8.,
                        c(if i < 9 {
                            [0x72b7ae, 0xf39992, 0x90a9e4, 0xf1bb56][j - 1]
                        } else {
                            [0xbfd7cd, 0xd6cfe7, 0xe6bbaf][j - 1]
                        }),
                    );
                    if !owned {
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            "+",
                            FontId::proportional(15.),
                            Color32::BLACK,
                        );
                    }
                    if v == j {
                        ui.painter()
                            .circle_stroke(r.center(), 9., (1.5, c(0x354c49)));
                    }
                    if response.clicked() {
                        if !owned {
                            if !shop {
                                self.say(tr("Mağazada", "In the shop"), t);
                                continue;
                            }
                            if self.b.coins < 8 {
                                self.say(tr("Altın yetersiz", "Need more coins"), t);
                                continue;
                            }
                            self.b.coins -= 8;
                            self.b.owned |= bit;
                        }
                        let next = if v == j { 0 } else { j };
                        if i < 9 {
                            self.b.clothes[i] = next;
                            if next > 0 {
                                match i {
                                    3 => self.b.clothes[..3].fill(0),
                                    0 => {
                                        self.b.clothes[1] = 0;
                                        self.b.clothes[3] = 0
                                    }
                                    1 | 2 => self.b.clothes[3] = 0,
                                    _ => {}
                                }
                            }
                        } else {
                            self.b.decor[i - 9] = next
                        }
                        self.dirty = true;
                    }
                }
            });
        }
    }
    fn sidebar(&mut self, ui: &mut Ui, t: f64) {
        ui.set_width(161.);
        ui.spacing_mut().item_spacing = vec2(6., 3.);
        ui.spacing_mut().button_padding = vec2(5., 4.);
        if self.edit {
            self.profile(ui);
            return;
        }
        ui.heading(format!("{}  ·  {}", places()[self.place], self.b.coins));
        if self.b.hospital > 0. {
            ui.label(tr("Hastanede dinleniyorum", "Resting in hospital"));
            return;
        }
        match self.place {
            4 => {
                for (i, label) in games::titles().iter().enumerate() {
                    if ui
                        .add_enabled(
                            self.b.playable(),
                            Button::new(format!("{}    ·    {}", label, self.b.best[i]))
                                .min_size(vec2(158., 37.)),
                        )
                        .clicked()
                    {
                        self.game = Some(Game::new(i, t))
                    }
                }
                if !self.b.playable() {
                    ui.label(tr(
                        "Önce iyileşip dinlenmeliyim.",
                        "I need rest and care first.",
                    ));
                }
            }
            5 | 6 => self.catalog(ui, t),
            7 => {
                let (kg, cm) = self.b.size();
                ui.label(format!(
                    "{} · {} {}",
                    self.b.name,
                    self.b.days as u32,
                    tr("gün", "days")
                ));
                ui.label(
                    [
                        tr("Yenidoğan", "Newborn"),
                        tr("3 aylık", "3 months"),
                        tr("6 aylık", "6 months"),
                        tr("1 yaş", "1 year"),
                        tr("Çocuk", "Toddler"),
                    ][self.b.stage()],
                );
                ui.label(format!("{kg:0.1} kg · {cm:0.0} cm"));
                for &(day, i) in &self.b.diary {
                    ui.label(format!(
                        "{} {} · {}",
                        tr("Gün", "Day"),
                        day,
                        [
                            tr("İlk gülüş", "First smile"),
                            tr("İlk diş", "First tooth"),
                            tr("İlk sözcük", "First word"),
                            tr("İlk adım", "First step")
                        ][i]
                    ));
                }
            }
            _ => {
                ui.label(tr("Bebeğe sürükle", "Drag to baby"));
                let list: &[usize] = match self.place {
                    1 => &[11, 12, 13, 14, 15, 16, 1],
                    2 => &[2, 6, 4, 5],
                    3 => &[7, 0],
                    _ => &[0, 1, 3, 5, 8, 9, 10],
                };
                for &i in list {
                    let label = if i >= 11 {
                        format!("{}   ×{}", foods()[i - 11], self.b.stock[i - 11])
                    } else {
                        tools()[i].to_owned()
                    };
                    let r = ui.add_sized(
                        [158., 30.],
                        Button::new(label).sense(Sense::click_and_drag()),
                    );
                    if r.drag_started() {
                        self.action = Some(i);
                        self.progress = 0.
                    }
                    if r.clicked() {
                        if i == 10 {
                            self.use_tool(i, t)
                        } else {
                            self.say(tr("Tut ve sürükle", "Hold and drag"), t)
                        }
                    }
                }
                if self.place == 3 {
                    if ui.button(tr("Lamba", "Lamp")).clicked() {
                        self.dark = !self.dark
                    }
                    if ui
                        .toggle_value(&mut self.song, tr("Ninni", "Lullaby"))
                        .changed()
                    {
                        sound::play(if self.song { 0 } else { 6 });
                        if self.song {
                            self.b.rock();
                            self.dark = true;
                            self.dirty = true
                        }
                    }
                }
                if self.b.asleep && ui.button(tr("Uyandır", "Wake")).clicked() {
                    self.b.asleep = false;
                    self.b.sleep_until = 0.;
                    self.dark = false;
                    sound::play(6);
                    self.song = false;
                    self.dirty = true
                }
                if self.place == 0 && ui.button(tr("Ad ve görünüm", "Name and look")).clicked() {
                    self.edit = true
                }
            }
        }
    }
    fn scene(&mut self, ui: &mut Ui, r: Rect, t: f64, dt: f32) {
        let p = ui.painter().clone();
        let s = (r.height() / 498.).min(r.width() / 700.);
        let bath = self.place == 2;
        let rocking = self.action == Some(7) || self.song;
        let a = Art {
            p: &p,
            o: r.center() + vec2(91., -51. * s),
            s,
        };
        a.room(
            &self.b,
            !(7..19).contains(&chrono::Local::now().hour()),
            bath,
        );
        let a = Art {
            o: a.o
                + vec2(
                    if rocking {
                        (t as f32 * 3.).sin() * 12.
                    } else {
                        0.
                    },
                    0.,
                ),
            ..a
        };
        let (mouse, down, motion) = ui.input(|i| {
            (
                i.pointer.hover_pos().unwrap_or(a.o),
                i.pointer.primary_down(),
                i.pointer.delta().length(),
            )
        });
        let q = (mouse - a.o) / s;

        self.gaze += (q / q.length().max(140.) - self.gaze) * (dt * 8.).min(1.);
        let active = t < self.until;
        let crying = self.b.needs[..7].iter().any(|v| *v < 0.16);
        let targets = [
            active && self.active < 8,
            self.b.asleep,
            crying && !self.b.asleep,
            self.b.sick > 0,
            active && self.active == 19,
            active && (11..17).contains(&self.active),
        ];
        for (i, v) in self.emotion.iter_mut().enumerate() {
            let goal = self.forced.map_or(targets[i], |j| i == j);
            *v += (goal as u8 as f32 - *v) * (dt * 6.).min(1.)
        }
        if self.b.hospital == 0. && self.game.is_none() {
            a.baby(
                &self.b,
                t as f32,
                self.gaze,
                self.emotion,
                bath.then_some(self.foam),
                if active {
                    (t as f32 * 15.).sin().abs()
                } else {
                    0.
                },
            )
        }
        if self.dark {
            p.rect_filled(r, 0., Color32::from_black_alpha(88));
        }
        if self.song {
            for i in 0..3 {
                let y = 10. - ((t as f32 * 40. + i as f32 * 43.) % 130.);
                a.ball(141., y, 7., 5., 0xffedaf, 0xe0ad65);
                a.line([147., y], [147., y - 24.], 3., 0xffedaf)
            }
        }
        if !self.edit && self.game.is_none() && self.b.hospital == 0. {
            if let Some(i) = self.action {
                let (y, radius) = match i {
                    4 | 11..=16 => (54., 37.),
                    3 => (175., 58.),
                    5 => (-85., 68.),
                    8 => (-37., 65.),
                    1 | 7 => (110., 84.),
                    _ => (30., 113.),
                };
                p.circle_stroke(
                    a.pt(0., y),
                    radius * s,
                    (2., Color32::from_white_alpha(170)),
                );
                if (q - vec2(0., y)).length() < radius {
                    self.progress += if matches!(i, 0 | 1 | 2 | 5 | 7) {
                        motion / 75. + dt * 1.3
                    } else {
                        dt * 8.
                    };
                    if self.progress >= 1. || !down {
                        self.use_tool(i, t);
                        self.action = None;
                    }
                }
                let tool = Art { p: &p, o: mouse, s };
                match i {
                    11 => {
                        tool.rect(35., 0., 54., 29., 9., 0xfff4da);
                        tool.rect(12., 0., 9., 31., 4., 0x78c9c1);
                        tool.ball(3., 0., 8., 6., 0xffca92, 0xc88b70)
                    }
                    12..=16 => {
                        tool.rect(33., 0., 63., 7., 3., 0x8faaa9);
                        tool.ball(0., 0., 14., 10., 0xffd781, 0xa9967b)
                    }
                    6 => {
                        for j in -2..3 {
                            tool.line([0., -21.], [j as f32 * 9., 17.], 2., 0x74cbea)
                        }
                    }
                    2 => tool.rect(0., 0., 46., 30., 10., 0xffd76a),
                    3 => tool.rect(0., 0., 68., 45., 17., 0xfafafa),
                    4 | 5 => {
                        tool.rect(18., 0., 60., 9., 4., 0x8bd9dc);
                        for j in 0..6 {
                            tool.rect(j as f32 * 4. - 10., -7., 3., 12., 1., 0xffffff)
                        }
                    }
                    8 | 9 => {
                        tool.rect(22., 0., 52., 14., 6., 0xffffff);
                        tool.rect(11., 0., 23., 5., 2., 0xe57667)
                    }
                    _ => tool.ball(0., 0., 17., 21., 0xffe2bf, 0xd8956d),
                }
            } else if down && motion > 0. && q.length() < 98. && t > self.until {
                self.use_tool(0, t)
            }
        }
        if !down {
            self.action = None
        }
        if self.game.is_some() {
            return;
        }
        let mut msg = format!(
            "{}    ·    {} °C    ·    {} {}",
            self.b.name,
            self.b.temp(),
            self.b.coins,
            tr("altın", "coins")
        );
        if self.b.hospital > 0. {
            msg = format!(
                "{}   {:0.1} h",
                tr("Hastane", "Hospital"),
                (self.b.hospital - self.b.last) / 3600.
            )
        } else if t < self.msg_until {
            msg = self.message.clone()
        } else if self.b.sick > 0 {
            msg = tr("Hastayım · Doktor", "I'm sick · Doctor").into()
        } else if self.b.burp {
            msg = tr("Gazımı çıkar", "Pat my back").into()
        } else if let Some(i) = self.b.needs.iter().position(|v| *v < 0.22) {
            msg = format!("{} · {}", tr("İhtiyaç", "Need"), needs()[i])
        } else if active && self.active == 0 {
            msg = tr("Hihihi!", "Hee hee!").into()
        }
        let bar = Rect::from_center_size(pos2(a.o.x, r.top() + 19.), vec2(336., 30.));
        p.rect_filled(bar, 15., Color32::from_white_alpha(219));
        p.text(
            bar.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(14.),
            c(0x4a413a),
        );
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let (t, dt) = ctx.input(|i| (i.time, i.stable_dt));
        crate::common::animate(ctx, if self.game.is_some() { 60. } else { 30. });
        let sleeping = self.b.asleep;
        if self.b.ready {
            self.b
                .advance(now(), chrono::Local::now().offset().local_minus_utc())
        }
        if sleeping && !self.b.asleep {
            self.dark = false
        }
        if self.song && !self.b.asleep {
            sound::play(6);
            self.song = false;
            self.dark = false
        }
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let r = ui.max_rect();
            let middle = Rect::from_min_max(r.min + vec2(0., 56.), r.max - vec2(0., 49.));
            self.scene(ui, middle, t, dt);
            let p = ui.painter().clone();
            for (i, label) in needs().iter().enumerate() {
                let w = r.width() / 9.;
                let x = w * (i as f32 + 0.5);
                let cell = Rect::from_center_size(pos2(x, 29.), vec2(w - 5., 46.));
                p.rect_filled(cell, 12., Color32::from_white_alpha(230));
                let v = self.b.needs[i];
                let col = if v < 0.25 { 0xd25c54 } else { 0x40877a };
                let a = Art {
                    p: &p,
                    o: pos2(x - w * 0.34, 22.),
                    s: 0.54,
                };
                match i {
                    0 => {
                        a.ball(0., 2., 10., 10., col, col);
                        a.line([0., -6.], [4., -13.], 3., col)
                    }
                    1 => a.ball(0., 0., 7., 12., col, col),
                    2 => {
                        a.rect(0., 0., 19., 13., 3., col);
                        a.rect(10., 0., 4., 6., 1., col)
                    }
                    3 => {
                        for j in 0..3 {
                            a.ball(
                                j as f32 * 7. - 7.,
                                (j % 2) as f32 * 8. - 5.,
                                5.,
                                5.,
                                col,
                                col,
                            )
                        }
                    }
                    4 => a.rect(0., 0., 20., 16., 6., col),
                    5 => {
                        a.arc(0., 0., 10., 8., 3., col);
                        for x in [-5., 5.] {
                            a.ball(x, -5., 2., 3., col, col)
                        }
                    }
                    6 => {
                        for x in [-4., 4.] {
                            a.ball(x, -2., 7., 8., col, col);
                            a.line([x, 0.], [0., 9.], 7., col)
                        }
                    }
                    7 => a.ball(0., 0., 11., 11., col, col),
                    _ => {
                        a.rect(0., 0., 7., 21., 1., col);
                        a.rect(0., 0., 21., 7., 1., col)
                    }
                }
                p.text(
                    pos2(x + 6., 22.),
                    Align2::CENTER_CENTER,
                    *label,
                    FontId::proportional(12.),
                    c(0x324846),
                );
                for (f, color) in [(1., 0xdddeda), (v, col)] {
                    p.rect_filled(
                        Rect::from_min_size(pos2(cell.left() + 8., 37.), vec2((w - 21.) * f, 5.)),
                        3.,
                        c(color),
                    );
                }
            }
            for (i, label) in places().iter().enumerate() {
                let w = r.width() / 8.;
                let rect = Rect::from_center_size(
                    pos2(w * (i as f32 + 0.5), r.bottom() - 25.),
                    vec2(w - 6., 39.),
                );
                if ui
                    .put(
                        rect,
                        Button::new(*label)
                            .corner_radius(13.)
                            .fill(if i == self.place {
                                c(0x97d2be)
                            } else {
                                c(0xfffaf5)
                            }),
                    )
                    .clicked()
                    && self.b.ready
                {
                    if let Some(g) = &mut self.game {
                        g.ui_exit(&mut self.b);
                        self.dirty = true
                    }
                    self.game = None;
                    self.place = i;
                    self.edit = false;
                    self.action = None;
                }
            }
            if let Some(g) = &mut self.game {
                let rect = Rect::from_center_size(middle.center(), vec2(530., 368.));
                p.rect_filled(rect, 20., c(0xfffbf6));
                let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
                let before = self.b.coins;
                if g.ui(&mut child, &mut self.b, t) {
                    self.game = None;
                    self.dirty = true
                }
                self.dirty |= before != self.b.coins;
            } else {
                let rect = Rect::from_min_size(
                    middle.min + vec2(9., 9.),
                    vec2(185., middle.height() - 18.),
                );
                let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
                panel().show(&mut child, |ui| {
                    ScrollArea::vertical()
                        .max_height(rect.height() - 22.)
                        .show(ui, |ui| self.sidebar(ui, t));
                });
            }
        });
        if self.dirty || now() - self.last_save >= 10. {
            self.save()
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        sound::play(6);
        self.save()
    }
}
