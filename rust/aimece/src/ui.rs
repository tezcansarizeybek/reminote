use crate::{
    chat_view::{self, ChatView},
    model::{
        Agent, AgentSettings, Budget, Choice, Company, Connector, Decision, FREE, LOCAL, Level,
        Mode, NVIDIA, Opinion, Session, Stage, Status, Theme,
    },
    office::{self, Action, Snapshot, Start, Talk},
    org, panes,
    plugins::Offer,
    providers::routes,
    run::Request,
    scene::{self, Cast, Scene, Selection, identity, mix, status_color},
};
use eframe::egui::{
    self, Align, Color32, Frame, Layout, Margin, RichText, ScrollArea, Stroke, TextEdit, Vec2,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{mpsc, watch};

pub const ACCENT: u32 = 0x2f5df5;
pub const INK: u32 = 0x17203a;
pub const MUTED: u32 = 0x66728f;
pub const BORDER: u32 = 0xd8e0ee;
pub const PANEL: u32 = 0xffffff;
pub const BASE: u32 = 0xeef2f9;
pub const FIELD: u32 = 0xe4eaf5;
const RAISED: u32 = 0xe6ecf7;
pub const WARN: u32 = 0xb06a00;
pub const BAD: u32 = 0xc23b3b;
pub const GOOD: u32 = 0x0f8a5f;
const BOLD: &str = "bold";

static DARK: AtomicBool = AtomicBool::new(false);
pub fn dark() -> bool {
    DARK.load(Ordering::Relaxed)
}
/// Arayüz rengi. Kodda açık tema yazılıdır, koyu temada karşılığı kullanılır.
pub fn rgb(code: u32) -> Color32 {
    let code = match code {
        _ if !dark() => code,
        ACCENT => 0x7d9bff,
        INK => 0xe8ecf6,
        MUTED => 0x95a0ba,
        BORDER => 0x2b3346,
        PANEL => 0x181d29,
        BASE => 0x10141d,
        FIELD => 0x232a3a,
        RAISED => 0x2a3246,
        WARN => 0xefb563,
        BAD => 0xf28f8a,
        GOOD => 0x55d3a4,
        0x2c3654 => 0xc9d1e4,
        0x55617f => 0xaeb7cc,
        0x8a95ad | 0x9aa5ba => 0x7b86a0,
        0xd9e3ff => 0x2a3a6b,
        0xdcebf9 => 0x22304a,
        0xd6e0f4 => 0x333d55,
        0xc6d4f0 => 0x3d4966,
        0xc9d3e6 => 0x4a5570,
        0xf4f7fc => 0x12161f,
        0xfff4dc => 0x352b14,
        0xe6edff => 0x1d2849,
        0x3a4a78 => 0xaab9e6,
        0xb07a00 | 0x8a5f00 => 0xe9bc62,
        0xfffffe => 0x3a455f,
        other => other,
    };
    scene::rgb(code)
}
/// Kişi ve model renkleri koyu zeminde okunacak kadar açılır.
fn lift(color: Color32) -> Color32 {
    if dark() {
        mix(color, Color32::WHITE, 0.42)
    } else {
        color
    }
}
pub fn ink_of(agent: Agent) -> Color32 {
    if dark() {
        lift(identity(agent))
    } else {
        scene::ink_of(agent)
    }
}
fn level_ink(level: Level) -> Color32 {
    lift(scene::rgb(scene::level_color(level)))
}
pub fn brand(label: &str) -> (String, Color32) {
    let (name, color) = scene::brand(label);
    (name, lift(color))
}
/// Kişinin renginin zeminde kullanılan hafif tonu.
pub fn soft(tint: Color32) -> Color32 {
    mix(tint, rgb(PANEL), if dark() { 0.8 } else { 0.9 })
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Tab {
    Chat,
    Shared,
    Office,
    Company,
    Tasks,
    Memory,
    Settings,
}
pub struct App {
    send: mpsc::Sender<Action>,
    receive: watch::Receiver<Arc<Snapshot>>,
    scene: Scene,
    selection: Option<Selection>,
    tab: Tab,
    mode: Mode,
    goal: String,
    files: String,
    budget: Budget,
    budget_open: bool,
    picked: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
    reduced: bool,
    new_project: bool,
    project_name: String,
    project_folder: String,
    edit: Option<(String, String, String)>,
    /// Ekibin sorusuna yazılan yanıt ve soru dururken yeni hedef yazılıp yazılmadığı.
    reply: String,
    aside: bool,
    clear: bool,
    /// Kaldırma onayı bekleyen proje.
    removing: Option<i64>,
    draft: Option<(Company, Vec<AgentSettings>)>,
    draft_source: Option<(Company, Vec<AgentSettings>)>,
    roster_slider: Option<usize>,
    scene_roster: usize,
    data_folder: PathBuf,
    local_notice: String,
    /// Giriş penceresi bu açılışta kapatıldı.
    sign_later: bool,
    /// Çıkış onayı bekleyen istemci ve ardından yeniden giriş yapılıp yapılmayacağı.
    leaving: Option<(Connector, bool)>,
    seen_project: i64,
    seen_session: i64,
    /// Mesajların ekrana geldiği an. Yeni gelen yazılarak belirir.
    arrivals: Vec<f64>,
    talks: HashMap<Agent, Talk>,
    /// İzin bekleyen komut, bir kez haber verilir.
    asked: Option<Request>,
    /// Eklenmekte olan MCP sunucusunun adı ve komutu.
    server: (String, String),
    /// Seçilen aracın istediği ortam değişkenleri.
    server_needs: Vec<String>,
    tool_query: String,
    /// Eklenti arama kutusu ve eklenecek adres.
    plugin_query: String,
    plugin_address: String,
    chat: ChatView,
    /// Hafızaya yazılmakta olan bilgi ve her projede geçerli olup olmadığı.
    note: (String, bool),
    /// Giriş kutusundaki e-posta ve parola. Parola gönderilince silinir.
    login: (String, String),
    /// Klasörü seçilmekte olan proje.
    placing: Option<i64>,
    painted: Option<bool>,
}
impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, data_folder: PathBuf) -> Self {
        style(&cc.egui_ctx);
        let (send, receive) =
            office::spawn(cc.egui_ctx.clone(), data_folder.join("office.sqlite3"));
        Self {
            send,
            receive,
            scene: Scene::default(),
            selection: None,
            tab: Tab::Chat,
            mode: Mode::Both,
            goal: String::new(),
            files: String::new(),
            budget: Budget::default(),
            budget_open: false,
            picked: None,
            reduced: false,
            new_project: false,
            project_name: String::new(),
            project_folder: String::new(),
            edit: None,
            reply: String::new(),
            aside: false,
            clear: false,
            removing: None,
            draft: None,
            draft_source: None,
            roster_slider: None,
            scene_roster: 0,
            data_folder,
            local_notice: String::new(),
            sign_later: false,
            leaving: None,
            seen_project: 0,
            seen_session: 0,
            arrivals: Vec::new(),
            talks: HashMap::new(),
            asked: None,
            server: Default::default(),
            server_needs: Vec::new(),
            tool_query: String::new(),
            plugin_query: String::new(),
            plugin_address: String::new(),
            chat: ChatView::default(),
            note: Default::default(),
            login: Default::default(),
            placing: None,
            painted: None,
        }
    }
    fn action(&mut self, command: Action) {
        self.local_notice = match self.send.try_send(command) {
            Ok(()) => String::new(),
            Err(mpsc::error::TrySendError::Full(_)) => {
                "Komut kuyruğu dolu. Biraz bekleyip yeniden dene.".into()
            }
            Err(mpsc::error::TrySendError::Closed(_)) => "Yerel koordinatöre erişilemiyor.".into(),
        }
    }
    fn start(&mut self, demo: bool) {
        let goal = if demo {
            "Yerel proje notlarını hızlı ve güvenilir biçimde ara".into()
        } else {
            self.goal.trim().to_owned()
        };
        let files = self.scope();
        self.selection = None;
        self.tab = Tab::Office;
        self.action(Action::Start(Start {
            goal,
            mode: if demo { Mode::Both } else { self.mode },
            demo,
            auto: true,
            budget: if demo {
                Budget::default()
            } else {
                self.budget.clone()
            },
            files,
        }));
    }
    /// Boş veya taşınmış klasör iş başlamadan görünür, yerini seçmek tek tıktır.
    fn folder_warning(&mut self, ctx: &egui::Context, s: &Snapshot) {
        let Some(notice) = s.folder_notice else {
            return;
        };
        egui::TopBottomPanel::top("folder_warning")
            .frame(surface(BASE, 18, 7))
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(notice).color(rgb(WARN)));
                    if let Some(project) = s.projects.iter().find(|p| p.id == s.active) {
                        ui.label(RichText::new(ending(&project.folder, 60)).color(rgb(MUTED)))
                            .on_hover_text(&project.folder);
                    }
                    let busy = s.chatting || s.session.stage.running() || s.testing;
                    if !busy && self.picked.is_none() && ui.button("Klasörü değiştir").clicked()
                    {
                        self.placing = Some(s.active);
                        self.pick_folder(ui.ctx());
                    }
                });
            });
    }
    fn top(&mut self, ctx: &egui::Context, s: &Snapshot) {
        egui::TopBottomPanel::top("heading")
            .frame(surface(BASE, 18, 10))
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(36.0);
                    logo(ui);
                    let roomy = ui.available_width() > 1080.0;
                    if roomy {
                        ui.label(bold("AImece", 19.0));
                        ui.add_space(10.0);
                    }
                    let project = s.projects.iter().find(|p| p.id == s.active);
                    egui::ComboBox::from_id_salt("project")
                        .width(if roomy { 150.0 } else { 104.0 })
                        .height(460.0)
                        .selected_text(project.map_or("Projeler", |p| &p.name))
                        .show_ui(ui, |ui| {
                            ui.set_min_width(400.0);
                            for project in &s.projects {
                                let place = if project.folder.is_empty() {
                                    "klasör seçilmedi".to_owned()
                                } else {
                                    ending(&project.folder, 48)
                                };
                                ui.horizontal(|ui| {
                                    let text = format!(
                                        "{}\n{place}  ·  {} oturum",
                                        ending(&project.name, 48),
                                        project.sessions
                                    );
                                    let row = ui.selectable_label(project.id == s.active, text);
                                    if row.on_hover_text(&project.folder).clicked() {
                                        self.action(Action::Select(project.id));
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if quiet(ui, "Kaldır").clicked() {
                                            self.removing = Some(project.id);
                                        }
                                        let label = if project.folder.is_empty() {
                                            "Klasör seç"
                                        } else {
                                            "Klasörü değiştir"
                                        };
                                        if self.picked.is_none() && quiet(ui, label).clicked() {
                                            self.placing = Some(project.id);
                                            self.pick_folder(ui.ctx());
                                        }
                                    });
                                });
                            }
                            ui.separator();
                            if ui.button("+ Yeni proje").clicked() {
                                self.new_project = true;
                            }
                        });
                    ui.add_space(10.0);
                    let tabs = [
                        (Tab::Chat, "Sohbet"),
                        (Tab::Office, "Ofis"),
                        (Tab::Company, "Şirket"),
                        (Tab::Tasks, "Görevler"),
                        (Tab::Memory, "Kararlar"),
                        (Tab::Shared, "Hafıza"),
                        (Tab::Settings, "Ayarlar"),
                    ];
                    segments(ui, &tabs, &mut self.tab);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if dark() { "Açık tema" } else { "Koyu tema" };
                        if roomy && quiet(ui, label).clicked() {
                            let next = if dark() { Theme::Light } else { Theme::Dark };
                            self.action(Action::SetTheme(next));
                        }
                        if s.updating {
                            let detail = s
                                .updates
                                .iter()
                                .map(|(connector, text)| format!("{}: {text}", connector.label()))
                                .collect::<Vec<_>>()
                                .join("\n");
                            ui.add(egui::Spinner::new().size(14.0))
                                .on_hover_text(&detail);
                            if roomy {
                                ui.small("İstemciler hazırlanıyor").on_hover_text(detail);
                            }
                        }
                        if self.tab == Tab::Chat {
                            return;
                        }
                        if s.session.stage.running() || s.testing {
                            if ui.button("İptal").clicked() {
                                self.action(Action::Cancel);
                            }
                            if s.session.stage.running()
                                && ui
                                    .button(if s.session.paused {
                                        "Sürdür"
                                    } else {
                                        "Duraklat"
                                    })
                                    .clicked()
                            {
                                self.action(Action::Pause);
                            }
                        } else if s.session.demo && ui.button("Demoyu kapat").clicked() {
                            self.action(Action::Reset);
                        }
                        let (phase, color) = if s.testing {
                            ("Test çalışıyor", GOOD)
                        } else if s.session.paused {
                            ("Duraklatıldı", WARN)
                        } else if s.session.stage.running() {
                            (s.session.stage.label(), GOOD)
                        } else {
                            (s.session.stage.label(), MUTED)
                        };
                        chip(ui, phase, color);
                    });
                });
            });
    }
    /// Sağdaki sürekli panel: üstte canlı konuşma veya seçilen kişi, altta hedef kutusu.
    fn conversation(&mut self, ctx: &egui::Context, s: &Snapshot) {
        let width = ctx.screen_rect().width();
        egui::SidePanel::right("conversation")
            .resizable(true)
            .default_width((width * 0.31).clamp(320.0, 460.0))
            .width_range(300.0..=(width * 0.5).max(310.0))
            .frame(surface(PANEL, 0, 0))
            .show(ctx, |ui| {
                let tall = ui.available_height();
                egui::TopBottomPanel::bottom("composer")
                    .frame(surface(PANEL, 14, 12))
                    .show_separator_line(false)
                    .show_inside(ui, |ui| {
                        // Kısa pencerede alt kutu ekranı taşırmaz, kendi içinde kayar.
                        let most = (tall * 0.72).max(150.0);
                        ScrollArea::vertical()
                            .id_salt("composer_scroll")
                            .max_height(most)
                            .min_scrolled_height(most)
                            .auto_shrink([false, true])
                            .show(ui, |ui| self.composer(ui, s));
                    });
                egui::TopBottomPanel::top("conversation_head")
                    .frame(surface(PANEL, 16, 12))
                    .show_inside(ui, |ui| self.conversation_head(ui, s));
                egui::CentralPanel::default()
                    .frame(surface(PANEL, 14, 0))
                    .show_inside(ui, |ui| match self.selection {
                        Some(selection) if selection != Selection::Table => {
                            ScrollArea::vertical()
                                .id_salt("detail")
                                .auto_shrink(false)
                                .show(ui, |ui| {
                                    ui.add_space(10.0);
                                    self.detail(ui, s, selection);
                                    ui.add_space(14.0);
                                });
                        }
                        _ => {
                            ScrollArea::vertical()
                                .id_salt("feed")
                                .auto_shrink(false)
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    ui.add_space(12.0);
                                    self.feed(ui, s);
                                    ui.add_space(10.0);
                                });
                        }
                    });
            });
    }
    fn conversation_head(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        ui.horizontal(|ui| {
            let title = match self.selection {
                None | Some(Selection::Table) => "Canlı konuşma".to_owned(),
                Some(Selection::Agent(agent)) => profile_name(s, agent),
                Some(Selection::Board) => "Karar panosu".to_owned(),
            };
            ui.label(bold(title, 17.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !matches!(self.selection, None | Some(Selection::Table))
                    && ui.button("Tüm konuşma").clicked()
                {
                    self.selection = None;
                }
            });
        });
        self.status_line(ui, s);
        if !s.session.demo {
            let now = s.session.model.as_ref();
            let name = now.map_or("Otomatik".to_owned(), |choice| brand(&choice.label()).0);
            let label = RichText::new(format!("Ekibin modeli: {name}")).size(12.5);
            if let Some(choice) = chat_view::model_menu(ui, s, label, now, Some("Otomatik")) {
                self.action(Action::OfficeModel(None, choice));
            }
        }
    }
    fn detail(&mut self, ui: &mut egui::Ui, s: &Snapshot, selection: Selection) {
        match selection {
            Selection::Agent(agent) => self.agent_detail(ui, s, agent),
            Selection::Board => self.decisions(ui, s),
            Selection::Table => {}
        }
    }
    /// Biten mesajlar ve altında o an yazanlar.
    fn feed(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        let now = ui.input(|i| i.time);
        if s.session.messages.is_empty() && s.live.is_empty() {
            ui.add_space((ui.available_height() * 0.3).min(160.0));
            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 150.0).max(0.0) * 0.5);
                    for agent in Agent::roster(3) {
                        portrait(ui, Some(agent), s, 44.0);
                    }
                });
                ui.add_space(8.0);
                ui.label(bold("Ekip hazır", 17.0));
                ui.label(
                    RichText::new("Hedefini yaz. Kim ne diyor ve hangi modelle yanıt veriyor, burada canlı görünür.")
                        .color(rgb(MUTED)),
                );
            });
            return;
        }
        // Uzun oturumda yalnızca son mesajlar çizilir.
        let total = s.session.messages.len();
        let key = ui.id().with(("whole_feed", s.session.id));
        let whole = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
        let first = if whole { 0 } else { total.saturating_sub(60) };
        if first > 0 {
            ui.vertical_centered(|ui| {
                if quiet(ui, &format!("Önceki {first} mesajı göster")).clicked() {
                    ui.data_mut(|d| d.insert_temp(key, true));
                }
            });
        }
        for (i, message) in s.session.messages.iter().enumerate().skip(first) {
            let age = now - self.arrivals.get(i).copied().unwrap_or(f64::NEG_INFINITY);
            let age = if self.reduced { f64::INFINITY } else { age };
            panes::held(ui, |ui| said(ui, s, &s.session, message, age));
            if age < 6.0 {
                ui.ctx().request_repaint();
            }
        }
        let mut writing: Vec<_> = s.live.iter().collect();
        writing.sort_by_key(|(agent, _)| (self.talks.get(agent).map(|t| t.since), agent.index()));
        let hidden = writing.len().saturating_sub(8);
        for (agent, model) in writing.iter().take(8) {
            panes::held(ui, |ui| {
                typing(ui, s, **agent, model, self.talks.get(agent), self.reduced);
                self.agent_model(ui, s, **agent);
            });
        }
        if hidden > 0 {
            ui.label(RichText::new(format!("ve {hidden} kişi daha çalışıyor")).color(rgb(MUTED)));
        }
    }
    /// Ajanın alışılmış dışı komutu için sahibin kararı.
    fn permission(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        let Some(Request { agent, key, detail }) = s.permits.first() else {
            return;
        };
        let (what, note) = if key.starts_with("web: ") {
            (
                "bir sayfa okumak istiyor",
                "İzin, uygulama kapanana kadar bu sitenin bütün sayfaları için geçerlidir.",
            )
        } else if key.starts_with("tarayıcı: ") {
            (
                "tarayıcıda bu siteyi kullanmak istiyor",
                "İzin, uygulama kapanana kadar bu sitede gezmesi, tıklaması ve yazması için geçerlidir. Parolayı ve kart bilgisini yalnızca sen yazarsın.",
            )
        } else if key.starts_with("araç: ") {
            (
                "araç kullanmak istiyor",
                "İzin, uygulama kapanana kadar bu aracın bütün kullanımları için geçerlidir.",
            )
        } else if key.starts_with("dış okuma: ") {
            (
                "proje dışında bir dosya okumak istiyor",
                "İzin, uygulama kapanana kadar bu klasördeki dosyaları okumak için geçerlidir.",
            )
        } else if key.starts_with("dış yazma: ") {
            (
                "proje dışında bir dosyayı değiştirmek istiyor",
                "İzin, uygulama kapanana kadar bu klasördeki dosyalar için geçerlidir. Eski hâlleri yedeklenir.",
            )
        } else if key == "dosya düzenleme" {
            (
                "dosya değiştirmek istiyor",
                "İzin, uygulama kapanana kadar projedeki bütün dosya düzenlemeleri için geçerlidir. Her yanıttaki değişiklikleri geri alabilirsin.",
            )
        } else if agent.is_none() {
            (
                "komut çalıştırmak istiyor",
                "Proje klasöründe senin yetkinle çalışır.",
            )
        } else {
            (
                "komut çalıştırmak istiyor",
                "Geçici kopyada çalışır, ama program bilgisayarına ve internete erişebilir.",
            )
        };
        Frame::new()
            .fill(rgb(0xe6edff))
            .stroke(Stroke::new(1.5_f32, rgb(ACCENT)))
            .corner_radius(12.0)
            .inner_margin(Margin::symmetric(13, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let who = agent.map_or_else(|| "Ajan".to_owned(), |agent| profile_name(s, agent));
                ui.label(bold(format!("{who} {what}"), 14.0));
                // Uzun komutta da izin düğmeleri ekranda kalır.
                panes::prose(ui, "permission", RichText::new(detail).monospace(), 8);
                ui.small(note);
                ui.horizontal(|ui| {
                    if accent(ui, "İzin ver", true) {
                        s.permits.decide(&key, true);
                    }
                    if ui.button("Reddet").clicked() {
                        s.permits.decide(&key, false);
                    }
                });
            });
        ui.add_space(8.0);
    }
    fn composer(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        let running = s.session.stage.running() || s.testing;
        self.permission(ui, s);
        if !running && self.question(ui, s) {
            return;
        }
        self.next_step(ui, s, running);
        Frame::new()
            .fill(rgb(BASE))
            .stroke(Stroke::new(1.0_f32, rgb(BORDER)))
            .corner_radius(16.0)
            .inner_margin(Margin::symmetric(13, 10))
            .show(ui, |ui| {
                let rows = self.goal.lines().count().clamp(2, 7);
                let input = panes::typed(ui, "goal_box", 9, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut self.goal)
                            .hint_text(hint(if running {
                                "Çalışan ekibe not yaz"
                            } else {
                                "Ne geliştirelim? Hedefini yaz, CTO gerisini planlasın."
                            }))
                            .font(egui::FontId::proportional(15.0))
                            .desired_width(f32::INFINITY)
                            .desired_rows(rows)
                            .return_key(egui::KeyboardShortcut::new(
                                egui::Modifiers::SHIFT,
                                egui::Key::Enter,
                            ))
                            .frame(false),
                    )
                });
                let enter = input.has_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none());
                ui.add_space(4.0);
                let modes = Mode::ALL.map(|mode| (mode, mode.label()));
                if !running {
                    segments(ui, &modes, &mut self.mode);
                    ui.add_space(6.0);
                }
                ui.horizontal(|ui| {
                    let scope = self.files.lines().filter(|l| !l.trim().is_empty()).count();
                    let label = if scope == 0 {
                        "Bütün proje · Bütçe".to_owned()
                    } else {
                        format!("{scope} yol · Bütçe")
                    };
                    if ui.button(label).clicked() {
                        self.budget_open = !self.budget_open;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ready = !self.goal.trim().is_empty();
                        let label = if running { "Not bırak" } else { "Gönder" };
                        if accent(ui, label, ready) || enter && ready {
                            if running {
                                let note = std::mem::take(&mut self.goal);
                                self.action(Action::Note(note));
                            } else {
                                self.start(false);
                                self.goal.clear();
                            }
                        }
                        if !running
                            && quiet(ui, "Demo")
                                .on_hover_text("Kota harcamadan örnek bir çalışmayı izle")
                                .clicked()
                        {
                            self.start(true);
                        }
                    });
                });
            });
    }
    fn status_line(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        let counts = s.session.count();
        ui.horizontal_wrapped(|ui| {
            for (i, label) in [
                "çalışıyor",
                "bekliyor",
                "boşta",
                "bağlantı / hata",
                "kadro dışında",
            ]
            .into_iter()
            .enumerate()
            {
                if counts[i] > 0 {
                    dot(ui, status_color(i));
                    ui.small(RichText::new(format!("{} {label}", counts[i])).color(rgb(0x2c3654)));
                }
            }
            if s.session.used > 0 {
                let mut text = format!("{} çağrı", s.session.used);
                if !s.session.demo && s.session.estimated_tokens > 0 {
                    text.push_str(&format!(
                        "  ·  ~{} bin token",
                        s.session.estimated_tokens.div_ceil(1000)
                    ));
                }
                ui.small(RichText::new(text).color(rgb(MUTED)));
            }
            if s.session.demo {
                chip(ui, "Demo", WARN);
            }
            if !s.resting.is_empty() {
                ui.label(
                    RichText::new(format!("{} model dinleniyor", s.resting.len())).color(rgb(WARN)),
                )
                .on_hover_text(
                    s.resting
                        .iter()
                        .map(|(label, reason, _)| format!("{label}\n{reason}"))
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                );
            }
        });
    }
    /// Ekip bir yanıt bekliyorsa hedef kutusunun yerini soru ve yanıt kutusu alır.
    fn question(&mut self, ui: &mut egui::Ui, s: &Snapshot) -> bool {
        let questions = match s.session.decisions.last() {
            Some(d) if s.session.stage == Stage::Handoff && !d.open_questions.is_empty() => {
                &d.open_questions
            }
            _ => {
                self.aside = false;
                return false;
            }
        };
        if self.aside {
            return false;
        }
        Frame::new()
            .fill(rgb(0xfff4dc))
            .corner_radius(14.0)
            .inner_margin(Margin::symmetric(13, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(bold("Ekip yanıtını bekliyor", 15.0));
                let text = RichText::new(questions.join("\n\n")).color(rgb(INK));
                panes::prose(ui, "question", text, 7);
                ui.add_space(6.0);
                Frame::new()
                    .fill(rgb(FIELD))
                    .stroke(Stroke::new(1.0_f32, rgb(ACCENT)))
                    .corner_radius(10.0)
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        let rows = self.reply.lines().count().clamp(3, 6);
                        panes::typed(ui, "reply_box", 6, |ui| {
                            ui.add(
                                TextEdit::multiline(&mut self.reply)
                                    .hint_text(hint("Yanıtını buraya yaz"))
                                    .font(egui::FontId::proportional(15.0))
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(rows)
                                    .frame(false),
                            )
                        });
                    });
                if !self.local_notice.is_empty() {
                    ui.small(RichText::new(&self.local_notice).color(rgb(WARN)));
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if accent(ui, "Yanıtı gönder", !self.reply.trim().is_empty()) {
                        let text = std::mem::take(&mut self.reply);
                        let action = Action::Answer(text, self.scope(), self.budget.clone());
                        self.action(action);
                    }
                    if ui.button("Kararı oku").clicked() {
                        self.tab = Tab::Office;
                        self.selection = Some(Selection::Board);
                    }
                    if quiet(ui, "Başka hedef yaz").clicked() {
                        self.aside = true;
                    }
                });
            });
        true
    }
    /// Sahibin sırası geldiğinde ne yapacağını tek satırda söyler.
    fn next_step(&mut self, ui: &mut egui::Ui, s: &Snapshot, running: bool) {
        let session = &s.session;
        let questions = session
            .decisions
            .last()
            .map_or(&[][..], |d| &d.open_questions);
        let notice = if self.local_notice.is_empty() {
            session.notice.clone()
        } else {
            self.local_notice.clone()
        };
        let failed = session.tasks.iter().any(|t| t.state == Status::Error);
        let resume = !running
            && !session.demo
            && !session.tasks.is_empty()
            && (session.stage == Stage::Stopped || session.stage == Stage::Review && failed);
        let handoff = !running && session.stage == Stage::Handoff;
        let review = !running && session.stage == Stage::Review && self.tab != Tab::Tasks;
        if notice.is_empty() && !resume && !handoff && !review {
            return;
        }
        Frame::new()
            .fill(rgb(0xfff4dc))
            .corner_radius(12.0)
            .inner_margin(Margin::symmetric(13, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical(|ui| {
                    let text = if handoff && !questions.is_empty() {
                        format!("Yanıtın gerekiyor: {}", questions[0])
                    } else {
                        notice.clone()
                    };
                    panes::prose(ui, "notice", RichText::new(text).color(rgb(INK)), 6);
                    if !(resume || review || handoff) {
                        return;
                    }
                    ui.horizontal_wrapped(|ui| {
                        if resume && accent(ui, "Devam et", true) {
                            self.action(Action::Resume);
                        }
                        if review && accent(ui, "Teslimi incele", true) {
                            self.tab = Tab::Tasks;
                        }
                        if handoff {
                            if questions.is_empty() {
                                if accent(ui, "Geliştirmeye başla", true) {
                                    let paths = self.scope();
                                    self.action(Action::Handoff(paths, self.budget.clone()));
                                }
                            } else if accent(ui, "Yanıtla", true) {
                                self.aside = false;
                            }
                            if ui.button("Kararı oku").clicked() {
                                self.tab = Tab::Office;
                                self.selection = Some(Selection::Board);
                            }
                        }
                    });
                });
            });
    }
    fn scope(&self) -> Vec<String> {
        self.files
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    }
    fn budget_dialog(&mut self, ctx: &egui::Context, s: &Snapshot) {
        let mut open = self.budget_open;
        if !open {
            return;
        }
        egui::Window::new("Bütçe ve kapsam")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -210.0))
            .show(ctx, |ui| {
                ui.set_max_width(490.0);
                let most = (ctx.screen_rect().height() - 290.0).max(140.0);
                ScrollArea::vertical().id_salt("budget_scroll").max_height(most).show(ui, |ui| {
                let agents = s.settings.iter().filter(|p| !p.disabled).count();
                egui::Grid::new("budget_fields").num_columns(2).show(ui, |ui| {
                    ui.label("Aynı anda çalışan");
                    ui.add(
                        egui::DragValue::new(&mut self.budget.parallel)
                            .range(1..=Agent::MAX)
                            .suffix(" ajan"),
                    )
                    .on_hover_text("Her bulut çağrısı ayrı bir istemci süreci açar. Sağlayıcı başına sınır Ayarlar bölümündedir.");
                    ui.end_row();
                    let mut timed = self.budget.seconds != 0;
                    if ui
                        .checkbox(&mut timed, "Çağrı süre sınırı")
                        .on_hover_text("Açıkken süresi dolan çağrı kesilir ve sıradaki modele geçilir.")
                        .changed()
                    {
                        self.budget.seconds = if timed { 600 } else { 0 };
                    }
                    if timed {
                        ui.add(
                            egui::DragValue::new(&mut self.budget.seconds)
                                .range(30..=7200)
                                .suffix(" sn"),
                        );
                    } else {
                        ui.small("Kapalı");
                    }
                    ui.end_row();
                    let mut manual = self.budget.calls != 0;
                    if ui.checkbox(&mut manual, "Çağrı sınırını elle seç").changed() {
                        self.budget.calls = if manual {
                            self.budget.call_cap(agents)
                        } else {
                            0
                        };
                    }
                    if manual {
                        ui.add(egui::DragValue::new(&mut self.budget.calls).range(2..=2000));
                    } else {
                        ui.small(format!("En fazla {} çağrı", self.budget.call_cap(agents)));
                    }
                    ui.end_row();
                    let mut limited = self.budget.token_limit.is_some();
                    if ui.checkbox(&mut limited, "Token bütçesi (tahmini)").changed() {
                        self.budget.token_limit = limited.then_some(300_000);
                    }
                    if let Some(tokens) = &mut self.budget.token_limit {
                        ui.add(
                            egui::DragValue::new(tokens)
                                .range(5_000..=50_000_000)
                                .speed(5_000)
                                .suffix(" token"),
                        );
                    } else {
                        ui.small("Kapalı");
                    }
                    ui.end_row();
                    ui.checkbox(&mut self.budget.review, "Yöneticiler teslimi incelesin");
                    if self.budget.review {
                        ui.add(
                            egui::DragValue::new(&mut self.budget.revisions)
                                .range(0..=5)
                                .suffix(" düzeltme turu"),
                        );
                    }
                    ui.end_row();
                    ui.label("Toplantıya en fazla");
                    ui.add(
                        egui::DragValue::new(&mut self.budget.meeting)
                            .range(0..=20)
                            .suffix(" kişi"),
                    );
                    ui.end_row();
                    ui.checkbox(&mut self.budget.huddle, "Her görevden önce toplantı");
                    ui.small("Görevin nasıl yapılacağına birlikte karar verirler.");
                    ui.end_row();
                    let mut on = self.budget.checkup > 0;
                    if ui.checkbox(&mut on, "Ara toplantı").changed() {
                        self.budget.checkup = if on { Budget::default().checkup } else { 0 };
                    }
                    if on {
                        ui.add(
                            egui::DragValue::new(&mut self.budget.checkup)
                                .range(1..=20)
                                .suffix(" iş bitince"),
                        )
                        .on_hover_text("Çok görevli işlerde aralık kendiliğinden açılır.");
                    }
                    ui.end_row();
                });
                ui.small("Kimin hangi işi yapacağına CTO karar verir.");
                if self.mode != Mode::Think || s.session.stage == Stage::Handoff {
                    ui.separator();
                    ui.label("Çalışma kapsamı · boş bırakırsan bütün proje");
                    ui
                        .add(
                            TextEdit::multiline(&mut self.files)
                                .desired_width(400.0)
                                .desired_rows(3)
                                .hint_text(hint("web/src/\nserver/main.rs")),
                        )
                        .changed();
                    ui.small("Her satıra bir klasör veya dosya. Gizli dosyalar, derleme çıktıları ve ikili dosyalar hiç okunmaz.");
                }
                });
            });
        self.budget_open = open;
    }
    fn office(&mut self, ctx: &egui::Context, s: &Snapshot) {
        egui::CentralPanel::default()
            .frame(surface(BASE, 0, 0))
            .show(ctx, |ui| {
                let org = org_of(s);
                let cast = Cast {
                    session: &s.session,
                    org: &org,
                    settings: &s.settings,
                    live: &s.live,
                    talks: &self.talks,
                    dark: dark(),
                };
                let corner = ui.max_rect().right_bottom() - egui::vec2(12.0, 8.0);
                if let Some(selection) = self.scene.draw(ui, &cast, self.reduced) {
                    self.selection = Some(selection);
                }
                egui::Area::new("scene_tools".into())
                    .fixed_pos(corner)
                    .pivot(egui::Align2::RIGHT_BOTTOM)
                    .show(ctx, |ui| {
                        let button =
                            egui::Button::new(RichText::new("Sığdır").color(scene::rgb(0x17203a)))
                                .fill(Color32::from_white_alpha(225));
                        if ui
                            .add(button)
                            .on_hover_text(
                                "Tekerlek yakınlaştırır, sürüklemek gezdirir, tıklamak kişiyi açar",
                            )
                            .clicked()
                        {
                            self.scene.reset();
                        }
                    });
            });
    }
    /// Kişinin modelini bu oturumda değiştirir. Çalışıyorsa iş yeni modelle sürer.
    fn agent_model(&mut self, ui: &mut egui::Ui, s: &Snapshot, agent: Agent) {
        if s.session.demo {
            return;
        }
        let now = s.session.models.get(&agent);
        let label = match now {
            Some(choice) => brand(&choice.label()).0,
            None => "Modeli değiştir".to_owned(),
        };
        let label = RichText::new(label).size(12.0).color(rgb(MUTED));
        if let Some(choice) = chat_view::model_menu(ui, s, label, now, Some("Kendi sırası")) {
            self.action(Action::OfficeModel(Some(agent), choice));
        }
    }
    fn agent_detail(&mut self, ui: &mut egui::Ui, s: &Snapshot, agent: Agent) {
        let status = s.session.status(agent);
        let org = org_of(s);
        let Some(seat) = org::seat(&org, agent) else {
            ui.label("Kadro dışında");
            return;
        };
        ui.horizontal(|ui| {
            portrait(ui, Some(agent), s, 64.0);
            ui.vertical(|ui| {
                ui.label(bold(&seat.title, 15.0).color(ink_of(agent)));
                ui.label(RichText::new(seat.level.label()).color(level_ink(seat.level)));
                if let Some(model) = model_of(s, agent) {
                    model_tag(ui, &model, 0);
                }
            });
        });
        if !seat.department.is_empty() {
            ui.label(format!("Bölüm: {}", seat.department));
        }
        if let Some(boss) = seat.reports_to {
            ui.label(format!("Yöneticisi: {}", profile_name(s, boss)));
        }
        ui.label(
            RichText::new(status.label())
                .color(status_color(status.group()))
                .strong(),
        );
        if let Some(model) = s.live.get(&agent) {
            typing(ui, s, agent, model, self.talks.get(&agent), self.reduced);
        }
        if let Some(profile) = s.settings.get(agent.index()) {
            self.agent_model(ui, s, agent);
            ui.small("Model sırası");
            if let Some(choice) = s.session.models.get(&agent).or(s.session.model.as_ref()) {
                let (name, color) = brand(&choice.label());
                ui.small(RichText::new(format!("•  {name}  ·  sen seçtin")).color(color));
            }
            for choice in routes(&s.company, &s.probes, agent, profile, seat.level) {
                let (name, color) = brand(&choice.label());
                ui.small(RichText::new(format!("•  {name}")).color(color));
            }
        }
        for task in s.session.tasks.iter().filter(|t| t.owner == agent) {
            ui.separator();
            ui.strong(format!("{} · {}", task.id, task.goal));
            ui.label(task.state.label());
            if !task.brief.is_empty() {
                let text = RichText::new(&task.brief).size(12.5);
                panes::prose(ui, ("brief", &task.id), text, 10);
            }
            if !task.write.is_empty() {
                let text = RichText::new(task.write.join("\n")).monospace();
                panes::prose(ui, ("files", &task.id), text, 6);
            }
            if !task.depends_on.is_empty() {
                ui.label(format!("Bağımlılık: {}", task.depends_on.join(", ")));
            }
        }
        if let Some(call) = s.session.calls.iter().rev().find(|c| c.agent == agent) {
            ui.separator();
            let unknown =
                |n: Option<u64>| n.map_or_else(|| "Bilinmiyor".to_owned(), |n| n.to_string());
            ui.small(format!(
                "Son çağrı · {:.1} sn",
                call.milliseconds as f64 / 1000.0
            ));
            ui.small(format!(
                "Girdi {} · Çıktı {} · Önbellek {}",
                unknown(call.input),
                unknown(call.output),
                unknown(call.cached)
            ));
            if !call.error.is_empty() {
                let text = RichText::new(&call.error).size(12.5).color(rgb(BAD));
                panes::prose(ui, "call_error", text, 6);
            }
        }
        ui.separator();
        ui.strong("Söyledikleri");
        for message in s.session.messages.iter().filter(|m| m.agent == Some(agent)) {
            panes::held(ui, |ui| said(ui, s, &s.session, message, f64::INFINITY));
        }
    }
    fn decisions(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        if s.session.decisions.is_empty() {
            ui.label(RichText::new("Bu oturumda henüz karar yok.").color(rgb(MUTED)));
        }
        for (i, d) in s.session.decisions.iter().rev().enumerate() {
            card(ui, |ui| {
                decision(ui, d);
                if i == 0 {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(if d.pinned {
                                "Sabitlemeyi kaldır"
                            } else {
                                "Sabitle"
                            })
                            .clicked()
                        {
                            self.action(Action::PinDecision);
                        }
                        if ui.button("Kararı düzelt").clicked() {
                            self.edit = Some((
                                d.choice.clone(),
                                d.reason.clone(),
                                d.open_questions.join("\n"),
                            ));
                        }
                    });
                }
            });
        }
    }
    fn tasks(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        heading(ui, "Görevler");
        if s.session.tasks.is_empty() {
            empty(
                ui,
                "Henüz görev yok",
                "CTO işi dağıttığında kimin ne yaptığı burada silsilesiyle görünür.",
            );
        } else {
            let done = s
                .session
                .tasks
                .iter()
                .filter(|t| matches!(t.state, Status::Done | Status::AwaitingReview))
                .count();
            ui.label(
                RichText::new(format!("{done} / {} tamam", s.session.tasks.len()))
                    .color(rgb(MUTED)),
            );
        }
        for (n, checkup) in s.session.checkups.iter().enumerate() {
            card(ui, |ui| {
                ui.strong(format!(
                    "Ara toplantı {}  ·  {} iş bittikten sonra",
                    n + 1,
                    checkup.after
                ));
                talked(
                    ui,
                    s,
                    &checkup.talk,
                    checkup.agreed.as_ref(),
                    ("checkup", n),
                );
            });
        }
        self.task_branch(ui, s, None);
        if !s.candidate.revised.is_empty() {
            heading(ui, "Değişiklikler");
            let place = if s.candidate.saved.is_empty() {
                "Henüz proje klasörüne yazılmadı".to_owned()
            } else if !s.candidate.direct {
                format!("{} dosya proje klasörüne yazıldı", s.candidate.saved.len())
            } else {
                format!(
                    "{} dosya proje klasörüne yazıldı. Eski hâlleri .aimece/yedek/oturum-{} içinde",
                    s.candidate.saved.len(),
                    s.session.id
                )
            };
            let state = s.candidate.verification.label();
            ui.label(RichText::new(format!("{place}  ·  {state}")).color(rgb(MUTED)));
            let idle = !s.session.stage.running() && !s.testing;
            if !s.candidate.blocked.is_empty() {
                card(ui, |ui| {
                    ui.label(bold("Klasöre yazılamayanlar", 14.0).color(rgb(WARN)));
                    let list: Vec<String> = s
                        .candidate
                        .blocked
                        .iter()
                        .map(|(path, why)| format!("{path}: {why}"))
                        .collect();
                    panes::prose(ui, "blocked", RichText::new(list.join("\n")), 6);
                    if ui
                        .add_enabled(idle, egui::Button::new("Yine de yaz"))
                        .on_hover_text(
                            "Klasördeki hâli yedeğe alınır, üstüne ekibin yazdığı konur.",
                        )
                        .clicked()
                    {
                        self.action(Action::SaveWork(true));
                    }
                });
            }
            for (path, after) in &s.candidate.revised {
                match s.candidate.original.get(path) {
                    Some(before) => change(ui, path, "", before, after),
                    None => change(ui, path, "  ·  yeni", "", after),
                }
            }
            if idle && !s.session.demo {
                let review = s.session.stage == Stage::Review;
                ui.horizontal_wrapped(|ui| {
                    if review && !s.candidate.pending() && accent(ui, "Teslimi tamamla", true) {
                        self.action(Action::Finish);
                    }
                    if s.candidate.pending()
                        && s.candidate.blocked.is_empty()
                        && accent(ui, "Klasöre yaz", true)
                    {
                        self.action(Action::SaveWork(false));
                    }
                    if review
                        && ui
                            .button("Testleri çalıştır")
                            .on_hover_text("Projenin test komutları geçici bir kopyada çalışır.")
                            .clicked()
                    {
                        self.action(Action::Verify);
                    }
                    if ui
                        .button("Değişiklikleri geri al")
                        .on_hover_text(
                            "Dosyalar ilk hâline döner. Ekibin yazdıkları yedek klasöründe kalır.",
                        )
                        .clicked()
                    {
                        self.action(Action::UndoWork);
                    }
                });
            }
            if let Some(report) = s.candidate.verification.report() {
                ui.collapsing("Doğrulama çıktısı", |ui| {
                    panes::boxed(ui, |ui| panes::code(ui, "report", report, 24));
                });
            }
        }
    }
    fn task_branch(&self, ui: &mut egui::Ui, s: &Snapshot, parent: Option<&str>) {
        let branch: Vec<_> = s
            .session
            .tasks
            .iter()
            .filter(|t| t.parent.as_deref() == parent)
            .collect();
        for task in branch {
            let children = s
                .session
                .tasks
                .iter()
                .filter(|t| t.parent.as_ref() == Some(&task.id))
                .count();
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    portrait(ui, Some(task.owner), s, 30.0);
                    if task.parent.is_none() {
                        ui.strong(&task.goal);
                    } else {
                        ui.strong(format!("{}   {}", task.id, task.goal));
                    }
                    ui.label(
                        RichText::new(if task.title.is_empty() {
                            profile_name(s, task.owner)
                        } else {
                            format!("{} · {}", profile_name(s, task.owner), task.title)
                        })
                        .color(ink_of(task.owner)),
                    );
                    if let Some(model) = model_of(s, task.owner) {
                        model_tag(ui, &model, 0);
                    }
                    ui.label(
                        RichText::new(task.state.label()).color(status_color(task.state.group())),
                    );
                });
                if !task.write.is_empty() && task.parent.is_some() {
                    let text = RichText::new(task.write.join("\n")).monospace();
                    panes::prose(ui, ("write", &task.id), text, 4);
                }
                if !task.depends_on.is_empty() {
                    ui.small(format!("Önce bitmeli  {}", task.depends_on.join(", ")));
                }
                talked(ui, s, &task.talk, task.agreed.as_ref(), ("talk", &task.id));
                if !task.report.is_empty() {
                    let color = if task.state == Status::Error {
                        BAD
                    } else {
                        0x2c3654
                    };
                    let text = RichText::new(&task.report).color(rgb(color));
                    panes::prose(ui, ("report", &task.id), text, 12);
                }
                if !task.note.is_empty() {
                    let text = RichText::new(format!("Yöneticinin notu  {}", task.note));
                    panes::prose(ui, ("task_note", &task.id), text.size(12.5), 8);
                }
                if !task.brief.is_empty() || !task.acceptance.is_empty() {
                    egui::CollapsingHeader::new("Görev tanımı")
                        .id_salt(("brief", &task.id))
                        .show(ui, |ui| {
                            panes::paged(ui, "brief", 16, false, |ui| {
                                ui.label(&task.brief);
                                for criterion in &task.acceptance {
                                    ui.label(format!("• {criterion}"));
                                }
                            });
                        });
                }
                if children > 0 {
                    egui::CollapsingHeader::new(format!("Alt görevler · {children}"))
                        .id_salt(("children", &task.id))
                        .default_open(s.session.tasks.len() < 40 || task.parent.is_none())
                        .show(ui, |ui| self.task_branch(ui, s, Some(&task.id)));
                }
            });
        }
    }
    fn company(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        heading(ui, "Şirket");
        ui.label(
            RichText::new(if s.session.tasks.is_empty() {
                "Başlangıç şeması. CTO her işte unvanları, bölümleri ve bağlılıkları projeye göre yeniden kurar."
            } else {
                "CTO'nun bu iş için kurduğu şema."
            })
            .color(rgb(MUTED)),
        );
        let before = self.selection;
        self.selection = None;
        card(ui, |ui| {
            chart(ui, s, None, 0, &mut self.selection);
        });
        if self.selection.is_some() {
            self.tab = Tab::Office;
        } else {
            self.selection = before;
        }
    }
    fn memory(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        heading(ui, "Kararlar");
        if s.session.id > 0 {
            ui.label(format!(
                "Açık oturum #{} · {}",
                s.session.id, s.session.goal
            ));
        }
        self.decisions(ui, s);
        if !s.previous.is_empty() {
            heading(ui, "Önceki oturumlar");
        }
        for session in &s.previous {
            let title = format!("#{}  {}", session.id, session.goal);
            let title = [(title.as_str(), rgb(INK))];
            panes::fold(ui, ("session", session.id), &title, 14.0, |ui| {
                if ui
                    .add_enabled(
                        !s.session.stage.running() && !s.testing,
                        egui::Button::new("Oturumu aç"),
                    )
                    .clicked()
                {
                    self.action(Action::OpenSession(session.id));
                    self.tab = Tab::Tasks;
                }
                for item in session.decisions.iter().rev() {
                    decision(ui, item);
                }
                messages(ui, session, s);
            });
        }
        ui.separator();
        if ui.button("Proje geçmişini sil…").clicked() {
            self.clear = true;
        }
    }
    /// Claude Code biçimindeki eklentiler. Açılanlar hangi model yanıtlarsa yanıtlasın kullanılır.
    fn plugins(
        &mut self,
        ui: &mut egui::Ui,
        s: &Snapshot,
        on: &mut std::collections::BTreeSet<String>,
    ) {
        ui.small("Eklentiler ajana yeni beceriler, komutlar, yardımcı ajanlar ve MCP sunucuları ekler. Claude Code'un bu bilgisayardaki eklentileri de listelenir.");
        ui.horizontal(|ui| {
            ui.add(
                field(&mut self.plugin_query)
                    .hint_text(hint("Eklentilerde ara"))
                    .desired_width(220.0),
            );
            ui.add(
                field(&mut self.plugin_address)
                    .hint_text(hint("GitHub'dan ekle: sahip/depo"))
                    .desired_width(260.0),
            );
            let ready = !self.plugin_address.trim().is_empty() && !s.installing;
            if ui.add_enabled(ready, egui::Button::new("İndir")).clicked() {
                let address = std::mem::take(&mut self.plugin_address);
                self.action(Action::AddPlugin(Offer {
                    address,
                    ..Offer::default()
                }));
            }
        });
        if !s.plugin_notice.is_empty() {
            ui.label(RichText::new(&s.plugin_notice).size(12.5).color(rgb(MUTED)));
        }
        let wanted = self.plugin_query.trim().to_lowercase();
        let fits = |name: &str, about: &str| {
            wanted.is_empty() || format!("{name} {about}").to_lowercase().contains(&wanted)
        };
        let mut list: Vec<_> = s
            .shelf
            .plugins
            .iter()
            .filter(|p| fits(&p.name, &p.about))
            .collect();
        list.sort_by_key(|plugin| (!on.contains(&plugin.id), !plugin.own));
        let offers: Vec<_> = s
            .shelf
            .offers
            .iter()
            .filter(|o| fits(&o.name, &o.about))
            .collect();
        ScrollArea::vertical()
            .id_salt("plugins")
            .max_height(340.0)
            .min_scrolled_height(340.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for plugin in &list {
                    ui.horizontal(|ui| {
                        let mut open = on.contains(&plugin.id);
                        if ui.checkbox(&mut open, bold(&plugin.name, 13.5)).changed() {
                            if open {
                                on.insert(plugin.id.clone());
                            } else {
                                on.remove(&plugin.id);
                            }
                        }
                        ui.small(RichText::new(plugin.contents()).color(rgb(MUTED)));
                        for (name, state) in &s.server_state {
                            if open && plugin.servers.contains_key(name) {
                                ui.small(RichText::new(state).color(rgb(MUTED)));
                            }
                        }
                        if plugin.own && quiet(ui, "Sil").clicked() {
                            self.action(Action::RemovePlugin(plugin.id.clone()));
                        }
                    });
                    let about = RichText::new(&plugin.about).size(12.5);
                    ui.add(egui::Label::new(about.color(rgb(MUTED))).truncate())
                        .on_hover_text(&plugin.about);
                    ui.add_space(3.0);
                }
                // Uzun listede yalnızca aranan veya ilk birkaç öneri çizilir.
                for offer in offers.iter().take(if wanted.is_empty() { 15 } else { 40 }) {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!s.installing, egui::Button::new("İndir"))
                            .clicked()
                        {
                            self.action(Action::AddPlugin((*offer).clone()));
                        }
                        ui.label(bold(&offer.name, 13.5));
                        ui.small(RichText::new(&offer.address).color(rgb(MUTED)));
                    });
                    let about = RichText::new(&offer.about).size(12.5);
                    ui.add(egui::Label::new(about.color(rgb(MUTED))).truncate())
                        .on_hover_text(&offer.about);
                    ui.add_space(3.0);
                }
                if list.is_empty() && offers.is_empty() {
                    ui.small("Uyan eklenti yok.");
                }
            });
        ui.small("Eklentiler denetlenmiş sayılmaz: yönergeleri ajanı yönlendirir, sunucuları bilgisayarında çalışır. Yalnızca güvendiğini aç. Kancaları (hooks) çalıştırılmaz.");
    }
    fn shared(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        heading(ui, "Hafıza");
        ui.label(
            RichText::new("Buradaki bilgileri bütün ajanlar görür. Bir konuşma bitince kalıcı olan bilgiler buraya eklenir.")
                .color(rgb(MUTED)),
        );
        let mut auto = s.company.auto_memory;
        if ui
            .checkbox(&mut auto, "Konuşmalardan kendiliğinden ekle")
            .on_hover_text("Biten her konuşma hafif bir modele bir kez okutulur.")
            .changed()
        {
            self.action(Action::AutoMemory(auto));
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Claude Code hafızasını aktar")
                .on_hover_text("Claude Code'un bu bilgisayardaki proje notlarını okur. Asıl dosyalar değişmez.")
                .clicked()
            {
                self.action(Action::ImportClaude);
            }
            let others = s.projects.iter().filter(|project| project.id != s.active);
            let others: Vec<_> = others.map(|project| (project.id, &project.name)).collect();
            if !others.is_empty() {
                ui.menu_button("Başka projeden getir", |ui| {
                    ui.set_max_width(260.0);
                    for (id, name) in &others {
                        if ui.button(ending(name, 34)).clicked() {
                            self.action(Action::BringFacts(*id));
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text("Seçilen projenin bilgilerini bu projeye kopyalar.");
            }
            ui.label(RichText::new(&s.memory_notice).color(rgb(MUTED)));
        });
        card(ui, |ui| {
            let answer = ui.add(
                field(&mut self.note.0)
                    .desired_width(f32::INFINITY)
                    .hint_text(hint("Ajanların bilmesini istediğin bir şey yaz")),
            );
            let entered = answer.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.note.1, "Her projede geçerli");
                let ready = !self.note.0.trim().is_empty();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if accent(ui, "Ekle", ready) || entered && ready {
                        let text = std::mem::take(&mut self.note.0);
                        self.action(Action::Remember(text, self.note.1));
                    }
                });
            });
        });
        if s.facts.is_empty() {
            empty(
                ui,
                "Hafıza boş",
                "Sen yazdıkça ya da konuşmalar bittikçe burası dolar.",
            );
        }
        for fact in &s.facts {
            card(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(&fact.text).color(rgb(INK))).wrap());
                if !fact.detail.is_empty() {
                    egui::CollapsingHeader::new("Ayrıntı")
                        .id_salt(("fact", fact.id))
                        .show(ui, |ui| {
                            let text = RichText::new(&fact.detail);
                            panes::prose(ui, ("fact_detail", fact.id), text, 14);
                        });
                }
                ui.horizontal(|ui| {
                    let place = if fact.everywhere {
                        "Her proje"
                    } else {
                        "Bu proje"
                    };
                    let text = format!("{place} · {} · {}", fact.source, ago(fact.touched));
                    ui.small(RichText::new(text).color(rgb(MUTED)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if quiet(ui, "Sil").clicked() {
                            self.action(Action::Forget(fact.id));
                        }
                        for (label, copy) in [("Kopyala", true), ("Taşı", false)] {
                            ui.menu_button(RichText::new(label).color(rgb(MUTED)), |ui| {
                                ui.set_max_width(260.0);
                                if !fact.everywhere && ui.button("Her proje").clicked() {
                                    self.action(Action::CarryFact(fact.id, None, copy));
                                    ui.close();
                                }
                                let others = s.projects.iter();
                                for project in others
                                    .filter(|project| fact.everywhere || project.id != s.active)
                                {
                                    if ui.button(ending(&project.name, 34)).clicked() {
                                        let place = Some(project.id);
                                        self.action(Action::CarryFact(fact.id, place, copy));
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                });
            });
        }
    }
    fn settings(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        if s.settings.is_empty() {
            ui.label("Ayarlar yükleniyor…");
            return;
        }
        let saved = (s.company.clone(), s.settings.clone());
        if self.draft_source.as_ref() != Some(&saved) {
            // Kadro değişince kaydedilmemiş model ve avatar düzenlemeleri kaybolmasın.
            if let (Some((company, team)), Some((old_company, old_team))) =
                (&mut self.draft, &self.draft_source)
            {
                if company == old_company {
                    company.clone_from(&saved.0);
                }
                let edited = std::mem::replace(team, saved.1.clone());
                for (i, profile) in team.iter_mut().enumerate() {
                    if let (Some(new), Some(old)) = (edited.get(i), old_team.get(i))
                        && new != old
                    {
                        profile.clone_from(new);
                    }
                }
            } else {
                self.draft = Some(saved.clone());
            }
            self.draft_source = Some(saved.clone());
        }
        let Some((mut company, mut team)) = self.draft.take() else {
            return;
        };
        let idle = !s.session.stage.running() && !s.testing;
        let dirty = (&company, &team) != (&saved.0, &saved.1);
        ui.horizontal_wrapped(|ui| {
            heading(ui, "Ayarlar");
            if accent(ui, "Kaydet", idle && dirty) {
                self.action(Action::Configure(Box::new(company.clone()), team.clone()));
            }
            if dirty {
                if ui.button("Vazgeç").clicked() {
                    (company, team) = saved.clone();
                }
                ui.label(RichText::new("Kaydedilmemiş değişiklik var").color(rgb(WARN)));
            }
        });

        section(ui, "Hesap", |ui| self.account(ui, s));
        section(ui, "Ofis görünümü", |ui| {
            if ui
                .checkbox(&mut self.reduced, "Karakter hareketini azalt")
                .changed()
                && self.reduced
            {
                self.scene.snap();
            }
        });

        section(ui, "Sohbet", |ui| {
            ui.small("Kota dolunca veya hata olunca sohbet bu sırayla bir sonrakine geçer. Konuşma ve yapılan işler yeni modele aktarılır.");
            let mut change = None;
            let count = company.chat.len();
            for (i, choice) in company.chat.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{}.", i + 1)).color(rgb(MUTED)));
                    model_picker(ui, s, ("chat", i), choice);
                    if i > 0 && quiet(ui, "Yukarı").clicked() {
                        change = Some((i, true));
                    }
                    if count > 1 && quiet(ui, "Kaldır").clicked() {
                        change = Some((i, false));
                    }
                });
            }
            match change {
                Some((i, true)) => company.chat.swap(i, i - 1),
                Some((i, false)) => {
                    company.chat.remove(i);
                }
                None => {}
            }
            ui.horizontal(|ui| {
                if quiet(ui, "+ Model ekle").clicked() {
                    company.chat.push(Choice::new(Connector::OpenCode, FREE));
                }
                if quiet(ui, "Varsayılan sıra").clicked() {
                    company.chat = Company::default().chat;
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Görünüm");
                for (theme, name) in [
                    (Theme::System, "Sistem"),
                    (Theme::Light, "Açık"),
                    (Theme::Dark, "Koyu"),
                ] {
                    if ui
                        .selectable_label(s.company.theme == theme, name)
                        .clicked()
                    {
                        company.theme = theme;
                        self.action(Action::SetTheme(theme));
                    }
                }
            });
        });

        section(ui, "Komutlar", |ui| {
            ui.checkbox(&mut company.commands, "Ajanlar komut çalıştırabilsin");
            ui.small("Test, derleme ve denetim komutları projenin geçici kopyasında kendiliğinden çalışır. Diğerleri senden izin ister.");
            ui.scope(|ui| {
                ui.checkbox(&mut company.full_access, "Tam erişim: hiçbir şey için izin sorma");
                if company.full_access {
                    ui.label(
                        RichText::new("Kurulum, git, yayın ve silme komutları ile bütün araçlar sormadan çalışır. Komutlar geçici kopyada başlar ama bilgisayarındaki diğer dosyalara ve internete senin yetkinle erişebilir.")
                            .size(12.5)
                            .color(rgb(WARN)),
                    );
                }
            });
        });

        section(ui, "Eklentiler", |ui| {
            self.plugins(ui, s, &mut company.plugins)
        });
        section(ui, "Araçlar", |ui| {
            ui.checkbox(&mut company.web, "Web'de arama ve sayfa okuma");
            ui.small("Arama Claude hesabınla yapılır ve sormadan çalışır. Sayfa okuma her site için bir kez izin ister.");
            ui.add_space(4.0);
            ui.strong("MCP sunucuları");
            if s.servers.is_empty() && company.servers.is_empty() {
                ui.small("Tanımlı sunucu yok. Aşağıdan ekleyebilirsin.");
            }
            let mut names = s.servers.clone();
            names.extend(
                company
                    .servers
                    .keys()
                    .filter(|n| !s.servers.contains(n))
                    .cloned(),
            );
            for name in names {
                ui.horizontal_wrapped(|ui| {
                    let mut on = company.mcp.contains(&name);
                    if ui.checkbox(&mut on, &name).changed() {
                        if on {
                            company.mcp.insert(name.clone());
                        } else {
                            company.mcp.remove(&name);
                        }
                    }
                    let own = company.servers.contains_key(&name);
                    let state = s.server_state.get(&name).map(String::as_str);
                    ui.small(
                        RichText::new(state.unwrap_or(if own {
                            "elle eklendi"
                        } else {
                            "Claude Code'da tanımlı"
                        }))
                        .color(rgb(MUTED)),
                    );
                    if own && quiet(ui, "Sil").clicked() {
                        company.servers.remove(&name);
                        company.mcp.remove(&name);
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.add(
                    field(&mut self.server.0)
                        .hint_text(hint("Ad"))
                        .desired_width(130.0),
                );
                ui.add(
                    field(&mut self.server.1)
                        .hint_text(hint("Başlatma komutu, örneğin npx -y paket-adı"))
                        .desired_width(380.0),
                );
                let (name, line) = (self.server.0.trim(), self.server.1.trim());
                let ready = !name.is_empty() && !line.is_empty() && !name.contains('/');
                if ui.add_enabled(ready, egui::Button::new("Ekle")).clicked() {
                    company.servers.insert(name.to_owned(), line.to_owned());
                    let needs = std::mem::take(&mut self.server_needs);
                    if !needs.is_empty() {
                        company.server_env.insert(name.to_owned(), needs);
                    }
                    company.mcp.insert(name.to_owned());
                    self.server = Default::default();
                }
            });
            if !self.server_needs.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "Bu araç şu ortam değişkenlerini ister: {}. Değerlerini Windows ortam değişkenlerine sen ekle, uygulama yalnızca adlarını saklar.",
                        self.server_needs.join(", ")
                    ))
                    .size(12.5)
                    .color(rgb(WARN)),
                );
            }
            ui.add_space(4.0);
            ui.strong("Araç ara");
            ui.horizontal(|ui| {
                let input = ui.add(
                    field(&mut self.tool_query)
                        .hint_text(hint("Örneğin github, postgres, figma"))
                        .desired_width(300.0),
                );
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ready = !self.tool_query.trim().is_empty() && !s.finding;
                if ui.add_enabled(ready, egui::Button::new("Ara")).clicked() || enter && ready {
                    self.action(Action::FindTools(self.tool_query.clone()));
                }
                if s.finding {
                    ui.small("Aranıyor…");
                }
            });
            match &s.found {
                Some(Err(error)) => {
                    ui.label(RichText::new(error).color(rgb(BAD)));
                }
                Some(Ok(found)) if found.is_empty() => {
                    ui.small("Bu bilgisayarda çalışabilen bir araç bulunamadı.");
                }
                Some(Ok(found)) => {
                    ScrollArea::vertical()
                        .id_salt("found")
                        .max_height(330.0)
                        .show(ui, |ui| {
                            for tool in found {
                                ui.horizontal_top(|ui| {
                                    if ui.button("Seç").clicked() {
                                        let name =
                                            tool.name.rsplit('/').next().unwrap_or(&tool.name);
                                        self.server = (name.to_owned(), tool.command.clone());
                                        self.server_needs = tool.needs.clone();
                                    }
                                    ui.vertical(|ui| {
                                        ui.label(bold(&tool.name, 13.5));
                                        ui.add(
                                            egui::Label::new(RichText::new(&tool.about).size(12.5))
                                                .wrap(),
                                        );
                                        let mut line = tool.command.clone();
                                        if !tool.needs.is_empty() {
                                            line.push_str(&format!(
                                                "  ·  ister: {}",
                                                tool.needs.join(", ")
                                            ));
                                        }
                                        ui.small(RichText::new(line).color(rgb(MUTED)));
                                        if tool.link.starts_with("https://") {
                                            ui.hyperlink_to(
                                                RichText::new("Kaynak kodu").size(12.0),
                                                &tool.link,
                                            );
                                        }
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        });
                    ui.small("Liste resmî MCP kayıt defterinden gelir ama araçlar denetlenmiş sayılmaz. Kaynağına bakıp güvendiğini seç, üstteki kutudan Ekle ve Kaydet.");
                }
                None => {}
            }
            ui.small("Sunucu bilgisayarında program olarak çalışır, güvendiğini aç. Her aracı ilk kullanımda izin ister. Anahtarları buraya yazma.");
        });

        section(ui, "Kadro", |ui| {
            ui.checkbox(&mut company.auto_staff, "Kendi kendini ayarlasın")
                .on_hover_text("CTO her işe bakıp kaç çalışan ve kaç yönetici gerektiğine kendisi karar verir.");
            if company.auto_staff {
                ui.horizontal(|ui| {
                    ui.label("En fazla");
                    ui.add(
                        egui::Slider::new(&mut company.staff_limit, 2..=Agent::MAX).suffix(" kişi"),
                    );
                });
                ui.small("CTO küçük işte birkaç kişi, büyük işte bölge yöneticileriyle kalabalık bir kadro kurar. Yöneticiler kod yazmaz.");
                return;
            }
            ui.horizontal_wrapped(|ui| {
                let mut count = self.roster_slider.unwrap_or(s.settings.len());
                let mut resize = None;
                let response = ui.add_enabled(
                    idle,
                    egui::Slider::new(&mut count, Agent::MIN..=Agent::MAX).suffix(" ajan"),
                );
                if response.dragged() {
                    self.roster_slider = Some(count);
                } else if response.drag_stopped() || response.changed() {
                    self.roster_slider = None;
                    resize = Some(count);
                }
                for preset in [1, 3, 10, 30, 60] {
                    if ui
                        .add_enabled(idle, egui::Button::new(preset.to_string()))
                        .clicked()
                    {
                        self.roster_slider = None;
                        resize = Some(preset);
                    }
                }
                if let Some(count) = resize.filter(|count| *count != s.settings.len()) {
                    self.action(Action::ResizeRoster(count));
                }
            });
            let levels = org::levels(&team);
            let summary: Vec<_> = Level::CHAIN
                .into_iter()
                .filter_map(|level| {
                    let count = levels.iter().filter(|l| **l == Some(level)).count();
                    (count > 0).then(|| format!("{count} {}", level.label()))
                })
                .collect();
            ui.label(RichText::new(summary.join("  ·  ")).color(rgb(ACCENT)));
            ui.small(if levels.iter().flatten().count() == 1 {
                "Tek ajan hem planlar hem kodlar."
            } else {
                "Yöneticiler kod yazmaz. İşleri CTO dağıtır, kodu çalışanlar yazar."
            });
        });

        section(ui, "Sağlayıcılar", |ui| {
            for connector in Connector::ALL {
                let probe = s.probes.get(&connector);
                let ready = probe.is_some_and(crate::providers::Probe::usable);
                ui.horizontal_wrapped(|ui| {
                    dot(ui, status_color(if ready { 0 } else { 3 }));
                    ui.strong(connector.label());
                    ui.small(probe.map_or("Denetleniyor…", |p| p.message.as_str()));
                    let all = crate::providers::allowances();
                    if connector != Connector::OpenCode
                        && let Some(list) = all.get(Choice::new(connector, "").slot())
                    {
                        let text: Vec<_> = list
                            .iter()
                            .map(|item| format!("{} %{}", item.name, item.left))
                            .collect();
                        ui.small(
                            RichText::new(format!("Kalan: {}", text.join(", "))).color(rgb(MUTED)),
                        );
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let Some(probe) = probe else {
                        return;
                    };
                    ui.add_space(20.0);
                    let (signed, account) = (probe.signed, probe.account.as_str());
                    if s.signing == Some(connector) {
                        ui.add(egui::Spinner::new().size(14.0));
                        ui.small("Hesap işlemi sürüyor. Pencere açıldıysa orada tamamla");
                        return;
                    }
                    ui.small(match signed {
                        Some(true) if account.is_empty() => "Giriş yapıldı".to_owned(),
                        Some(true) => format!("Hesap: {account}"),
                        Some(false) => "Giriş yapılmadı".to_owned(),
                        None => "Giriş durumu bilinmiyor".to_owned(),
                    });
                    if s.signing.is_some() {
                        return;
                    }
                    let open = connector == Connector::OpenCode;
                    let free = idle && !s.chatting && !s.updating;
                    if signed != Some(true) || open {
                        let label = if open { "Hesap bağla" } else { "Giriş yap" };
                        if quiet(ui, label)
                            .on_hover_text("İstemcinin kendi giriş penceresini açar. Uygulama şifre veya anahtar görmez.")
                            .clicked()
                        {
                            self.action(Action::ClientSignIn(vec![connector]));
                        }
                    }
                    if signed == Some(true) && free {
                        if open {
                            if quiet(ui, "Hesap kaldır")
                                .on_hover_text("Hangi hesabın kaldırılacağını OpenCode kendi penceresinde sorar.")
                                .clicked()
                            {
                                self.sign_later = true;
                                self.action(Action::ClientSignOut(connector, false));
                            }
                        } else {
                            if quiet(ui, "Hesap değiştir").clicked() {
                                self.leaving = Some((connector, true));
                            }
                            if quiet(ui, "Çıkış yap").clicked() {
                                self.leaving = Some((connector, false));
                            }
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(20.0);
                    ui.small("Aynı anda");
                    let mut limit = company.limit(connector);
                    if ui
                        .add(egui::DragValue::new(&mut limit).range(1..=Agent::MAX))
                        .changed()
                    {
                        company.limits.insert(connector, limit);
                    }
                    if connector == Connector::OpenCode {
                        ui.small("yerel");
                        let mut limit = company.limit(Connector::Ollama);
                        if ui
                            .add(egui::DragValue::new(&mut limit).range(1..=8))
                            .on_hover_text(
                                "Aynı anda çalışacak Ollama çağrısı. Belleğe göre ayarla.",
                            )
                            .changed()
                        {
                            company.limits.insert(Connector::Ollama, limit);
                        }
                    }
                    {
                        let mut path = company
                            .executables
                            .get(&connector)
                            .cloned()
                            .unwrap_or_default();
                        if ui
                            .add(
                                field(&mut path)
                                    .hint_text(hint("Yürütülebilir dosya yolu (isteğe bağlı)"))
                                    .desired_width(280.0),
                            )
                            .changed()
                        {
                            company.executables.insert(connector, path);
                        }
                    }
                });
            }
            let open = s.probes.get(&Connector::OpenCode);
            if open
                .is_some_and(|p| p.ready && !p.models.iter().any(|m| m.id.starts_with("nvidia/")))
            {
                Frame::new()
                    .fill(rgb(RAISED))
                    .corner_radius(12.0)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.label(bold("Nvidia henüz bağlı değil", 14.0));
                        ui.label("Nvidia modelleri ücretsiz API anahtarıyla çalışır. Anahtarı aldıktan sonra açılan pencereye yapıştır, ardından bağlantıları yeniden denetle.");
                        ui.horizontal(|ui| {
                            ui.hyperlink_to("1. Anahtar al", "https://build.nvidia.com/settings/api-keys");
                            if accent(ui, "2. OpenCode'a bağla", true) {
                                self.action(Action::ClientSignIn(vec![Connector::OpenCode]));
                            }
                        });
                    });
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        idle && !s.probing,
                        egui::Button::new("Bağlantıları yeniden denetle"),
                    )
                    .clicked()
                {
                    self.action(Action::Probe);
                }
                let update = egui::Button::new("İstemcileri kur ve güncelle");
                if ui
                    .add_enabled(idle && !s.chatting && !s.updating, update)
                    .clicked()
                {
                    self.action(Action::UpdateClients);
                }
                ui.checkbox(&mut company.auto_update, "Her açılışta kendiliğinden");
                if s.updating {
                    ui.small("Kuruluyor ve güncelleniyor…");
                } else if let Some(connector) = s.signing {
                    ui.small(format!("{} girişi bekleniyor…", connector.label()));
                } else if s.probing {
                    ui.small("Denetim sürüyor…");
                } else if s.pulsing {
                    ui.small("Ücretsiz modeller yoklanıyor…");
                }
            });
            if !s.sign_notice.is_empty() {
                ui.small(RichText::new(&s.sign_notice).color(rgb(WARN)));
            }
            for (connector, text) in &s.updates {
                ui.small(format!("{}  ·  {text}", connector.label()));
            }
            for (label, reason, seconds) in &s.resting {
                ui.small(
                    RichText::new(format!("{label} dinleniyor · {seconds} sn · {reason}"))
                        .color(rgb(WARN)),
                );
            }
        });

        let mut tested = None;
        section(ui, "Kademelere göre modeller", |ui| {
            ui.small("Her kademe listedeki ilk uygun modeli kullanır. Kota dolarsa veya sağlayıcıya erişilemezse sıradakine geçer, yerel model her zaman en sondadır.");
            for level in Level::CHAIN {
                ui.add_space(5.0);
                ui.label(RichText::new(level.label()).strong().color(rgb(ACCENT)));
                let chain = company.chains.entry(level).or_default();
                let mut remove = None;
                let mut raise = None;
                for (i, choice) in chain.iter_mut().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.small(format!("{}.", i + 1));
                        model_picker(ui, s, (level, i), choice);
                        if i > 0 && quiet(ui, "Yukarı").clicked() {
                            raise = Some(i);
                        }
                        if quiet(ui, "Kaldır").clicked() {
                            remove = Some(i);
                        }
                        test_button(ui, s, choice, idle, &mut tested);
                    });
                }
                if let Some(i) = raise {
                    chain.swap(i, i - 1);
                }
                if let Some(i) = remove {
                    chain.remove(i);
                }
                if quiet(ui, "+ Model ekle").clicked() {
                    chain.push(Choice::new(Connector::OpenCode, FREE));
                }
            }
            ui.checkbox(
                &mut company.spread,
                "Çalışanları listedeki sağlayıcılara dağıt",
            )
            .on_hover_text("Kalabalık ekipte tek sağlayıcının kotası hemen dolmasın diye çalışanlar farklı modellerden başlar.");
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut company.local_enabled, "Son çare yerel model");
                if company.local_enabled {
                    model_picker(ui, s, (Level::Auto, 0), &mut company.local);
                    test_button(ui, s, &company.local, idle, &mut tested);
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label("Herkes tek sağlayıcı kullansın:");
                for connector in Connector::ALL {
                    if quiet(ui, connector.label()).clicked() {
                        for level in Level::CHAIN {
                            let chain = company.chains.entry(level).or_default();
                            chain.retain(|c| c.connector == connector && !c.is_local());
                            if chain.is_empty() {
                                *chain = if connector == Connector::OpenCode {
                                    vec![Choice::new(connector, FREE)]
                                } else {
                                    vec![Choice::new(connector, "")]
                                };
                            }
                        }
                    }
                }
                if quiet(ui, "Yalnızca yerel").clicked() {
                    for level in Level::CHAIN {
                        let only = vec![Choice::new(Connector::OpenCode, LOCAL)];
                        company.chains.insert(level, only);
                    }
                }
                if quiet(ui, "Önerilen dağılım").clicked() {
                    let fresh = Company::default();
                    company.chains = fresh.chains;
                    company.local = fresh.local;
                    company.local_enabled = true;
                    company.spread = fresh.spread;
                }
            });
        });
        if let Some(choice) = tested {
            self.action(Action::TestConnection(choice));
        }

        section(ui, "Koltuklar", |ui| {
            ui.small("İsteğe bağlı. Boş bırakılan koltuk kademesinin model sırasını kullanır.");
            let levels = org::levels(&team);
            for (i, profile) in team.iter_mut().enumerate() {
                let agent = Agent::new(i);
                let level = levels[i].map_or("Kadro dışında", Level::label);
                let own = if profile.connector == Connector::Default {
                    String::new()
                } else {
                    format!(
                        "  ·  {}",
                        Choice::new(profile.connector, &profile.model).label()
                    )
                };
                egui::CollapsingHeader::new(format!(
                    "{}  ·  {level}{own}",
                    profile.display_name(agent)
                ))
                .id_salt(("seat", i))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let mut active = !profile.disabled;
                        if ui.checkbox(&mut active, "Kadroda").changed() {
                            profile.disabled = !active;
                        }
                        ui.add(
                            field(&mut profile.name)
                                .hint_text(hint(agent.name()))
                                .desired_width(120.0),
                        );
                        egui::ComboBox::from_id_salt(("level", i))
                            .selected_text(profile.level.label())
                            .show_ui(ui, |ui| {
                                for level in Level::ALL {
                                    ui.selectable_value(&mut profile.level, level, level.label());
                                }
                            });
                    });
                    ui.horizontal_wrapped(|ui| {
                        let mut choice = Choice::new(profile.connector, &profile.model);
                        model_picker(ui, s, ("seat", i), &mut choice);
                        profile.connector = choice.connector;
                        profile.model = choice.model;
                        if profile.connector != Connector::Default
                            && quiet(ui, "Kademeye dön").clicked()
                        {
                            profile.connector = Connector::Default;
                            profile.model.clear();
                        }
                    });
                    ui.add(
                        TextEdit::multiline(&mut profile.instruction)
                            .hint_text(hint("Her işte geçerli kalıcı not. İş tanımını buraya yazma, onu yönetici verir."))
                            .desired_width(f32::INFINITY)
                            .desired_rows(1),
                    );
                });
            }
        });
        ui.small(format!("Yerel veri  {}", self.data_folder.display()));
        self.draft = Some((company, team));
    }
    fn account(&mut self, ui: &mut egui::Ui, s: &Snapshot) {
        let cloud = &s.cloud;
        let muted = |text: &str| RichText::new(text).color(rgb(MUTED));
        if cloud.email.is_empty() {
            ui.label(muted("Giriş yapınca hafıza, model tercihleri, projelerin adı ve sohbetler öteki cihazlarına da gelir. Bu cihazdakiler hesaba eklenir."));
            let mut entered = false;
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    field(&mut self.login.0)
                        .desired_width(250.0)
                        .hint_text(hint("E-posta")),
                );
                let answer = ui.add(
                    field(&mut self.login.1)
                        .password(true)
                        .desired_width(190.0)
                        .hint_text(hint("Parola")),
                );
                entered = answer.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            let mail = self.login.0.contains('@') && !cloud.busy;
            let ready = mail && !self.login.1.is_empty();
            ui.horizontal_wrapped(|ui| {
                let enter = accent(ui, "Giriş yap", ready) || entered && ready;
                let create = ui
                    .add_enabled(ready, egui::Button::new("Hesap oluştur"))
                    .on_hover_text("Parola en az 6 karakter olmalı")
                    .clicked();
                if enter || create {
                    let password = std::mem::take(&mut self.login.1);
                    let mail = self.login.0.trim().to_owned();
                    self.action(Action::SignIn(mail, password, create));
                }
                if ui
                    .add_enabled(mail, egui::Button::new("Parolamı unuttum"))
                    .clicked()
                {
                    self.action(Action::ResetPassword(self.login.0.trim().to_owned()));
                }
                if cloud.busy {
                    ui.spinner();
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.strong(&cloud.email);
                let state = match cloud.synced {
                    _ if cloud.busy => "eşitleniyor…".to_owned(),
                    Some(at) if at.elapsed().as_secs() < 60 => "az önce eşitlendi".to_owned(),
                    Some(at) => format!("{} dk önce eşitlendi", at.elapsed().as_secs() / 60),
                    None => "henüz eşitlenmedi".to_owned(),
                };
                ui.label(muted(&state));
            });
            let mut chats = cloud.chats;
            if ui
                .checkbox(&mut chats, "Sohbetleri de eşitle")
                .on_hover_text("Yazışmalar ve adım başlıkları gider. Dosya içerikleri ve komut çıktıları bu cihazda kalır.")
                .changed()
            {
                self.action(Action::ShareChats(chats));
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!cloud.busy, egui::Button::new("Şimdi eşitle"))
                    .clicked()
                {
                    self.action(Action::SyncNow);
                }
                if !cloud.managed
                    && ui
                        .button("Çıkış yap")
                        .on_hover_text("Bu cihazdaki kayıtlar durur")
                        .clicked()
                {
                    self.action(Action::SignOut);
                }
            });
            if cloud.managed {
                ui.small(
                    "Reminote hesabınla bağlısın; çıkış yapmak için Reminote’tan çıkman yeterli.",
                );
            }
            ui.small("Proje klasörleri, MCP sunucuları, tam erişim izni ve Claude, Codex gibi hesap girişleri her cihazda ayrı kalır.");
        }
        if !cloud.notice.is_empty() {
            let color = if cloud.failed { BAD } else { MUTED };
            ui.label(RichText::new(&cloud.notice).color(rgb(color)));
        }
    }
    /// Sistem penceresi ayrı iş parçacığında açılır, ofis donmaz.
    fn pick_folder(&mut self, ctx: &egui::Context) {
        let (send, receive) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let pick = move || {
            let folder = rfd::FileDialog::new()
                .set_title("Proje klasörünü seç")
                .pick_folder();
            let _ = send.send(folder);
            ctx.request_repaint();
        };
        // Mac pencereyi yalnızca ana iş parçacığında açar.
        if cfg!(target_os = "macos") {
            pick();
        } else {
            std::thread::spawn(pick);
        }
        self.picked = Some(receive);
    }
    fn remove_dialog(&mut self, ctx: &egui::Context, s: &Snapshot) {
        let Some(project) = self
            .removing
            .and_then(|id| s.projects.iter().find(|p| p.id == id))
        else {
            self.removing = None;
            return;
        };
        let busy = project.id == s.active && (s.session.stage.running() || s.testing);
        egui::Window::new("Projeyi kaldır")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(bold(&project.name, 16.0));
                if !project.folder.is_empty() {
                    ui.monospace(&project.folder);
                }
                ui.label(format!(
                    "Uygulamadaki {} oturumu, kararları ve konuşmaları kalıcı olarak silinir. Klasöründeki dosyalara dokunulmaz.",
                    project.sessions
                ));
                if busy {
                    ui.label(
                        RichText::new("Bu projede çalışma sürüyor. Önce bitmesini bekle veya iptal et.")
                            .color(rgb(WARN)),
                    );
                }
                ui.horizontal(|ui| {
                    let label = bold("Projeyi kaldır", 14.0).color(Color32::WHITE);
                    let button = egui::Button::new(label).fill(rgb(BAD)).stroke(Stroke::NONE);
                    if ui.add_enabled(!busy, button).clicked() {
                        self.action(Action::Remove(project.id));
                        self.removing = None;
                    }
                    if ui.button("Vazgeç").clicked() {
                        self.removing = None;
                    }
                });
            });
    }
    /// Giriş yapılmamış istemciler için istemcinin kendi giriş penceresini açtırır.
    fn sign_in_dialog(&mut self, ctx: &egui::Context, s: &Snapshot) {
        // Kurulum sürerken liste değişir, sorular bitince sorulur.
        if self.sign_later || (s.signing.is_none() && (s.updating || s.probing)) {
            return;
        }
        let missing: Vec<Connector> = Connector::ALL
            .into_iter()
            .filter(|connector| !s.company.no_sign_in.contains(connector))
            .filter(|connector| {
                s.probes
                    .get(connector)
                    .is_some_and(|probe| probe.signed == Some(false))
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        egui::Window::new("Hesaplara giriş yap")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label("Bu istemciler kurulu ama hesaba giriş yapılmamış. Giriş, istemcinin kendi penceresinde yapılır. Uygulama şifre veya anahtar görmez.");
                ui.add_space(4.0);
                for connector in &missing {
                    ui.horizontal(|ui| {
                        dot(ui, status_color(3));
                        ui.strong(connector.label());
                        if *connector == Connector::OpenCode {
                            ui.small("Nvidia ve öteki hesaplar için, ücretsiz modeller girişsiz çalışır");
                        }
                        if s.signing == Some(*connector) {
                            ui.add(egui::Spinner::new().size(14.0));
                            ui.small("Açılan pencerede girişi tamamla");
                        } else if s.signing.is_none() && quiet(ui, "Giriş yap").clicked() {
                            self.action(Action::ClientSignIn(vec![*connector]));
                        }
                    });
                }
                if !s.sign_notice.is_empty() {
                    ui.label(RichText::new(&s.sign_notice).color(rgb(WARN)));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let label = if missing.len() > 1 {
                        "Hepsine sırayla giriş yap"
                    } else {
                        "Giriş yap"
                    };
                    if accent(ui, label, s.signing.is_none()) {
                        self.action(Action::ClientSignIn(missing.clone()));
                    }
                    if ui.button("Şimdi değil").clicked() {
                        self.sign_later = true;
                    }
                    if quiet(ui, "Bunları bir daha sorma")
                        .on_hover_text("Ayarlar → Sağlayıcılar bölümünden yine giriş yapabilirsin.")
                        .clicked()
                    {
                        self.action(Action::NoSignIn(missing.clone()));
                    }
                });
            });
    }
    fn sign_out_dialog(&mut self, ctx: &egui::Context, s: &Snapshot) {
        let Some((connector, again)) = self.leaving else {
            return;
        };
        let name = connector.label();
        egui::Window::new(if again { "Hesap değiştir" } else { "Çıkış yap" })
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                if let Some(probe) = s.probes.get(&connector).filter(|p| !p.account.is_empty()) {
                    ui.label(bold(&probe.account, 14.0));
                }
                ui.label(format!(
                    "{name} hesabından bu bilgisayarda çıkılır. Terminalde ve aynı girişi kullanan öteki uygulamalarda da yeniden giriş gerekir."
                ));
                if again {
                    ui.label("Ardından giriş penceresi açılır. Tarayıcı eski hesapla açılırsa önce orada hesabı değiştir.");
                }
                ui.horizontal(|ui| {
                    let label = if again { "Çık ve yeniden gir" } else { "Çıkış yap" };
                    if accent(ui, label, true) {
                        // Kendi isteğiyle çıkana hemen giriş sorulmaz.
                        self.sign_later = true;
                        self.leaving = None;
                        self.action(Action::ClientSignOut(connector, again));
                    }
                    if ui.button("Vazgeç").clicked() {
                        self.leaving = None;
                    }
                });
            });
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(receive) = &self.picked {
            match receive.try_recv() {
                Ok(folder) => {
                    let placing = self.placing.take();
                    if let (Some(folder), Some(id)) = (&folder, placing) {
                        self.action(Action::SetFolder(id, folder.clone()));
                    } else if let Some(folder) = folder {
                        if self.project_name.trim().is_empty()
                            && let Some(name) = folder.file_name()
                        {
                            self.project_name = name.to_string_lossy().into_owned();
                        }
                        self.project_folder = folder.to_string_lossy().into_owned();
                    }
                    self.picked = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.picked = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.new_project {
            egui::Window::new("Yeni proje")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Proje adı");
                    ui.add(field(&mut self.project_name).desired_width(375.0));
                    ui.label("Klasör · yalnızca fikir çalışması için boş kalabilir");
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(self.picked.is_none(), egui::Button::new("Klasör seç…"))
                            .clicked()
                        {
                            self.pick_folder(ctx);
                        }
                        if self.project_folder.is_empty() {
                            ui.label(RichText::new("Seçilmedi").color(rgb(MUTED)));
                        } else {
                            ui.monospace(ending(&self.project_folder, 46))
                                .on_hover_text(&self.project_folder);
                            if quiet(ui, "Temizle").clicked() {
                                self.project_folder.clear();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if accent(ui, "Proje oluştur", !self.project_name.trim().is_empty()) {
                            let name = std::mem::take(&mut self.project_name);
                            let folder = std::mem::take(&mut self.project_folder);
                            self.action(Action::Create(name, folder));
                            self.new_project = false;
                        }
                        if ui.button("Vazgeç").clicked() {
                            self.new_project = false;
                        }
                    });
                });
        }
        if let Some((mut choice, mut reason, mut questions)) = self.edit.take() {
            let mut retain = true;
            egui::Window::new("Karar düzeltmesi")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width((ctx.screen_rect().width() - 80.0).min(620.0));
                    // Düğmeler kısa pencerede de altta görünür kalır.
                    let most = (ctx.screen_rect().height() - 170.0).max(120.0);
                    ScrollArea::vertical()
                        .id_salt("edit_decision")
                        .max_height(most)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (label, text) in [
                                ("Seçim", &mut choice),
                                ("Gerekçe", &mut reason),
                                ("Açık sorular · her satıra bir soru", &mut questions),
                            ] {
                                ui.label(label);
                                panes::typed(ui, label, 8, |ui| {
                                    ui.add(TextEdit::multiline(text).desired_width(f32::INFINITY))
                                });
                                ui.add_space(6.0);
                            }
                        });
                    ui.horizontal(|ui| {
                        if accent(
                            ui,
                            "Yeni sürümü kaydet",
                            !choice.trim().is_empty() && !reason.trim().is_empty(),
                        ) {
                            let open = questions
                                .lines()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned)
                                .collect();
                            self.action(Action::Revise(choice.clone(), reason.clone(), open));
                            retain = false;
                        }
                        if ui.button("Vazgeç").clicked() {
                            retain = false;
                        }
                    });
                });
            if retain {
                self.edit = Some((choice, reason, questions));
            }
        }
        if self.clear {
            egui::Window::new("Proje geçmişini sil")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Bu projenin yerel oturumları, kararları, sohbetleri ve eski toplantıları silinir. Hafıza sekmesindeki bilgiler kalır.");
                    ui.label(
                        "Sağlayıcı kayıtları için ilgili sağlayıcının silme ayarlarını kullan.",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Yerel kayıtları sil").clicked() {
                            self.action(Action::Clear);
                            self.clear = false;
                        }
                        if ui.button("Vazgeç").clicked() {
                            self.clear = false;
                        }
                    });
                });
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let s = self.receive.borrow_and_update().clone();
        let night = match s.company.theme {
            Theme::Light => false,
            Theme::Dark => true,
            Theme::System => ctx.system_theme() == Some(egui::Theme::Dark),
        };
        if self.painted != Some(night) {
            self.painted = Some(night);
            DARK.store(night, Ordering::Relaxed);
            // egui iki temayı ayrı tutar, ikisine de aynı görünüm verilir.
            ctx.set_theme(if night {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
            paint(ctx);
        }
        if self.seen_project != s.active {
            self.scene.snap();
            self.scene.clear_bubbles();
            self.files.clear();
            self.selection = None;
            self.seen_project = s.active;
        }
        if self.seen_session != s.session.id {
            self.seen_session = s.session.id;
            self.arrivals = vec![f64::NEG_INFINITY; s.session.messages.len()];
        }
        let now = ctx.input(|i| i.time);
        self.arrivals.resize(s.session.messages.len(), now);
        self.talks = s
            .talks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if !s.live.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(90));
        }
        if self.scene_roster != s.settings.len() {
            self.scene_roster = s.settings.len();
            self.scene.reset();
            self.scene.snap();
            if let Some(Selection::Agent(agent)) = self.selection
                && agent.index() >= s.settings.len()
            {
                self.selection = None;
            }
        }
        self.top(ctx, &s);
        self.folder_warning(ctx, &s);
        self.sign_in_dialog(ctx, &s);
        self.sign_out_dialog(ctx, &s);
        let asking = s.permits.first();
        if asking != self.asked {
            // Pencere arkadaysa görev çubuğunda yanıp söner.
            #[cfg(windows)]
            let called = crate::embed::call_attention;
            #[cfg(not(windows))]
            let called = || false;
            if asking.is_some() && !ctx.input(|i| i.focused) && !called() {
                let urgent = egui::UserAttentionType::Informational;
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(urgent));
            }
            self.asked = asking;
        }
        if self.tab == Tab::Chat {
            // İzin kutusu sohbetin içinde görünür.
        } else if !matches!(self.tab, Tab::Settings | Tab::Shared) {
            self.conversation(ctx, &s);
        } else if self.asked.is_some() {
            egui::TopBottomPanel::bottom("permission")
                .frame(surface(PANEL, 18, 12))
                .show(ctx, |ui| self.permission(ui, &s));
        }
        match self.tab {
            Tab::Chat => {
                let mut view = std::mem::take(&mut self.chat);
                for action in view.show(ctx, &s, |ui| self.permission(ui, &s)) {
                    self.action(action);
                }
                self.chat = view;
            }
            Tab::Office => self.office(ctx, &s),
            tab => {
                egui::CentralPanel::default()
                    .frame(surface(BASE, 0, 0))
                    .show(ctx, |ui| {
                        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                            // Satırlar geniş ekranda okunabilir uzunlukta kalır.
                            let width = (ui.available_width() - 44.0).min(1080.0);
                            let side = (ui.available_width() - width) * 0.5;
                            ui.horizontal(|ui| {
                                ui.add_space(side);
                                ui.vertical(|ui| {
                                    ui.set_width(width);
                                    ui.add_space(8.0);
                                    match tab {
                                        Tab::Company => self.company(ui, &s),
                                        Tab::Tasks => self.tasks(ui, &s),
                                        Tab::Memory => self.memory(ui, &s),
                                        Tab::Shared => self.shared(ui, &s),
                                        Tab::Settings => self.settings(ui, &s),
                                        Tab::Office | Tab::Chat => {}
                                    }
                                    ui.add_space(20.0);
                                });
                            });
                        });
                    });
            }
        }
        self.dialogs(ctx);
        self.remove_dialog(ctx, &s);
        self.budget_dialog(ctx, &s);
    }
}
pub fn surface(color: u32, h: i8, v: i8) -> Frame {
    Frame::new()
        .fill(rgb(color))
        .inner_margin(Margin::symmetric(h, v))
}
fn visuals_text(widgets: &mut egui::style::Widgets) {
    for state in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.fg_stroke = Stroke::new(1.2_f32, rgb(0x2c3654));
    }
}
/// Windows'ta sistem yazı tipi kullanılır, yoksa egui varsayılanı kalır.
fn style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let regular = fonts.families[&egui::FontFamily::Proportional].clone();
    let mut heavy = regular;
    for (name, file) in [("segoe", "segoeui.ttf"), ("segoe-bold", "seguisb.ttf")] {
        let folder = std::env::var_os("WINDIR").map_or_else(PathBuf::new, PathBuf::from);
        if let Ok(data) = std::fs::read(folder.join("Fonts").join(file)) {
            fonts
                .font_data
                .insert(name.into(), Arc::new(egui::FontData::from_owned(data)));
            if name == "segoe" {
                if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    family.insert(0, name.into());
                }
            } else {
                heavy.insert(0, name.into());
            }
        }
    }
    fonts
        .families
        .insert(egui::FontFamily::Name(BOLD.into()), heavy);
    ctx.set_fonts(fonts);
    paint(ctx);
}
/// Temanın renkleri. Tema değişince yeniden uygulanır.
fn paint(ctx: &egui::Context) {
    let mut visuals = if dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = rgb(BASE);
    visuals.window_fill = rgb(PANEL);
    visuals.window_stroke = Stroke::new(1.0_f32, rgb(BORDER));
    visuals.window_corner_radius = 16.0.into();
    visuals.menu_corner_radius = 12.0.into();
    visuals.extreme_bg_color = rgb(0xf4f7fc);
    visuals.override_text_color = Some(rgb(INK));
    visuals.selection.bg_fill = rgb(0xd9e3ff);
    visuals.selection.stroke = Stroke::new(1.0_f32, rgb(ACCENT));
    let widgets = &mut visuals.widgets;
    for (state, fill) in [
        (&mut widgets.inactive, RAISED),
        (&mut widgets.hovered, 0xd6e0f4),
        (&mut widgets.active, 0xc6d4f0),
        (&mut widgets.open, 0xd6e0f4),
    ] {
        state.bg_fill = rgb(fill);
        state.weak_bg_fill = rgb(fill);
        state.bg_stroke = Stroke::new(1.0_f32, rgb(0xc9d3e6));
        state.corner_radius = 9.0.into();
        state.expansion = 0.0;
    }
    visuals_text(widgets);
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, rgb(BORDER));
    widgets.noninteractive.corner_radius = 9.0.into();
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(9.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size.y = 28.0;
        s.spacing.window_margin = Margin::same(18);
        s.spacing.menu_margin = Margin::same(8);
        for (kind, size) in [
            (egui::TextStyle::Body, 14.5),
            (egui::TextStyle::Button, 14.0),
            (egui::TextStyle::Small, 12.5),
        ] {
            s.text_styles.insert(kind, egui::FontId::proportional(size));
        }
    });
}
pub fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text)
        .font(egui::FontId::new(size, egui::FontFamily::Name(BOLD.into())))
        .color(rgb(INK))
}
fn logo(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 9.0, rgb(ACCENT));
    // Üst üste binen katlar, şirketin silsilesini anlatır.
    for (i, width) in [8.0, 13.0, 18.0].into_iter().enumerate() {
        let bar = egui::Rect::from_center_size(
            rect.center() + egui::vec2(0.0, i as f32 * 6.0 - 6.0),
            egui::vec2(width, 4.0),
        );
        ui.painter().rect_filled(bar, 2.0, Color32::WHITE);
    }
}
fn field(text: &mut String) -> TextEdit<'_> {
    TextEdit::singleline(text).margin(Margin::symmetric(10, 6))
}
pub fn hint(text: &str) -> RichText {
    RichText::new(text).color(rgb(0x8a95ad))
}
pub fn quiet(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(rgb(0x55617f))).frame(false))
}
fn chip(ui: &mut egui::Ui, text: &str, color: u32) {
    ui.add(
        egui::Button::new(RichText::new(text).color(rgb(color)))
            .small()
            .fill(rgb(color).gamma_multiply(0.14))
            .stroke(Stroke::NONE)
            .corner_radius(20.0)
            .sense(egui::Sense::hover()),
    );
}
/// Seçili sekmenin arkasındaki kapsül yeni sekmeye kayar.
fn segments<T: Copy + PartialEq>(ui: &mut egui::Ui, items: &[(T, &str)], value: &mut T) {
    Frame::new()
        .fill(rgb(FIELD))
        .corner_radius(12.0)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding.x = 10.0;
            ui.horizontal(|ui| {
                let id = ui.id().with("pill");
                let under = ui.painter().add(egui::Shape::Noop);
                let origin = ui.min_rect().left();
                let mut target = None;
                for (item, label) in items {
                    let on = item == value;
                    let color = rgb(if on { ACCENT } else { 0x55617f });
                    let button = egui::Button::new(RichText::new(*label).color(color))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(9.0);
                    let answer = ui.add(button);
                    if on {
                        target = Some(answer.rect);
                    }
                    if answer.clicked() {
                        *value = *item;
                    }
                }
                if let Some(rect) = target {
                    let ctx = ui.ctx().clone();
                    let left = ctx.animate_value_with_time(id, rect.left() - origin, 0.16);
                    let wide = ctx.animate_value_with_time(id.with("w"), rect.width(), 0.16);
                    let pill = egui::Rect::from_min_size(
                        egui::pos2(origin + left, rect.top()),
                        egui::vec2(wide, rect.height()),
                    );
                    let shape = egui::epaint::RectShape::filled(pill, 9.0, rgb(0xfffffe));
                    ui.painter().set(under, shape);
                }
            });
        });
}
fn card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(rgb(PANEL))
        .stroke(Stroke::new(1.0_f32, rgb(BORDER)))
        .corner_radius(14.0)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 2.0).max(0.0));
            content(ui);
        });
}
fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(bold(text, 23.0));
}
fn empty(ui: &mut egui::Ui, title: &str, text: &str) {
    card(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(26.0);
            ui.label(bold(title, 17.0));
            ui.label(RichText::new(text).color(rgb(MUTED)));
            ui.add_space(26.0);
        });
    });
}
fn dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0, 14.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
}
fn profile_name(s: &Snapshot, agent: Agent) -> String {
    s.settings
        .get(agent.index())
        .map_or(agent.name(), |profile| profile.display_name(agent))
        .to_owned()
}
fn org_of(s: &Snapshot) -> Vec<crate::model::Seat> {
    let current = org::levels(&s.settings).iter().flatten().count();
    // Kadro oturumdan sonra değiştiyse eski şema yanıltıcı olur.
    if s.session.org.len() == current && !s.session.tasks.is_empty() {
        s.session.org.clone()
    } else {
        org::resolve(&s.settings, &[])
    }
}
fn chart(
    ui: &mut egui::Ui,
    s: &Snapshot,
    boss: Option<Agent>,
    depth: usize,
    selection: &mut Option<Selection>,
) {
    let org = org_of(s);
    branch(ui, s, &org, boss, depth, selection);
}
fn branch(
    ui: &mut egui::Ui,
    s: &Snapshot,
    org: &[crate::model::Seat],
    boss: Option<Agent>,
    depth: usize,
    selection: &mut Option<Selection>,
) {
    for seat in org.iter().filter(|seat| seat.reports_to == boss) {
        let status = s.session.status(seat.agent);
        ui.horizontal(|ui| {
            ui.add_space(depth as f32 * 30.0);
            portrait(ui, Some(seat.agent), s, 32.0);
            if ui
                .add(
                    egui::Button::new(
                        bold(profile_name(s, seat.agent), 14.0).color(ink_of(seat.agent)),
                    )
                    .frame(false),
                )
                .clicked()
            {
                *selection = Some(Selection::Agent(seat.agent));
            }
            let mut text = seat.title.clone();
            if !seat.department.is_empty() && !seat.title.contains(&seat.department) {
                text.push_str(&format!(" · {}", seat.department));
            }
            ui.label(text);
            ui.small(RichText::new(status.label()).color(status_color(status.group())));
            if let Some(model) = model_of(s, seat.agent) {
                model_tag(ui, &model, 0);
            }
        });
        branch(ui, s, org, Some(seat.agent), depth + 1, selection);
    }
}
fn section(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    card(ui, |ui| {
        ui.label(bold(title, 16.5));
        ui.add_space(4.0);
        content(ui);
    });
}
/// Sağlayıcı ve model seçimi. Liste kurulu istemciden gelir, elle yazmak da mümkündür.
pub fn model_picker(
    ui: &mut egui::Ui,
    s: &Snapshot,
    id: impl std::hash::Hash + Copy,
    choice: &mut Choice,
) {
    let key = ui.make_persistent_id((id, "model_filter"));
    let current = if choice.connector == Connector::Default {
        "Kademe sırası".to_owned()
    } else {
        choice.label()
    };
    egui::ComboBox::from_id_salt((id, "model"))
        .selected_text(current)
        .width(330.0)
        .height(420.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            ui.set_min_width(440.0);
            let mut filter = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
            ui.add(
                field(&mut filter)
                    .hint_text(hint("Model ara veya adını yaz"))
                    .desired_width(f32::INFINITY),
            );
            let needle = filter.trim().to_lowercase();
            let mut picked = None;
            for connector in Connector::ALL {
                let Some(probe) = s.probes.get(&connector).filter(|p| p.ready) else {
                    continue;
                };
                let mut rows = vec![(String::new(), "varsayılan model", "")];
                if connector == Connector::OpenCode {
                    rows = vec![
                        (
                            NVIDIA.into(),
                            "Nvidia · otomatik",
                            "o an açık olan modellerden seçer",
                        ),
                        (
                            FREE.into(),
                            "Ücretsiz · otomatik",
                            "o an ücretsiz olanlardan seçer",
                        ),
                        (
                            LOCAL.into(),
                            "Yerel · otomatik",
                            "bu bilgisayardaki en hafif Ollama modeli",
                        ),
                    ];
                }
                let mut models: Vec<_> = probe.models.iter().collect();
                if connector == Connector::OpenCode {
                    // Nvidia, ardından ücretsizler, en sonda ücretliler.
                    // Yanıt verdiği görülenler kendi grubunun başında durur.
                    models.sort_by_key(|m| {
                        let answers = m.pulse.map_or(1, |p| if p.alive { 0 } else { 2 });
                        (!m.id.starts_with("nvidia/"), !m.free, answers)
                    });
                }
                let notes: std::collections::HashMap<_, _> = models
                    .iter()
                    .map(|m| {
                        let answer = match m.pulse {
                            Some(p) if p.alive => {
                                format!(" · yanıt {:.1} sn", p.millis as f32 / 1000.0)
                            }
                            Some(_) => " · şu an yanıt vermiyor".to_owned(),
                            None => String::new(),
                        };
                        (m.id.clone(), format!("{}{answer}", m.note))
                    })
                    .collect();
                rows.extend(
                    models
                        .iter()
                        .map(|m| (m.id.clone(), m.id.as_str(), notes[&m.id].as_str())),
                );
                rows.retain(|(_, name, note)| {
                    needle.is_empty()
                        || format!("{} {name} {note}", connector.label())
                            .to_lowercase()
                            .contains(&needle)
                });
                if rows.is_empty() {
                    continue;
                }
                ui.add_space(6.0);
                ui.label(bold(connector.label(), 13.0).color(rgb(ACCENT)));
                for (model, name, note) in rows {
                    let on = choice.connector == connector && choice.model == model;
                    let mut text = egui::text::LayoutJob::default();
                    for (part, size, color) in [(name, 13.5, INK), (note, 11.5, MUTED)] {
                        text.append(
                            part,
                            if text.text.is_empty() { 0.0 } else { 9.0 },
                            egui::TextFormat::simple(egui::FontId::proportional(size), rgb(color)),
                        );
                    }
                    if ui.selectable_label(on, text).clicked() {
                        picked = Some(Choice::new(connector, &model));
                    }
                }
            }
            if needle.len() > 2 && choice.connector != Connector::Default {
                ui.separator();
                let text = format!(
                    "“{}” adını kullan ({})",
                    filter.trim(),
                    choice.connector.label()
                );
                if ui.button(text).clicked() {
                    picked = Some(Choice::new(choice.connector, filter.trim()));
                }
            }
            if let Some(new) = picked {
                *choice = new;
                filter.clear();
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(key, filter));
        });
}
fn test_button(
    ui: &mut egui::Ui,
    s: &Snapshot,
    choice: &Choice,
    idle: bool,
    tested: &mut Option<Choice>,
) {
    let saved_path = s.probes.get(&choice.connector).is_some_and(|p| p.ready);
    if ui
        .add_enabled(
            idle && saved_path,
            egui::Button::new(RichText::new("Sına").color(rgb(ACCENT))).frame(false),
        )
        .on_hover_text(
            "Proje içeriği içermeyen kısa bir istek gönderir. Bulut kotası kullanabilir.",
        )
        .clicked()
    {
        *tested = Some(choice.clone());
    }
    if let Some(result) = s.tests.get(&choice.label()) {
        ui.small(result);
    }
}
pub fn accent(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(bold(text, 14.0).color(Color32::WHITE))
            .fill(scene::rgb(0x3d68f7))
            .min_size(Vec2::new(92.0, 32.0))
            .corner_radius(10.0),
    )
    .clicked()
}
fn decision(ui: &mut egui::Ui, d: &Decision) {
    ui.strong(format!(
        "{}  ·  Sürüm {}{}",
        d.id,
        d.revision,
        if d.pinned { "  ·  Sabit" } else { "" }
    ));
    ui.label(bold(&d.choice, 16.0));
    ui.label(&d.reason);
    for (title, items) in [
        ("Kısıtlar", &d.constraints),
        ("Kabul ölçütleri", &d.acceptance),
        ("Açık sorular", &d.open_questions),
        ("Kapsam dışı", &d.out_of_scope),
    ] {
        if !items.is_empty() {
            ui.strong(title);
            for item in items {
                ui.label(format!("• {item}"));
            }
        }
    }
    if !d.revisit_if.is_empty() {
        ui.small(format!("Yeniden değerlendirme  {}", d.revisit_if));
    }
    if !d.evidence_refs.is_empty() {
        ui.small(format!("Kanıt  {}", d.evidence_refs.join(", ")));
    }
}
/// Uzun yolun sonu, dosya veya klasör adı görünsün diye.
fn ending(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_owned();
    }
    let end: String = text.chars().skip(count - limit).collect();
    format!("…{end}")
}
fn change(ui: &mut egui::Ui, path: &str, new: &str, before: &str, after: &str) {
    let title = [(path, rgb(INK)), (new, rgb(MUTED))];
    panes::fold(ui, ("change", path), &title, 14.0, |ui| {
        panes::diff(ui, ("diff", path), before, after);
    });
}
fn ago(millis: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64);
    let minutes = (now - millis).max(0) / 60_000;
    match minutes {
        0 => "az önce".into(),
        1..60 => format!("{minutes} dk önce"),
        60..1_440 => format!("{} saat önce", minutes / 60),
        _ => format!("{} gün önce", minutes / 1_440),
    }
}
/// Toplantıda söylenenler ve çıkan karar.
fn talked(
    ui: &mut egui::Ui,
    s: &Snapshot,
    talk: &[Opinion],
    agreed: Option<&Decision>,
    id: impl std::hash::Hash,
) {
    if let Some(decision) = agreed {
        let text = format!("Karar: {}", decision.choice);
        panes::prose(ui, (&id, "choice"), RichText::new(text).color(rgb(INK)), 8);
    }
    if talk.is_empty() {
        return;
    }
    let added = talk.iter().filter(|said| said.added).count();
    let title = format!("Toplantı · {} görüş, {added} ekleme", talk.len() - added);
    egui::CollapsingHeader::new(title)
        .id_salt(&id)
        .show(ui, |ui| {
            panes::paged(ui, (&id, "talk"), 18, false, |ui| {
                for said in talk {
                    let name = profile_name(s, said.agent);
                    let name = match said.to {
                        Some(other) => format!("{name} → {}", profile_name(s, other)),
                        None => name,
                    };
                    ui.label(RichText::new(name).strong().color(ink_of(said.agent)));
                    ui.add(egui::Label::new(&said.text).wrap());
                }
                if let Some(decision) = agreed {
                    ui.label(
                        RichText::new(format!("Neden: {}", decision.reason)).color(rgb(MUTED)),
                    );
                }
            })
        });
}
fn messages(ui: &mut egui::Ui, session: &Session, s: &Snapshot) {
    for message in &session.messages {
        panes::held(ui, |ui| said(ui, s, session, message, f64::INFINITY));
    }
}
/// Kişinin o an kullandığı, yoksa son yanıtını verdiği model.
fn model_of(s: &Snapshot, agent: Agent) -> Option<String> {
    s.live.get(&agent).cloned().or_else(|| {
        s.session
            .messages
            .iter()
            .rev()
            .find(|m| m.agent == Some(agent) && !m.model.is_empty())
            .map(|m| m.model.clone())
    })
}
pub fn model_tag(ui: &mut egui::Ui, label: &str, milliseconds: u64) {
    let (name, color) = brand(label);
    let text = if milliseconds == 0 {
        name
    } else {
        format!("{name}  ·  {:.1} sn", milliseconds as f64 / 1000.0)
    };
    let text = RichText::new(text).size(11.5).color(color);
    ui.add(
        egui::Button::new(text)
            .small()
            .fill(color.gamma_multiply(0.12))
            .stroke(Stroke::NONE)
            .corner_radius(8.0)
            .wrap_mode(egui::TextWrapMode::Truncate)
            .sense(egui::Sense::hover()),
    )
    .on_hover_text(label);
}
/// Tek konuşma satırı. Yeni gelen mesaj kayarak girer ve yazılarak belirir.
fn said(
    ui: &mut egui::Ui,
    s: &Snapshot,
    session: &Session,
    message: &crate::model::Message,
    age: f64,
) {
    let tone = match message.kind.as_str() {
        "Bağlayıcı hatası" => Some(BAD),
        "Sağlayıcı değişti" => Some(WARN),
        "Komut" | "Araç" => Some(0x3a4a78),
        _ => None,
    };
    let speaker = message
        .agent
        .map_or_else(|| "Sen".to_owned(), |agent| profile_name(s, agent));
    let enter = (age / 0.35).clamp(0.0, 1.0) as f32;
    ui.scope(|ui| {
        ui.set_opacity(0.15 + enter * 0.85);
        ui.add_space((1.0 - enter) * 14.0);
        if let Some(color) = tone {
            Frame::new()
                .fill(rgb(color).gamma_multiply(0.09))
                .corner_radius(10.0)
                .inner_margin(Margin::symmetric(11, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let text = format!("{speaker} · {}: {}", message.kind, message.text);
                    let text = RichText::new(text).size(12.5).color(rgb(color));
                    panes::prose(ui, ("event", session.id, &message.id), text, 8);
                });
            ui.add_space(8.0);
            return;
        }
        ui.horizontal_top(|ui| {
            portrait(ui, message.agent, s, 40.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                let ink = message.agent.map_or(rgb(0x8a5f00), ink_of);
                let title = message
                    .agent
                    .and_then(|agent| session.seat(agent))
                    .map_or("", |seat| seat.title.as_str());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(bold(speaker, 14.5).color(ink));
                    ui.small(RichText::new(title).color(rgb(MUTED)));
                    ui.small(RichText::new(&message.kind).color(rgb(ACCENT)));
                });
                let tint = message.agent.map_or(rgb(0xe0a526), identity);
                Frame::new()
                    .fill(soft(tint))
                    .corner_radius(egui::CornerRadius {
                        nw: 3,
                        ne: 13,
                        sw: 13,
                        se: 13,
                    })
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let total = message.text.chars().count();
                        let typed = if age.is_finite() {
                            // Uzun metin de birkaç saniyede tamamlanır.
                            (age * (total as f64 / 3.5).max(140.0)) as usize
                        } else {
                            total
                        };
                        let mut text: String = message.text.chars().take(typed.max(1)).collect();
                        if typed < total {
                            text.push('…');
                        }
                        let text = RichText::new(text).color(rgb(INK));
                        panes::prose(ui, ("said", session.id, &message.id), text, 14);
                    });
                if !message.model.is_empty() {
                    model_tag(ui, &message.model, message.milliseconds);
                }
            });
        });
        ui.add_space(10.0);
    });
}
/// O an çalışan kişi: hangi modelle, kaç saniyedir ve ne yazıyor.
fn typing(
    ui: &mut egui::Ui,
    s: &Snapshot,
    agent: Agent,
    model: &str,
    talk: Option<&Talk>,
    reduced: bool,
) {
    let time = if reduced {
        0.0
    } else {
        ui.input(|i| i.time) as f32
    };
    ui.horizontal_top(|ui| {
        portrait(ui, Some(agent), s, 40.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(bold(profile_name(s, agent), 14.5).color(ink_of(agent)));
                let status = s.session.status(agent);
                ui.small(RichText::new(status.label()).color(status_color(status.group())));
                if let Some(talk) = talk {
                    let seconds = talk.since.elapsed().as_secs();
                    ui.small(
                        RichText::new(format!("{}:{:02}", seconds / 60, seconds % 60))
                            .color(rgb(MUTED)),
                    );
                }
            });
            Frame::new()
                .fill(rgb(PANEL))
                .stroke(Stroke::new(1.5_f32, identity(agent).gamma_multiply(0.75)))
                .corner_radius(egui::CornerRadius {
                    nw: 3,
                    ne: 13,
                    sw: 13,
                    se: 13,
                })
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let text = talk.map_or("", |t| t.text.as_str()).trim();
                    if text.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            let (rect, _) = ui
                                .allocate_exact_size(egui::vec2(30.0, 18.0), egui::Sense::hover());
                            for n in 0..3 {
                                let hop = (time * 5.0 - n as f32 * 0.7).sin().max(0.0) * 5.0;
                                ui.painter().circle_filled(
                                    rect.left_center()
                                        + egui::vec2(4.0 + n as f32 * 10.0, 3.0 - hop),
                                    3.2,
                                    identity(agent),
                                );
                            }
                        });
                        let phase = talk.map_or("", |t| t.phase.as_str());
                        let phase = if phase.is_empty() {
                            "Düşünüyor"
                        } else {
                            phase
                        };
                        let phase = RichText::new(phase).color(rgb(MUTED));
                        panes::prose(ui, ("phase", agent), phase, 4);
                    } else {
                        let mut shown = text.to_owned();
                        if (time * 2.2).fract() < 0.6 {
                            shown.push('|');
                        }
                        let shown = RichText::new(shown).color(rgb(INK));
                        panes::live(ui, ("typing", agent), shown, 12);
                    }
                });
            model_tag(ui, model, 0);
        });
    });
    ui.add_space(10.0);
}
/// Kişinin renginde yuvarlak portre. Çalışırken çevresinde halka döner.
pub fn portrait(ui: &mut egui::Ui, agent: Option<Agent>, s: &Snapshot, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let painter = ui.painter_at(rect.expand(2.0));
    let tint = agent.map_or(rgb(0xe0a526), identity);
    let center = rect.center();
    painter.circle_filled(center, size * 0.5, mix(tint, Color32::WHITE, 0.66));
    let round = ui.painter_at(egui::Rect::from_center_size(
        center,
        Vec2::splat(size * 0.94),
    ));
    scene::figure(
        &round,
        rect.center_bottom() + egui::vec2(0.0, size * 0.8),
        size * 0.0205,
        agent.map_or(s.company.avatar, scene::look),
        scene::Pose::default(),
    );
    // Gövdenin daire dışında kalan köşeleri panel rengiyle kapanır.
    let rim = Stroke::new(size * 0.22, rgb(PANEL));
    ui.painter_at(rect).circle_stroke(center, size * 0.61, rim);
    painter.circle_stroke(center, size * 0.5 - 1.2, Stroke::new(2.4_f32, tint));
    if agent.is_some_and(|agent| s.live.contains_key(&agent)) {
        let turn = ui.input(|i| i.time) as f32 * 3.4;
        let arc: Vec<_> = (0..=12)
            .map(|i| {
                let angle = turn + i as f32 * 0.13;
                center + egui::vec2(angle.cos(), angle.sin()) * (size * 0.5 - 1.2)
            })
            .collect();
        painter.add(egui::Shape::line(arc, Stroke::new(3.0_f32, Color32::WHITE)));
    }
}
