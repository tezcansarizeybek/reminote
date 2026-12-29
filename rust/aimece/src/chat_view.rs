//! Tek ajanlı sohbetin ekranı: solda sohbetler, ortada konuşma, altta mesaj kutusu ve model sırası.
use crate::{
    chat::{Change, Entry, Who},
    hands,
    model::{Choice, Connector},
    office::{Action, Snapshot},
    panes,
    providers::{Allowance, Model, allowances, relevant},
    run::Running,
    ui::{
        ACCENT, BAD, BASE, BORDER, FIELD, GOOD, INK, MUTED, PANEL, WARN, accent, bold, hint,
        model_tag, quiet, rgb, surface,
    },
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea,
    Stroke, TextEdit, TextFormat, text::LayoutJob,
};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{Arc, PoisonError},
};

#[derive(Default)]
pub struct ChatView {
    text: String,
    /// Gönderilemeyen mesaj kutuya bir kez geri konur.
    returned: Option<String>,
    /// Komut listesinde seçili satır.
    picked: usize,
    /// Mesaja eklenen dosyaların uygulama klasöründeki adları.
    files: Vec<String>,
    /// Açık dosya seçme penceresi.
    choosing: Option<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
    trouble: String,
    /// `V` tuşuna basıldığı görüldü mü? Görülmeden bırakılırsa yapıştırma kısayoludur.
    letter: bool,
}

impl ChatView {
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        s: &Snapshot,
        permission: impl FnOnce(&mut egui::Ui),
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        if !s.chatting && s.queued.is_some() && s.queued != self.returned {
            if self.text.trim().is_empty() {
                self.text = s.queued.clone().unwrap_or_default();
            }
            if self.files.is_empty() && !s.attached.is_empty() {
                self.files.clone_from(&s.attached);
                actions.push(Action::TakeBack);
            }
            self.returned.clone_from(&s.queued);
        } else if s.queued.is_none() {
            self.returned = None;
        }
        if s.chatting {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        if ctx.screen_rect().width() > 900.0 {
            egui::SidePanel::left("chats")
                .resizable(false)
                .exact_width(228.0)
                .frame(surface(PANEL, 12, 14))
                .show(ctx, |ui| list(ui, s, &mut actions));
        }
        egui::CentralPanel::default()
            .frame(surface(BASE, 0, 0))
            .show(ctx, |ui| {
                egui::TopBottomPanel::bottom("chat_composer")
                    .frame(surface(BASE, 18, 14))
                    .show_separator_line(false)
                    .show_inside(ui, |ui| {
                        column(ui, |ui| {
                            permission(ui);
                            self.composer(ui, s, &mut actions);
                        });
                    });
                egui::CentralPanel::default()
                    .frame(surface(BASE, 18, 0))
                    .show_inside(ui, |ui| {
                        ScrollArea::vertical()
                            .id_salt(("chat", s.chat.id))
                            .auto_shrink(false)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.add_space(18.0);
                                column(ui, |ui| conversation(ui, s, &mut actions));
                                ui.add_space(12.0);
                            });
                    });
            });
        actions
    }
    /// Önerilen metni kutuya yazar ve imleci sona alır.
    fn fill(&mut self, ctx: &egui::Context, text: String) {
        self.text = text;
        self.picked = 0;
        let id = egui::Id::new("chat_text");
        let end = egui::text::CCursor::new(self.text.chars().count());
        let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(end)));
        state.store(ctx, id);
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
    fn choose(&mut self, ctx: &egui::Context) {
        let (send, receive) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let pick = move || {
            let files = rfd::FileDialog::new()
                .set_title("Mesaja eklenecek dosyalar")
                .pick_files();
            let _ = send.send(files.unwrap_or_default());
            ctx.request_repaint();
        };
        // Mac pencereyi yalnızca ana iş parçacığında açar.
        if cfg!(target_os = "macos") {
            pick();
        } else {
            std::thread::spawn(pick);
        }
        self.choosing = Some(receive);
    }
    /// Seçilen, sürüklenen ve yapıştırılan dosyaları toplar.
    fn gather(&mut self, ctx: &egui::Context) {
        let mut paths: Vec<PathBuf> = ctx.input(|i| {
            let dropped = i.raw.dropped_files.iter();
            dropped.filter_map(|file| file.path.clone()).collect()
        });
        if let Some(receive) = &self.choosing {
            match receive.try_recv() {
                Ok(files) => {
                    paths.extend(files);
                    self.choosing = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.choosing = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let folder = hands::attachments();
        let mut add = |name: &str, data: &[u8]| {
            let saved = match &folder {
                Ok(folder) => hands::attach(folder, name, data).map_err(|e| e.to_string()),
                Err(error) => Err(error.to_string()),
            };
            match saved {
                Ok(name) => {
                    self.trouble.clear();
                    self.files.push(name);
                }
                Err(error) => self.trouble = error,
            }
        };
        for path in paths {
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into());
            match std::fs::read(&path) {
                Ok(data) => add(&name, &data),
                Err(_) if path.is_dir() => add("", &[]),
                Err(error) => add(&format!("{name}: {error}"), &[]),
            }
        }
        // Panoda yalnızca görsel varsa pencere kitaplığı yapıştırmayı bildirmez,
        // geriye basılmadan bırakılmış bir V tuşu kalır.
        let (mut pasted, mut typed) = (false, false);
        ctx.input(|i| {
            for event in &i.events {
                match event {
                    egui::Event::Key {
                        key: egui::Key::V,
                        pressed,
                        ..
                    } => {
                        pasted |= !pressed && !self.letter;
                        self.letter = *pressed;
                    }
                    egui::Event::Paste(_) => typed = true,
                    _ => {}
                }
            }
        });
        if typed {
            self.letter = true;
        } else if pasted
            && ctx.memory(|m| m.has_focus(egui::Id::new("chat_text")))
            && let Some(data) = clipboard()
        {
            add("pano.png", &data);
        }
    }
    fn composer(&mut self, ui: &mut egui::Ui, s: &Snapshot, actions: &mut Vec<Action>) {
        if !s.chat_notice.is_empty() {
            let text = RichText::new(&s.chat_notice).color(rgb(WARN));
            panes::prose(ui, "chat_notice", text, 5);
        }
        for (at, text) in s.steer.texts().iter().enumerate() {
            ui.horizontal(|ui| {
                if quiet(ui, "×").on_hover_text("Geri çek").clicked()
                    && let Some(entry) = s.steer.drop_at(at)
                {
                    self.text = entry.text;
                    self.files = entry.files;
                }
                let text = format!("Araya giriyor: {}", text.replace('\n', " "));
                let text = RichText::new(text).size(12.5).color(rgb(ACCENT));
                ui.add(egui::Label::new(text).truncate());
            });
        }
        if s.chatting
            && let Some(next) = &s.queued
        {
            ui.horizontal(|ui| {
                if quiet(ui, "×").on_hover_text("Sıradan çıkar").clicked() {
                    actions.push(Action::DropQueued);
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Sırada: {next}"))
                            .size(12.5)
                            .color(rgb(MUTED)),
                    )
                    .truncate(),
                );
            });
        }
        services(ui, s, actions);
        let offers = offers(s, &self.text);
        self.picked = self.picked.min(offers.len().saturating_sub(1));
        let clicked = suggestions(ui, &offers, self.picked);
        Frame::new()
            .fill(rgb(PANEL))
            .stroke(Stroke::new(1.0_f32, rgb(BORDER)))
            .corner_radius(18.0)
            .inner_margin(Margin::symmetric(15, 11))
            .show(ui, |ui| {
                // Ok ve Tab tuşları liste açıkken metin kutusuna değil listeye gider.
                let mut take = None;
                if !offers.is_empty() {
                    let key = |key| {
                        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
                    };
                    if key(egui::Key::ArrowDown) {
                        self.picked = (self.picked + 1) % offers.len();
                    }
                    if key(egui::Key::ArrowUp) {
                        self.picked = (self.picked + offers.len() - 1) % offers.len();
                    }
                    let pick = &offers[self.picked.min(offers.len() - 1)];
                    let whole = self.text.trim() == pick.0.trim();
                    if key(egui::Key::Tab) || !whole && key(egui::Key::Enter) {
                        take = Some(pick.0.clone());
                    }
                }
                if let Some(text) = take.or(clicked) {
                    self.fill(ui.ctx(), text);
                }
                self.gather(ui.ctx());
                if !self.files.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        let mut gone = None;
                        for (at, name) in self.files.iter().enumerate() {
                            attachment(ui, name, 58.0);
                            if quiet(ui, "×").on_hover_text("Eki çıkar").clicked() {
                                gone = Some(at);
                            }
                        }
                        if let Some(at) = gone {
                            let name = self.files.remove(at);
                            if let Ok(folder) = hands::attachments() {
                                let _ = std::fs::remove_file(folder.join(name));
                            }
                        }
                    });
                    ui.add_space(5.0);
                }
                if !self.trouble.is_empty() {
                    ui.label(RichText::new(&self.trouble).size(12.5).color(rgb(WARN)));
                }
                let rows = self.text.lines().count().clamp(1, 9);
                let input = panes::typed(ui, "chat_box", 10, |ui| ui.add(
                    TextEdit::multiline(&mut self.text)
                        .id(egui::Id::new("chat_text"))
                        .hint_text(hint(if s.chatting {
                            "Enter süren işe ekler, Ctrl+Enter sıraya alır"
                        } else {
                            "Ne yapalım? Komutlar için / yaz"
                        }))
                        .font(FontId::proportional(15.5))
                        .desired_width(f32::INFINITY)
                        .desired_rows(rows)
                        .return_key(egui::KeyboardShortcut::new(
                            egui::Modifiers::SHIFT,
                            egui::Key::Enter,
                        ))
                        .frame(false),
                ));
                let pressed = |modifiers: fn(&egui::Modifiers) -> bool| {
                    input.has_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter) && modifiers(&i.modifiers))
                };
                let enter = pressed(egui::Modifiers::is_none);
                let later = pressed(|m| m.command && !m.shift && !m.alt);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let mut full = s.company.full_access;
                    if ui
                        .checkbox(&mut full, "Tam erişim")
                        .on_hover_text("Açıkken dosya, komut ve araçlar için izin sorulmaz. Ajan bilgisayarında ve internette senin yetkinle çalışır.")
                        .changed()
                    {
                        actions.push(Action::FullAccess(full));
                    }
                    if self.choosing.is_none()
                        && quiet(ui, "+ Dosya veya görsel")
                            .on_hover_text("Dosyayı pencereye sürükleyebilir, ekran görüntüsünü Ctrl+V ile yapıştırabilirsin.")
                            .clicked()
                    {
                        self.choose(ui.ctx());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ready = !self.text.trim().is_empty() || !self.files.is_empty();
                        let label = if s.chatting { "Araya gir" } else { "Gönder" };
                        let send = accent(ui, label, ready);
                        let queue = s.chatting
                            && ui
                                .add_enabled(ready, egui::Button::new("Sıraya al"))
                                .on_hover_text("Bu yanıt bitince gönderilir (Ctrl+Enter)")
                                .clicked();
                        if ready && (send || enter || later || queue) {
                            let files = std::mem::take(&mut self.files);
                            let text = std::mem::take(&mut self.text);
                            self.trouble.clear();
                            if s.chatting && !later && !queue {
                                actions.push(Action::Steer(text, files));
                            } else {
                                if !files.is_empty() {
                                    actions.push(Action::Attach(files));
                                }
                                actions.push(Action::Say(text));
                            }
                            input.request_focus();
                        }
                        if s.chatting && ui.button("Durdur").clicked() {
                            actions.push(Action::StopChat);
                        }
                    });
                });
            });
        ui.add_space(4.0);
        order(ui, s, actions);
    }
}

