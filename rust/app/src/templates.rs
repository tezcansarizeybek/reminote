//! Notes made from templates: a few that come with the app, and the user's own (web/src/templates.ts).
use crate::{
    language::{self, t, with},
    markdown::Markdown,
    notes::tags,
    plan::{editor::Open, items::words},
    session::Account,
    ui::{Ask, Field, FormFoot, Icon, Sheet, icon},
};
use chrono::{DateTime, Datelike, Local};
use dioxus::prelude::*;
use fancy_regex::Regex;
use reminote_client::{Doc, Place};
use serde_json::{Value, json};
use std::sync::LazyLock;

const BUILT_IN: [(&str, &str); 6] = [
    ("👥", "toplanti"),
    ("📔", "gunluk"),
    ("🧳", "gezi"),
    ("🗓️", "haftalik"),
    ("🎯", "proje"),
    ("📚", "okuma"),
];
static MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*(\p{L}+)\s*\}\}").expect("a mark"));

fn fill(text: &str, now: DateTime<Local>) -> String {
    let mut out = String::new();
    let mut last = 0;
    for found in MARK.captures_iter(text).flatten() {
        let (Some(all), Some(name)) = (found.get(0), found.get(1)) else {
            continue;
        };
        let value = match name.as_str().to_lowercase().as_str() {
            "tarih" | "date" => language::full_day(now.date_naive()),
            "saat" | "time" => language::time(now.time()),
            "gun" | "gün" | "day" => language::weekday_name(now.date_naive()),
            "hafta" | "week" => now.iso_week().week().to_string(),
            _ => continue,
        };
        out += &text[last..all.start()];
        out += &value;
        last = all.end();
    }
    out + &text[last..]
}
fn built_in(name: &str) -> Doc {
    let of = |part: &str| t(&format!("templates.{name}_{part}"));
    json!({"id": name, "name": of("adi"), "title": of("baslik"), "content": of("icerik"), "kind": "note", "tags": [], "folder": ""}).as_object().cloned().unwrap_or_default()
}
/// Keeps a note's title, text, tags and folder as a template.
#[component]
pub fn SaveTemplate(note: Doc, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let name = use_signal(|| {
        if words(&note, "name").is_empty() {
            words(&note, "title").trim().to_owned()
        } else {
            words(&note, "name").to_owned()
        }
    });
    let is_old = note.contains_key("name");
    let save = move |()| {
        let mut made = if is_old {
            note.clone()
        } else {
            json!({"title": words(&note, "title"), "content": words(&note, "content"), "kind": "note", "tags": tags(&note), "folder": words(&note, "folder")}).as_object().cloned().unwrap_or_default()
        };
        made.insert("name".into(), name().trim().into());
        if account.save("templates", made, &Place::Private) {
            account.say(t("templates.sablon_kaydedildi"));
            onclose(());
        }
    };
    rsx! {
        Sheet { title: t(if is_old { "folders.yeniden_adlandir" } else { "templates.sablon_olarak_kaydet" }), onclose,
            Field { label: t("templates.sablon_adi"), value: name }
            if !is_old { p { class: "hint", {t("templates.yer_tutucu_aciklama")} } }
            FormFoot { bad: name().trim().is_empty(), onsave: save, onclose }
        }
    }
}
#[component]
pub fn Templates(onclose: EventHandler<()>, onopen: EventHandler<Open>) -> Element {
    let account = use_context::<Account>();
    let mut chosen = use_signal(|| BUILT_IN[0].1.to_owned());
    let mut renamed = use_signal(|| None::<Doc>);
    let mut asked = use_signal(|| None::<(String, String)>);
    let mut mine: Vec<Doc> = account
        .records()
        .records("templates")
        .into_iter()
        .filter(|d| !words(d, "name").is_empty() && d.get("content").is_some_and(Value::is_string))
        .collect();
    mine.sort_by_key(|d| words(d, "name").to_lowercase());
    let ready: Vec<(&str, Doc)> = BUILT_IN
        .iter()
        .map(|(sign, name)| (*sign, built_in(name)))
        .collect();
    let now = mine
        .iter()
        .find(|d| words(d, "id") == chosen())
        .or_else(|| {
            ready
                .iter()
                .map(|r| &r.1)
                .find(|d| words(d, "id") == chosen())
        })
        .cloned()
        .unwrap_or_else(|| ready[0].1.clone());
    let at = use_hook(Local::now);
    let (title, content) = (
        fill(words(&now, "title"), at),
        fill(words(&now, "content"), at),
    );
    let picked = words(&now, "id").to_owned();
    let open = {
        let (title, content, now) = (title.clone(), content.clone(), now.clone());
        move |_| {
            onopen(Open::NewNote {
                title: title.clone(),
                content: content.clone(),
                folder: words(&now, "folder").into(),
                tags: tags(&now),
            })
        }
    };
    rsx! {
        Sheet { title: t("templates.sablondan_not"), class: "wide-sheet", onclose,
            div { class: "tpl-body",
                div { class: "tpl-list",
                    div { class: "tpl-group", {t("templates.hazir_sablonlar")} }
                    for (sign, d) in ready {
                        {
                            let id = words(&d, "id").to_owned();
                            rsx! { div { key: "{id}", class: if id == picked { "tpl-row on" } else { "tpl-row" }, button { r#type: "button", class: "tpl-option", aria_pressed: id == picked, onclick: move |_| chosen.set(id.clone()), span { class: "tpl-icon", "{sign}" } span { class: "grow", {words(&d, "name")} } } } }
                        }
                    }
                    div { class: "tpl-group", {t("templates.sablonlarim")} }
                    if mine.is_empty() { p { class: "hint tpl-empty", {t("templates.henuz_sablon_yok")} } }
                    for d in mine {
                        {
                            let (id, name) = (words(&d, "id").to_owned(), words(&d, "name").to_owned());
                            let gone = (id.clone(), name.clone());
                            rsx! { div { key: "{id}", class: if id == picked { "tpl-row on" } else { "tpl-row" },
                                button { r#type: "button", class: "tpl-option", aria_pressed: id == picked, onclick: move |_| chosen.set(id.clone()), span { class: "tpl-icon", Icon { d: icon::LAYOUT } } span { class: "grow", "{name}" } }
                                button { class: "icon-btn", r#type: "button", aria_label: t("folders.yeniden_adlandir"), onclick: move |_| renamed.set(Some(d.clone())), Icon { d: icon::EDIT } }
                                button { class: "icon-btn danger", r#type: "button", aria_label: t("notes.sil"), onclick: move |_| asked.set(Some(gone.clone())), Icon { d: icon::TRASH } }
                            } }
                        }
                    }
                }
                div { class: "tpl-preview", h3 { "{title}" } Markdown { text: content.clone() } }
            }
            div { class: "row foot", span { class: "spacer" }
                button { class: "btn", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                button { class: "btn primary", onclick: open, {t("templates.kullan")} }
            }
            if let Some(note) = renamed() { SaveTemplate { note, onclose: move |_| renamed.set(None) } }
            if let Some((id, name)) = asked() { Ask { text: with("templates.sablon_silinsin_mi", name), yes: t("notes.sil"), onanswer: move |yes| { asked.set(None); if yes { account.remove("templates", &id) } } } }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    #[test]
    fn marks() {
        VirtualDom::new(|| rsx! {}).in_scope(dioxus::core::ScopeId::ROOT, || {
            language::speak("tr");
            let at = Local.with_ymd_and_hms(2027, 1, 1, 9, 5, 0).unwrap();
            assert_eq!(
                fill("{{ TARIH }} {{saat}} {{gün}} {{week}}. {{yok}} {{", at),
                "1 Ocak 2027 09:05 Cuma 53. {{yok}} {{"
            );
            for (_, name) in BUILT_IN {
                assert!(!words(&built_in(name), "content").starts_with("templates."));
            }
        });
    }
}