/// Panodaki görsel, PNG olarak.
fn clipboard() -> Option<Vec<u8>> {
    let picture = arboard::Clipboard::new().ok()?.get_image().ok()?;
    let (width, height) = (picture.width as u32, picture.height as u32);
    let picture = image::RgbaImage::from_raw(width, height, picture.bytes.into_owned())?;
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}
/// Ek dosyanın küçük görüntüsü veya adı.
fn attachment(ui: &mut egui::Ui, name: &str, height: f32) {
    if let Some(texture) = thumbnail(ui.ctx(), name) {
        let size = texture.size_vec2();
        let scale = (height / size.y).min(height * 2.6 / size.x);
        ui.add(egui::Image::new((texture.id(), size * scale)).corner_radius(8.0))
            .on_hover_ui(|ui| {
                let scale = (620.0 / size.x).min(460.0 / size.y).min(1.0);
                ui.label(hands::plain_name(name));
                ui.image((texture.id(), size * scale));
            });
        return;
    }
    Frame::new()
        .fill(rgb(FIELD))
        .corner_radius(8.0)
        .inner_margin(Margin::symmetric(9, 5))
        .show(ui, |ui| {
            let text = RichText::new(hands::plain_name(name)).size(12.5);
            ui.add(egui::Label::new(text.color(rgb(INK))).truncate());
        });
}
/// Görsel bir kez açılır ve bellekte kalır. Bu cihazda olmayan dosyada boştur.
fn thumbnail(ctx: &egui::Context, name: &str) -> Option<egui::TextureHandle> {
    if !hands::is_picture(name) {
        return None;
    }
    let key = egui::Id::new(("thumbnail", name));
    if let Some(known) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(key)) {
        return known;
    }
    let load = || {
        let data = std::fs::read(hands::attachments().ok()?.join(name)).ok()?;
        let picture = image::load_from_memory(&data)
            .ok()?
            .thumbnail(1_000, 1_000)
            .to_rgba8();
        let size = [picture.width() as usize, picture.height() as usize];
        let picture = egui::ColorImage::from_rgba_unmultiplied(size, &picture);
        Some(ctx.load_texture(name, picture, egui::TextureOptions::LINEAR))
    };
    let made = load();
    ctx.data_mut(|d| d.insert_temp(key, made.clone()));
    made
}
/// Arka planda süren işler ve durdurma düğmeleri.
fn services(ui: &mut egui::Ui, s: &Snapshot, actions: &mut Vec<Action>) {
    let list = s.services.active();
    if list.is_empty() {
        return;
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs(1));
    for (id, command, since) in list {
        ui.horizontal(|ui| {
            ui.label(RichText::new("•").color(rgb(GOOD)));
            if quiet(ui, "Durdur").clicked() {
                actions.push(Action::StopService(id));
            }
            let seconds = since.elapsed().as_secs();
            let text = format!(
                "Arka planda {}:{:02}  {command}",
                seconds / 60,
                seconds % 60
            );
            let text = RichText::new(text).size(12.5).color(rgb(MUTED));
            ui.add(egui::Label::new(text).truncate());
        });
    }
    ui.add_space(4.0);
}

/// Yazılana uyan komutlar veya komutun seçenekleri: kutuya yazılacak metin, görünen ad ve açıklama.
fn offers(s: &Snapshot, text: &str) -> Vec<(String, String, String)> {
    let Some(rest) = text.strip_prefix('/').filter(|rest| !rest.contains('\n')) else {
        return Vec::new();
    };
    let Some((name, typed)) = rest.split_once(' ') else {
        let wanted = rest.to_lowercase();
        let mut list: Vec<_> = s
            .commands
            .iter()
            .filter(|command| command.name.contains(&wanted))
            .collect();
        list.sort_by_key(|command| !command.name.starts_with(&wanted));
        return list
            .into_iter()
            .map(|command| {
                let more = if command.hint.is_empty() { "" } else { " " };
                let about = if command.source.is_empty() {
                    command.about.clone()
                } else {
                    format!("{} · {}", command.source, command.about)
                };
                (
                    format!("/{}{more}", command.name),
                    format!("/{} {}", command.name, command.hint),
                    about,
                )
            })
            .collect();
    };
    let typed = typed.trim().to_lowercase();
    match name {
        "model" => {
            let slots = s.company.chat.iter();
            let models = slots.flat_map(|choice| {
                offered(s, choice)
                    .into_iter()
                    .map(move |model| (choice.slot(), model))
            });
            models
                .filter(|(slot, model)| {
                    let all = format!("{slot} {} {}", model.id, model.title).to_lowercase();
                    all.contains(&typed)
                })
                .take(60)
                .map(|(slot, model)| {
                    (
                        format!("/model {}", model.id),
                        title(&model).to_owned(),
                        slot.to_owned(),
                    )
                })
                .collect()
        }
        "effort" => {
            let first = s.chat.pinned.as_ref().or(s.company.chat.first());
            let Some(first) = first else {
                return Vec::new();
            };
            let known = levels(&offered(s, first), first);
            std::iter::once(String::new())
                .chain(known)
                .map(|level| level_name(&level).to_owned())
                .filter(|level| level.to_lowercase().contains(&typed))
                .map(|level| {
                    (
                        format!("/effort {}", level.to_lowercase()),
                        level,
                        first.slot().to_owned(),
                    )
                })
                .collect()
        }
        _ => Vec::new(),
    }
}
fn suggestions(
    ui: &mut egui::Ui,
    offers: &[(String, String, String)],
    picked: usize,
) -> Option<String> {
    if offers.is_empty() {
        return None;
    }
    let mut clicked = None;
    Frame::new()
        .fill(rgb(PANEL))
        .stroke(Stroke::new(1.0_f32, rgb(BORDER)))
        .corner_radius(14.0)
        .inner_margin(Margin::symmetric(8, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt("offers")
                .max_height(260.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (i, (text, name, about)) in offers.iter().enumerate() {
                        let mut line = LayoutJob::default();
                        line.append(
                            name.trim(),
                            0.0,
                            TextFormat::simple(FontId::proportional(14.0), rgb(INK)),
                        );
                        line.append(
                            about,
                            14.0,
                            TextFormat::simple(FontId::proportional(12.5), rgb(MUTED)),
                        );
                        let width = ui.available_width() - 30.0;
                        line.wrap = egui::text::TextWrapping::truncate_at_width(width);
                        let line = ui.fonts(|f| f.layout_job(line));
                        let row = ui.selectable_label(i == picked, line);
                        if i == picked
                            && ui.input(|i| {
                                i.key_down(egui::Key::ArrowDown) || i.key_down(egui::Key::ArrowUp)
                            })
                        {
                            row.scroll_to_me(None);
                        }
                        if row.clicked() {
                            clicked = Some(text.clone());
                        }
                    }
                });
        });
    ui.add_space(4.0);
    clicked
}

/// Satırlar geniş ekranda okunabilir uzunlukta kalır.
fn column(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width().min(840.0);
    let side = (ui.available_width() - width) * 0.5;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.x = 9.0;
            ui.set_width(width);
            content(ui);
        });
    });
}

fn list(ui: &mut egui::Ui, s: &Snapshot, actions: &mut Vec<Action>) {
    let button = egui::Button::new(bold("+ Yeni sohbet", 14.0))
        .min_size(egui::vec2(ui.available_width(), 36.0))
        .corner_radius(11.0);
    if ui.add_enabled(!s.chatting, button).clicked() {
        actions.push(Action::NewChat);
    }
    ui.add_space(8.0);
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let stars = s.chats.iter().filter(|(.., star)| *star).count();
        for (at, (id, title, star)) in s.chats.iter().enumerate() {
            if stars > 0 && (at == 0 || at == stars) {
                let text = if at == 0 {
                    "Sabitlenenler"
                } else {
                    "Sohbetler"
                };
                ui.add_space(4.0);
                ui.label(RichText::new(text).size(11.5).color(rgb(MUTED)));
            }
            let on = *id == s.chat.id;
            let width = ui.available_width();
            let row = Frame::new()
                .fill(if on { rgb(FIELD) } else { Color32::TRANSPARENT })
                .corner_radius(9.0)
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_width(width - 20.0);
                    let color = rgb(if on { INK } else { 0x55617f });
                    let text = RichText::new(title).size(13.5).color(color);
                    ui.add(egui::Label::new(text).truncate().selectable(false));
                })
                .response
                .interact(egui::Sense::click());
            if row.clicked() && !on && !s.chatting {
                actions.push(Action::OpenChat(*id));
            }
            row.context_menu(|ui| {
                let label = if *star {
                    "Sabitlemeyi kaldır"
                } else {
                    "Sabitle"
                };
                if ui.button(label).clicked() {
                    actions.push(Action::StarChat(*id));
                    ui.close();
                }
                if ui.button("Dallandır").clicked() {
                    actions.push(Action::Branch(*id, None, String::new()));
                    ui.close();
                }
                if ui.button("Sohbeti sil").clicked() {
                    actions.push(Action::DeleteChat(*id));
                    ui.close();
                }
            });
        }
        if !s.chats.is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new("Sabitlemek, dallandırmak veya silmek için sağ tıkla")
                    .size(11.5)
                    .color(rgb(MUTED)),
            );
        }
    });
}

/// Bu sağlayıcıda seçilebilen modeller, istemciden gelen canlı listeyle.
fn offered(s: &Snapshot, choice: &Choice) -> Vec<Model> {
    let slot = choice.slot();
    let models = s
        .probes
        .get(&choice.connector)
        .into_iter()
        .flat_map(|p| &p.models);
    let mut list: Vec<Model> = models
        .filter(|model| Choice::new(choice.connector, &model.id).slot() == slot)
        .filter(|model| slot != "Nvidia" || model.capable)
        .cloned()
        .collect();
    if choice.connector == Connector::OpenCode {
        list.sort_by_key(|model| model.pulse.is_some_and(|pulse| !pulse.alive));
    }
    list
}
/// Bütün hazır sağlayıcıların modelleri. Seçilen model döner, içteki boş değer kendi sırasına dönmektir.
pub fn model_menu(
    ui: &mut egui::Ui,
    s: &Snapshot,
    label: impl Into<egui::WidgetText>,
    now: Option<&Choice>,
    usual: Option<&str>,
) -> Option<Option<Choice>> {
    let mut picked = None;
    ui.menu_button(label, |ui| {
        ui.set_max_width(300.0);
        if let Some(usual) = usual
            && ui.selectable_label(now.is_none(), usual).clicked()
        {
            picked = Some(None);
            ui.close();
        }
        for choice in &s.company.chat {
            if !s.probes.get(&choice.connector).is_some_and(|p| p.ready) {
                continue;
            }
            ui.menu_button(choice.slot(), |ui| {
                ui.set_max_width(320.0);
                ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    let auto = choice.automatic();
                    if ui
                        .selectable_label(now == Some(&auto), "Otomatik")
                        .clicked()
                    {
                        picked = Some(Some(auto));
                        ui.close();
                    }
                    for model in offered(s, choice) {
                        let one = Choice::new(choice.connector, &model.id);
                        let text = RichText::new(title(&model)).size(13.5);
                        if ui.selectable_label(now == Some(&one), text).clicked() {
                            picked = Some(Some(one));
                            ui.close();
                        }
                    }
                });
            });
        }
    });
    picked
}
fn working_slot(s: &Snapshot, live: &str, slot: &str) -> bool {
    s.chatting && slot == "Antigravity" && live.starts_with("Antigravity")
}
/// Kalan hak: ad, çubuk ve yenilenmesine kalan süre.
pub fn allowance(ui: &mut egui::Ui, item: &Allowance) {
    let color = if item.left <= 10 {
        BAD
    } else if item.left <= 30 {
        WARN
    } else {
        GOOD
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(&item.name).size(12.5));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let left = match item.count {
                Some((left, limit)) => format!("{left} / {limit} kaldı"),
                None => format!("%{} kaldı", item.left),
            };
            ui.add_space(4.0);
            ui.label(RichText::new(left).size(12.5).color(rgb(color)));
        });
    });
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 5.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 3.0, rgb(FIELD));
    let mut full = rect;
    full.set_width(rect.width() * f32::from(item.left) / 100.0);
    ui.painter().rect_filled(full, 3.0, rgb(color));
    if let Some(at) = item.resets {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        ui.small(
            RichText::new(format!("{} sonra yenilenir", span(at.saturating_sub(now))))
                .color(rgb(MUTED)),
        );
    }
}
fn span(seconds: u64) -> String {
    match (seconds / 86_400, seconds / 3_600 % 24, seconds / 60 % 60) {
        (0, 0, 0) => format!("{seconds} sn"),
        (0, 0, minutes) => format!("{minutes} dk"),
        (0, hours, minutes) => format!("{hours} sa {minutes} dk"),
        (days, hours, _) => format!("{days} gün {hours} sa"),
    }
}
fn title(model: &Model) -> &str {
    if model.title.is_empty() {
        model.id.rsplit('/').next().unwrap_or(&model.id)
    } else {
        &model.title
    }
}
/// Seçili modelin düşünme seviyeleri. Otomatik seçimde o an kullanılacak modellerin ortak listesi gösterilir.
fn levels(models: &[Model], choice: &Choice) -> Vec<String> {
    if let Some(model) = models.iter().find(|model| model.id == choice.model) {
        return model.efforts.clone();
    }
    let alive = models.iter().filter(|m| m.pulse.is_none_or(|p| p.alive));
    let mut all: Vec<String> = Vec::new();
    for level in alive.flat_map(|model| &model.efforts) {
        if !all.contains(level) {
            all.push(level.clone());
        }
    }
    let order = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
    all.sort_by_key(|level| order.iter().position(|known| known == level));
    all
}
fn level_name(level: &str) -> &str {
    match level {
        "" => "Otomatik",
        "none" => "Kapalı",
        "minimal" => "En az",
        "low" => "Düşük",
        "medium" => "Orta",
        "high" => "Yüksek",
        "xhigh" => "Çok yüksek",
        "max" => "En yüksek",
        other => other,
    }
}

/// Sıradaki sağlayıcılar. Tıklanınca modeli, düşünme seviyesi ve önceliği seçilir.
fn order(ui: &mut egui::Ui, s: &Snapshot, actions: &mut Vec<Action>) {
    let live = s
        .chat_live
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .model
        .clone();
    let all = allowances();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (i, choice) in s.company.chat.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("›").color(rgb(MUTED)));
            }
            let slot = choice.slot();
            let group = |label: &str| match slot {
                "Nvidia" => label.contains("nvidia/"),
                "Ücretsiz" => label.contains("opencode/"),
                "Yerel" => label.contains("ollama/"),
                _ => label.starts_with(choice.connector.label()),
            };
            let models = offered(s, choice);
            let chosen = models.iter().find(|model| model.id == choice.model);
            let mut name = slot.to_owned();
            if let Some(model) = chosen {
                name.push_str(&format!(" · {}", title(model)));
            }
            if let Some(effort) = s.company.thinking.get(slot) {
                name.push_str(&format!(" · {}", level_name(effort)));
            }
            let mut used = choice.clone();
            if working_slot(s, &live, slot) {
                used.model = live.rsplit(" · ").next().unwrap_or("").to_owned();
            }
            let limits = relevant(&all, &used);
            // En çok daralan hak görünür, ayrıntısı menüdedir.
            let tight = limits.iter().min_by_key(|item| item.left);
            let ready = s
                .probes
                .get(&choice.connector)
                .is_some_and(crate::providers::Probe::usable);
            let resting = s.resting.iter().find(|(label, ..)| group(label));
            let (color, about) = match resting {
                _ if !ready && s.probing => (MUTED, "Denetleniyor".to_owned()),
                _ if !ready => (
                    MUTED,
                    "Bağlı değil. Ayarlardan giriş yapabilirsin".to_owned(),
                ),
                Some((label, reason, seconds)) => {
                    (WARN, format!("{label}\n{reason}\n{seconds} sn dinleniyor"))
                }
                None => (GOOD, "Hazır".to_owned()),
            };
            let pinned = s.chat.pinned.as_ref() == Some(choice);
            let working = s.chatting && group(&live);
            let mut text = LayoutJob::default();
            text.append(
                "● ",
                0.0,
                TextFormat::simple(FontId::proportional(11.0), rgb(color)),
            );
            text.append(
                &name,
                0.0,
                TextFormat::simple(
                    FontId::proportional(12.5),
                    rgb(if working || pinned { INK } else { MUTED }),
                ),
            );
            if let Some(item) = tight {
                let left = match item.count {
                    Some((left, limit)) => format!("{left}/{limit}"),
                    None => format!("%{}", item.left),
                };
                let color = if item.left <= 10 {
                    BAD
                } else if item.left <= 30 {
                    WARN
                } else {
                    MUTED
                };
                text.append(
                    &left,
                    6.0,
                    TextFormat::simple(FontId::proportional(11.5), rgb(color)),
                );
            }
            let button = egui::Button::new(text)
                .small()
                .fill(if working || pinned {
                    rgb(FIELD)
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(if pinned {
                    Stroke::new(1.0_f32, rgb(ACCENT))
                } else {
                    Stroke::NONE
                })
                .corner_radius(9.0);
            let answer = ui.add(button).on_hover_text(about);
            egui::Popup::menu(&answer)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_width(330.0);
                    let use_it = if s.chatting {
                        "Yanıtı bununla sürdür"
                    } else {
                        "Bu sohbette bunu kullan"
                    };
                    if !working && !pinned && accent(ui, use_it, ready) {
                        actions.push(Action::Pin(Some(choice.clone())));
                        ui.close();
                    }
                    let mut first = pinned;
                    if ui
                        .checkbox(&mut first, "Bu sohbette ilk bunu kullan")
                        .changed()
                    {
                        actions.push(Action::Pin(first.then(|| choice.clone())));
                    }
                    if limits.is_empty() {
                        ui.small("Bu sağlayıcı kalan limiti bildirmiyor.");
                    }
                    for item in &limits {
                        allowance(ui, item);
                    }
                    let levels = levels(&models, choice);
                    if !levels.is_empty() {
                        ui.add_space(4.0);
                        ui.label(bold("Düşünme seviyesi", 13.0));
                        let now = s.company.thinking.get(slot).cloned().unwrap_or_default();
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let auto = [String::new()];
                            for level in auto.iter().chain(&levels) {
                                if ui
                                    .selectable_label(now == *level, level_name(level))
                                    .clicked()
                                {
                                    actions.push(Action::Thinking(slot.to_owned(), level.clone()));
                                }
                            }
                        });
                    }
                    ui.add_space(4.0);
                    ui.label(bold("Model", 13.0));
                    let auto = choice.automatic();
                    ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if ui.selectable_label(*choice == auto, "Otomatik").clicked() {
                            actions.push(Action::ChatModel(i, auto.clone()));
                            actions.push(Action::Pin(Some(auto.clone())));
                        }
                        for model in &models {
                            let mut text = LayoutJob::default();
                            text.append(
                                title(model),
                                0.0,
                                TextFormat::simple(FontId::proportional(13.5), rgb(INK)),
                            );
                            let answers = match model.pulse {
                                Some(pulse) if !pulse.alive => "şu an yanıt vermiyor",
                                _ if model.title.is_empty() || model.note == model.title => "",
                                _ => &model.note,
                            };
                            text.append(
                                answers,
                                8.0,
                                TextFormat::simple(FontId::proportional(11.5), rgb(MUTED)),
                            );
                            text.wrap.max_width = 300.0;
                            text.wrap.max_rows = 1;
                            if ui
                                .selectable_label(model.id == choice.model, text)
                                .clicked()
                            {
                                let picked = Choice::new(choice.connector, &model.id);
                                actions.push(Action::ChatModel(i, picked.clone()));
                                actions.push(Action::Pin(Some(picked)));
                            }
                        }
                    });
                    if !choice.model.is_empty() && *choice != auto && chosen.is_none() && ready {
                        ui.label(
                            RichText::new(format!(
                                "{} artık listede yok, otomatik seçim kullanılıyor.",
                                choice.model
                            ))
                            .size(12.0)
                            .color(rgb(WARN)),
                        );
                    }
                });
        }
    });
}

fn conversation(ui: &mut egui::Ui, s: &Snapshot, actions: &mut Vec<Action>) {
    let entries = &s.chat.entries;
    if entries.is_empty() && !s.chatting {
        ui.add_space((ui.ctx().screen_rect().height() * 0.2).min(190.0));
        ui.vertical_centered(|ui| {
            ui.label(bold("Ne yapalım?", 27.0));
            let project = s.projects.iter().find(|p| p.id == s.active);
            let place = match project.filter(|p| !p.folder.is_empty()) {
                Some(project) => format!("{} projesinde çalışıyorum. Kota dolarsa sıradaki modelle aynı yerden sürerim.", project.name),
                None => "Bu projenin klasörü yok, dosyalara tam yoluyla ulaşırım. Bir klasörde çalışmak için üstten klasörü olan bir proje seç.".to_owned(),
            };
            ui.label(RichText::new(place).color(rgb(MUTED)));
        });
        return;
    }
    if !s.chat.origin.is_empty() {
        let text = format!("“{}” sohbetinden dallandı", s.chat.origin);
        ui.label(RichText::new(text).size(12.5).color(rgb(MUTED)));
        ui.add_space(4.0);
    }
    // Uzun sohbette yalnızca son kısım çizilir.
    let key = ui.id().with(("whole_chat", s.chat.id));
    let whole = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let first = if whole {
        0
    } else {
        entries.len().saturating_sub(120)
    };
    if first > 0 && quiet(ui, &format!("Önceki {first} kaydı göster")).clicked() {
        ui.data_mut(|d| d.insert_temp(key, true));
    }
    let mut at = first;
    while at < entries.len() {
        at = panes::held(ui, |ui| part(ui, s, at, actions));
    }
    if s.chatting {
        panes::held(ui, |ui| answering(ui, s, actions));
    }
}

/// Konuşmanın bir kaydını çizer ve sıradakinin yerini döndürür.
fn part(ui: &mut egui::Ui, s: &Snapshot, at: usize, actions: &mut Vec<Action>) -> usize {
    let entries = &s.chat.entries;
    let entry = &entries[at];
    if entry.who == Who::Tool {
        let end = entries[at..]
            .iter()
            .position(|entry| entry.who != Who::Tool)
            .map_or(entries.len(), |n| at + n);
        tools(
            ui,
            s.chat.id,
            at,
            &entries[at..end],
            end < entries.len() || !s.chatting,
        );
        return end;
    }
    match entry.who {
        Who::Owner => {
            ui.add_space(8.0);
            // Balon yazı kadar geniş olur, uzun mesaj kendi içinde kayar.
            let most = ui.available_width() * 0.8 - 30.0;
            let font = FontId::proportional(15.0);
            let galley = ui.fonts(|f| f.layout(entry.text.clone(), font, rgb(INK), most));
            let fits = galley.rows.len() <= 16;
            let mut width = galley.size().x.min(most) + if fits { 1.0 } else { 14.0 };
            if !entry.files.is_empty() {
                width = width.max(most.min(330.0));
            }
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                Frame::new()
                    .fill(rgb(0xd9e3ff))
                    .corner_radius(CornerRadius {
                        nw: 16,
                        ne: 4,
                        sw: 16,
                        se: 16,
                    })
                    .inner_margin(Margin::symmetric(15, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(width);
                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                            if !entry.files.is_empty() {
                                let (pictures, others): (Vec<_>, Vec<_>) =
                                    entry.files.iter().partition(|name| hands::is_picture(name));
                                for row in [pictures, others] {
                                    ui.horizontal_wrapped(|ui| {
                                        for name in row {
                                            attachment(ui, name, 120.0);
                                        }
                                    });
                                }
                            }
                            if entry.text.is_empty() {
                                return;
                            }
                            let text = RichText::new(&entry.text).size(15.0).color(rgb(INK));
                            if fits {
                                ui.add(egui::Label::new(text).wrap());
                            } else {
                                panes::prose(ui, ("said", s.chat.id, at), text, 16);
                            }
                        });
                    });
            });
            ui.add_space(8.0);
        }
        Who::Note => {
            let color = if entry.failed { BAD } else { WARN };
            let text = RichText::new(&entry.text).size(12.5).color(rgb(color));
            panes::prose(ui, ("note", s.chat.id, at), text, 8);
        }
        _ => {
            markdown(ui, &entry.text);
            ui.horizontal(|ui| {
                if !entry.model.is_empty() {
                    model_tag(ui, &entry.model, entry.milliseconds);
                }
                let small = RichText::new("Buradan dallandır").size(12.0).color(rgb(MUTED));
                if entry.who == Who::Agent
                    && ui
                        .add(egui::Button::new(small).frame(false))
                        .on_hover_text("Bu yanıta kadar olan konuşmayı yeni bir sohbette sürdürür. Bu sohbet değişmez.")
                        .clicked()
                {
                    actions.push(Action::Branch(s.chat.id, Some(at), String::new()));
                }
            });
        }
    }
    changes(ui, s, at, entry, actions);
    ui.add_space(4.0);
    at + 1
}

/// Sürmekte olan yanıt.
fn answering(ui: &mut egui::Ui, s: &Snapshot, actions: &mut Vec<Action>) {
    let live = s
        .chat_live
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if !live.text.trim().is_empty() {
        markdown(ui, &live.text);
    }
    ui.horizontal(|ui| {
        let time = ui.input(|i| i.time) as f32;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(30.0, 18.0), egui::Sense::hover());
        for n in 0..3 {
            let hop = (time * 5.0 - n as f32 * 0.7).sin().max(0.0) * 5.0;
            ui.painter().circle_filled(
                rect.left_center() + egui::vec2(4.0 + n as f32 * 10.0, 3.0 - hop),
                3.0,
                rgb(ACCENT),
            );
        }
        let phase = match live.phase.as_str() {
            "" if live.text.trim().is_empty() => "Düşünüyor",
            "" => "Yazıyor",
            phase => phase,
        };
        if let Some(since) = live.since {
            let seconds = since.elapsed().as_secs();
            ui.small(
                RichText::new(format!("{}:{:02}", seconds / 60, seconds % 60)).color(rgb(MUTED)),
            );
        }
        // Uzun komut kısalır, tamamı aşağıdaki kutuda ve üstüne gelince görünür.
        let phase = RichText::new(phase.replace('\n', " ")).color(rgb(MUTED));
        ui.add(egui::Label::new(phase).truncate());
    });
    for (id, now) in &live.running {
        running(ui, *id, now);
        if now.since.elapsed().as_secs() >= 2
            && quiet(ui, "Arka plana al")
                .on_hover_text("Komut sürer, ajan beklemeden işine devam eder.")
                .clicked()
        {
            s.services.leave(now.id);
        }
    }
    if !live.model.is_empty() {
        ui.horizontal(|ui| {
            model_tag(ui, &live.model, 0);
            let label = RichText::new("Modeli değiştir")
                .size(12.0)
                .color(rgb(MUTED));
            let now = s.chat.pinned.as_ref();
            if let Some(choice) = model_menu(ui, s, label, now, None) {
                actions.push(Action::Pin(choice));
            }
        });
    }
}

fn boxed(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(rgb(PANEL))
        .stroke(Stroke::new(1.0_f32, rgb(BORDER)))
        .corner_radius(14.0)
        .inner_margin(Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// Çalışan komut: ne kadar sürdüğü, en son ne zaman ses verdiği ve son satırları.
pub fn running(ui: &mut egui::Ui, id: u64, now: &Running) {
    boxed(ui, |ui| {
        let command = RichText::new(&now.command).monospace().size(12.5);
        panes::prose(ui, ("command", id), command.color(rgb(INK)), 4);
        let seconds = now.since.elapsed().as_secs();
        let silent = now.heard.unwrap_or(now.since).elapsed().as_secs();
        let news = match now.heard {
            None => "henüz çıktı yok".to_owned(),
            Some(_) if silent < 3 => "çıktı geliyor".to_owned(),
            Some(_) => format!("son çıktı {silent} sn önce"),
        };
        let text = format!("{}:{:02} sürüyor · {news}", seconds / 60, seconds % 60);
        let color = if silent >= 60 { WARN } else { MUTED };
        ui.label(RichText::new(text).size(12.5).color(rgb(color)));
        panes::code(ui, ("output", id), &now.lines.join("\n"), 9);
    });
}

/// Art arda çalışan araçlar tek başlıkta toplanır. Süren yanıtta adımlar açık durur.
fn tools(ui: &mut egui::Ui, chat: i64, at: usize, steps: &[Entry], finished: bool) {
    let row = |ui: &mut egui::Ui, n: usize, step: &Entry| {
        let (mark, color) = if step.failed {
            ("×  ", BAD)
        } else {
            ("•  ", GOOD)
        };
        let title = [(mark, rgb(color)), (step.text.as_str(), rgb(0x55617f))];
        let id = ("step", chat, at + n);
        panes::fold(ui, id, &title, 13.0, |ui| {
            panes::boxed(ui, |ui| {
                // Başlığa sığmayan komutun tamamı da burada okunur.
                if step.text.chars().count() > 70 {
                    let whole = RichText::new(&step.text).monospace().size(12.0);
                    panes::prose(ui, (id, "whole"), whole.color(rgb(INK)), 6);
                    ui.separator();
                }
                panes::code(ui, (id, "detail"), &step.detail, 18);
            });
        });
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if !finished || steps.len() < 4 {
            for (n, step) in steps.iter().enumerate() {
                row(ui, n, step);
            }
            return;
        }
        let failed = steps.iter().filter(|step| step.failed).count();
        let mut title = format!("{} adım", steps.len());
        if failed > 0 {
            title.push_str(&format!(" · {failed} başarısız"));
        }
        egui::CollapsingHeader::new(RichText::new(title).size(13.0).color(rgb(MUTED)))
            .id_salt(("steps", chat, at))
            .show(ui, |ui| {
                for (n, step) in steps.iter().enumerate() {
                    row(ui, n, step);
                }
            });
    });
}

fn changes(ui: &mut egui::Ui, s: &Snapshot, at: usize, entry: &Entry, actions: &mut Vec<Action>) {
    if entry.changes.is_empty() {
        return;
    }
    Frame::new()
        .fill(rgb(PANEL))
        .stroke(Stroke::new(1.0_f32, rgb(BORDER)))
        .corner_radius(12.0)
        .inner_margin(Margin::symmetric(13, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(bold(format!("{} dosya değişti", entry.changes.len()), 13.5));
                let counts = line_counts(ui, (s.chat.id, at), &entry.changes);
                let (more, less) = counts
                    .iter()
                    .fold((0, 0), |sum, count| (sum.0 + count.0, sum.1 + count.1));
                ui.label(RichText::new(format!("+{more}")).size(12.5).color(rgb(GOOD)));
                ui.label(RichText::new(format!("−{less}")).size(12.5).color(rgb(BAD)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(!s.chatting, egui::Button::new("Geri al"))
                        .on_hover_text("Bu yanıttaki dosyaları önceki hâline döndürür. Sonradan değişen dosyaya dokunmaz. Komutların yaptığı değişiklikler kapsam dışıdır.")
                        .clicked()
                    {
                        actions.push(Action::Undo(at));
                    }
                });
            });
            changed_files(ui, (s.chat.id, at), &entry.changes);
        });
}

/// Listede aynı anda görünen dosya sayısı, gerisi kaydırılır.
const FILES: usize = 8;
const FILE_ROW: f32 = 27.0;

/// Eklenen ve silinen satır sayısı. Yeri değişen satır sayılmaz.
fn counted((before, after): &Change) -> (usize, usize) {
    let mut left: HashMap<&str, usize> = HashMap::new();
    let before = before.as_deref().unwrap_or("");
    for line in before.lines() {
        *left.entry(line).or_default() += 1;
    }
    let mut added = 0;
    for line in after.as_deref().unwrap_or("").lines() {
        match left.get_mut(line) {
            Some(count) if *count > 0 => *count -= 1,
            _ => added += 1,
        }
    }
    (added, left.values().sum())
}
/// Biten yanıtın dosyaları değişmez, bu yüzden bir kez sayılır.
fn line_counts(
    ui: &egui::Ui,
    place: (i64, usize),
    changes: &BTreeMap<String, Change>,
) -> Arc<Vec<(usize, usize)>> {
    let key = egui::Id::new(("counts", place, changes.len()));
    if let Some(known) = ui.data(|d| d.get_temp(key)) {
        return known;
    }
    let counts = Arc::new(changes.values().map(counted).collect::<Vec<_>>());
    ui.data_mut(|d| d.insert_temp(key, counts.clone()));
    counts
}

/// Değişen dosyalar. Seçilenin farkı listenin altında açılır, liste yerinde kalır.
fn changed_files(ui: &mut egui::Ui, place: (i64, usize), changes: &BTreeMap<String, Change>) {
    let counts = line_counts(ui, place, changes);
    let key = egui::Id::new(("open_change", place));
    let mut open: Option<usize> = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let files: Vec<_> = changes.iter().collect();
    panes::rows(
        ui,
        ("files", place),
        FILE_ROW,
        FILES,
        files.len(),
        |ui, n| {
            let (path, change) = files[n];
            if file_row(ui, path, change, counts[n], open == Some(n)).clicked() {
                open = (open != Some(n)).then_some(n);
            }
        },
    );
    ui.data_mut(|d| d.insert_temp(key, open));
    if let Some((path, (before, after))) = open.and_then(|n| files.get(n)) {
        ui.add_space(4.0);
        let (before, after) = (before.as_deref(), after.as_deref());
        panes::diff(
            ui,
            ("diff", place, path),
            before.unwrap_or(""),
            after.unwrap_or(""),
        );
    }
}
fn file_row(
    ui: &mut egui::Ui,
    path: &str,
    (before, after): &Change,
    (added, removed): (usize, usize),
    open: bool,
) -> egui::Response {
    let size = egui::vec2(ui.available_width(), FILE_ROW);
    let (area, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, open, path)
    });
    let (state, tint) = match (before, after) {
        (None, _) => ("yeni", GOOD),
        (_, None) => ("silindi", BAD),
        _ => ("", ACCENT),
    };
    if open || response.hovered() {
        let fill = rgb(if open { 0xd9e3ff } else { FIELD });
        ui.painter()
            .rect_filled(area.shrink2(egui::vec2(0.0, 1.0)), 7.0, fill);
    }
    let middle = area.center().y;
    ui.painter()
        .circle_filled(egui::pos2(area.left() + 11.0, middle), 3.5, rgb(tint));
    // Sayılar sağdan sola dizilir, kalan yer dosya adınındır.
    let mut right = area.right() - 9.0;
    for (text, color) in [
        (format!("−{removed}"), BAD),
        (format!("+{added}"), GOOD),
        (state.to_owned(), MUTED),
    ] {
        let hidden = text.is_empty() || text == "+0" || text == "−0";
        if !hidden {
            let at = egui::pos2(right, middle);
            let font = FontId::proportional(12.0);
            let drawn = ui
                .painter()
                .text(at, egui::Align2::RIGHT_CENTER, text, font, rgb(color));
            right = drawn.left() - 8.0;
        }
    }
    let (folder, name) = path.rsplit_once(['/', '\\']).unwrap_or(("", path));
    let left = area.left() + 23.0;
    let mut job = LayoutJob::default();
    let format = |size, color| TextFormat::simple(FontId::proportional(size), rgb(color));
    job.append(name, 0.0, format(13.5, INK));
    job.append(folder, 9.0, format(12.0, MUTED));
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - left - 6.0).max(40.0));
    let galley = ui.fonts(|f| f.layout_job(job));
    let cut = galley.elided;
    let at = egui::pos2(left, middle - galley.size().y * 0.5);
    ui.painter().galley(at, galley, rgb(INK));
    if cut {
        response.on_hover_text(path)
    } else {
        response
    }
}

/// Yanıtlarda geçen Markdown'ın sık kullanılan kısmı: başlık, liste, tablo satırı, kod ve vurgu.
fn markdown(ui: &mut egui::Ui, text: &str) {
    let mut code: Option<(String, String)> = None;
    for line in text.lines() {
        if let Some(mark) = line.trim_start().strip_prefix("```") {
            match code.take() {
                Some((_, body)) => block(ui, &body),
                None => code = Some((mark.trim().to_owned(), String::new())),
            }
            continue;
        }
        if let Some((_, body)) = &mut code {
            body.push_str(line);
            body.push('\n');
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let line = line.trim();
        if line.is_empty() {
            ui.add_space(4.0);
            continue;
        }
        let level = line.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&level) && line[level..].starts_with(' ') {
            ui.add_space(5.0);
            let size = [21.0, 18.5, 16.5, 15.5, 15.0, 15.0][level - 1];
            ui.label(bold(line[level..].trim().replace("**", ""), size));
            continue;
        }
        if line.chars().all(|c| matches!(c, '-' | '|' | ':' | ' ')) && line.len() > 2 {
            continue;
        }
        let bullet = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .map(|rest| ("•".to_owned(), rest));
        let numbered = line.split_once(". ").and_then(|(number, rest)| {
            let short = number.len() < 3 && number.chars().all(|c| c.is_ascii_digit());
            (short && !number.is_empty()).then(|| (format!("{number}."), rest))
        });
        if let Some((mark, rest)) = bullet.or(numbered) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                ui.add_space(4.0 + indent as f32 * 6.0);
                ui.label(RichText::new(mark).size(15.0).color(rgb(MUTED)));
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(inline(rest)).wrap());
                });
            });
            continue;
        }
        let quote = line.strip_prefix("> ");
        ui.horizontal_top(|ui| {
            if quote.is_some() {
                ui.label(RichText::new("│").color(rgb(BORDER)));
            }
            ui.vertical(|ui| {
                ui.add(egui::Label::new(inline(quote.unwrap_or(line))).wrap());
            });
        });
    }
    if let Some((_, body)) = code {
        block(ui, &body);
    }
}
fn block(ui: &mut egui::Ui, body: &str) {
    let body = body.trim_end();
    let id = ui.next_auto_id();
    panes::boxed(ui, |ui| {
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            if quiet(ui, "Kopyala").clicked() {
                ui.ctx().copy_text(body.to_owned());
            }
        });
        panes::code(ui, id, body, 24);
    });
}
/// `kod`, **kalın** ve [bağlantı](adres) içeren tek satır.
fn inline(text: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    let (mut strong, mut code, mut part) = (false, false, String::new());
    let push = |job: &mut LayoutJob, part: &mut String, strong: bool, code: bool| {
        if part.is_empty() {
            return;
        }
        let mut format = TextFormat::simple(FontId::proportional(15.0), rgb(INK));
        if code {
            format.font_id = FontId::monospace(13.5);
            format.background = rgb(FIELD);
            format.valign = Align::Center;
        } else if strong {
            format.font_id = FontId::new(15.0, egui::FontFamily::Name("bold".into()));
        }
        format.line_height = Some(22.0);
        job.append(part, 0.0, format);
        part.clear();
    };
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '`' {
            push(&mut job, &mut part, strong, code);
            code = !code;
            rest = &rest[1..];
        } else if !code && rest.starts_with("**") {
            push(&mut job, &mut part, strong, code);
            strong = !strong;
            rest = &rest[2..];
        } else if !code
            && c == '['
            && let Some((label, tail)) = rest[1..].split_once("](")
            && let Some((address, tail)) = tail.split_once(')')
            && !label.contains('[')
        {
            part.push_str(label);
            if address.starts_with("http") && address != label {
                part.push_str(&format!(" ({address})"));
            }
            rest = tail;
        } else {
            part.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    push(&mut job, &mut part, strong, code);
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kutuya gerçek tuş olayları gönderir ve çıkan istekleri döndürür.
    fn press(
        ctx: &egui::Context,
        view: &mut ChatView,
        s: &Snapshot,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> Vec<Action> {
        let mut all = Vec::new();
        for events in [Vec::new(), events, Vec::new()] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 800.0),
                )),
                focused: true,
                modifiers,
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("chat_text")));
                all.extend(view.show(ctx, s, |_| {}));
            });
        }
        all
    }
    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn enter_joins_the_running_answer_and_ctrl_enter_waits_for_its_end() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let usual = fonts.families[&egui::FontFamily::Proportional].clone();
        fonts
            .families
            .insert(egui::FontFamily::Name("bold".into()), usual);
        ctx.set_fonts(fonts);
        let mut view = ChatView::default();
        let mut s = Snapshot::default();
        let none = egui::Modifiers::NONE;
        let ctrl = egui::Modifiers::COMMAND | egui::Modifiers::CTRL;
        let say = |text: &str| vec![egui::Event::Text(text.into())];
        assert!(press(&ctx, &mut view, &s, say("merhaba"), none).is_empty());
        assert_eq!(view.text, "merhaba");
        let enter = vec![key(egui::Key::Enter, none)];
        let sent = press(&ctx, &mut view, &s, enter.clone(), none);
        assert!(matches!(&sent[..], [Action::Say(text)] if text == "merhaba"));
        assert!(view.text.is_empty(), "satır sonu da kalmaz");

        s.chatting = true;
        press(&ctx, &mut view, &s, say("araya"), none);
        view.files = vec!["1-a.png".into()];
        let sent = press(&ctx, &mut view, &s, enter, none);
        assert!(
            matches!(&sent[..], [Action::Steer(text, files)] if text == "araya" && files.len() == 1)
        );
        press(&ctx, &mut view, &s, say("sonra"), none);
        let sent = press(&ctx, &mut view, &s, vec![key(egui::Key::Enter, ctrl)], ctrl);
        assert!(matches!(&sent[..], [Action::Say(text)] if text == "sonra"));
        let line = vec![key(egui::Key::Enter, egui::Modifiers::SHIFT)];
        press(&ctx, &mut view, &s, say("a"), none);
        assert!(press(&ctx, &mut view, &s, line, egui::Modifiers::SHIFT).is_empty());
        assert_eq!(view.text, "a\n");
    }

    #[test]
    fn long_file_lists_scroll_and_moved_lines_are_not_counted() {
        let text = |text: &str| Some(text.to_owned());
        assert_eq!(counted(&(text("a\nb\nc"), text("b\na\nd\ne"))), (2, 1));
        assert_eq!(counted(&(None, text("a\na"))), (2, 0));
        assert_eq!(counted(&(text("a\na"), None)), (0, 2));
        let height = |count: usize| {
            let changes: BTreeMap<_, _> = (0..count)
                .map(|n| (format!("src/klasör/dosya{n}.rs"), (None, text("a"))))
                .collect();
            let ctx = egui::Context::default();
            let mut height = 0.0;
            for _ in 0..3 {
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let top = ui.cursor().top();
                        changed_files(ui, (1, 0), &changes);
                        height = ui.cursor().top() - top;
                    });
                });
            }
            height
        };
        assert!(height(3) < height(FILES));
        assert!((height(FILES) - height(200)).abs() < 1.0);
        assert!(height(200) < (FILES + 1) as f32 * FILE_ROW);
    }

    #[test]
    fn inline_marks_are_removed_from_text() {
        let job = inline("Bu **kalın** ve `a**b` [belge](https://x.y) sonu");
        assert_eq!(job.text, "Bu kalın ve a**b belge (https://x.y) sonu");
        assert_eq!(job.sections.len(), 5);
        assert_eq!(inline("yarım **").text, "yarım ");
        assert_eq!(
            (span(40), span(4_000), span(200_000)),
            ("40 sn".into(), "1 sa 6 dk".into(), "2 gün 7 sa".into())
        );
    }
}
