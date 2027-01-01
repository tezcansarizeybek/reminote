//! The list of to-dos.
use super::{
    dates::Repeat,
    editor::{Open, new_task, repeat_label},
    items::{all_day, due, folder, is_special, is_todo, overdue, repeat, words},
};
use crate::{
    home::Screen,
    language::{self, t, with},
    session::Account,
    ui::{Icon, icon},
};
use dioxus::{html::NamedKey, prelude::*};
use reminote_client::{Doc, Place};
use std::cmp::{Ordering, Reverse};

/// Pinned ones first, then those never placed by hand (the newest on top), then by their place.
fn order(a: &Doc, b: &Doc) -> Ordering {
    let pinned = |n: &Doc| n.get("is_pinned") != Some(&true.into());
    let position = |n: &Doc| n.get("position").and_then(|p| p.as_f64());
    let placed = match (position(a), position(b)) {
        (None, None) => Reverse(words(a, "updated_at")).cmp(&Reverse(words(b, "updated_at"))),
        (a, b) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
    };
    pinned(a)
        .cmp(&pinned(b))
        .then(placed)
        .then_with(|| words(a, "id").cmp(words(b, "id")))
}
/// When it is due, as the lists show it.
pub fn when(n: &Doc) -> Option<String> {
    let at = due(n)?;
    let day = language::short_day(at.date_naive());
    Some(if all_day(n) {
        day
    } else {
        format!("{day} {}", language::time(at.time()))
    })
}
#[component]
pub fn Tasks() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut title = use_signal(String::new);
    let mut done = use_signal(|| false);
    let client = account.records();
    let mut list: Vec<Doc> = client
        .records("notes")
        .into_iter()
        .filter(|n| is_todo(n) && !is_special(n) && (n["is_done"] == true) == done())
        .collect();
    list.sort_by(order);
    let mut add = move || {
        let text = title().trim().to_owned();
        if !text.is_empty() && account.save("notes", new_task(&text), &Place::Private) {
            title.set(String::new());
        }
    };
    let count = with("notes.kayit", list.len());
    rsx! {
        div { class: "line-add task-add",
            input {
                r#type: "text", value: "{title}", aria_label: t("shortcuts.yeni_gorev"),
                oninput: move |e| title.set(e.value()),
                onkeydown: move |e| if e.key() == Key::Named(NamedKey::Enter) { e.prevent_default(); add() },
            }
            button { class: "btn primary", onclick: move |_| add(), Icon { d: icon::PLUS } span { class: "hide-narrow", {t("admin.ekle")} } }
        }
        div { class: "toolbar list-tools",
            div { class: "seg",
                button { class: if !done() { "on" }, aria_pressed: !done(), onclick: move |_| done.set(false), {t("tasks.acik")} }
                button { class: if done() { "on" }, aria_pressed: done(), onclick: move |_| done.set(true), {t("notes.tamamlanan")} }
            }
            span { class: "status", "{count}" }
        }
        if !client.is_ready() {
            p { class: "hint", {t("main.sifreli_kayitlariniz_hazirlaniyor")} }
        } else if list.is_empty() {
            p { class: "hint", {t("home.liste_bos")} }
        }
        div { class: "task-list", div { class: "grid",
            for n in list {
                Task { key: "{words(&n, \"id\")}", note: n, onopen: move |id| screen.editor.set(Some(Open::Task(id))) }
            }
        } }
    }
}
#[component]
fn Task(note: Doc, onopen: EventHandler<String>) -> Element {
    let account = use_context::<Account>();
    let (id, finished) = (words(&note, "id").to_owned(), note["is_done"] == true);
    let late = !finished && due(&note).is_some_and(|d| overdue(d, all_day(&note)));
    let title = match (words(&note, "title").trim(), words(&note, "content").trim()) {
        ("", "") => t("notes.basliksiz"),
        ("", text) => text.lines().next().unwrap_or_default().into(),
        (title, _) => title.into(),
    };
    let tags: Vec<String> = note["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| Some(format!("#{}", t.as_str()?)))
        .collect();
    let (at, again, folder) = (when(&note), repeat(&note), folder(&note));
    rsx! {
        article { class: if finished { "card done" } else { "card" },
            h3 {
                input {
                    r#type: "checkbox", class: "todo-box", checked: finished, aria_label: t("notes.tamamlandi"),
                    oninput: move |_| account.tick("notes", &note, !finished),
                }
                button { class: "link title", onclick: move |_| onopen(id.clone()), "{title}" }
            }
            if at.is_some() || again != Repeat::None || !tags.is_empty() || folder.is_some() {
                div { class: "meta shown",
                    if let Some(at) = at { span { class: if late { "due late" } else { "due" }, Icon { d: icon::BELL } "{at}" } }
                    if again != Repeat::None { span { class: "pill", Icon { d: icon::REPEAT } {repeat_label(again)} } }
                    for tag in tags { span { class: "tag", "{tag}" } }
                    if let Some(folder) = folder { span { class: "folder-chip", "{folder}" } }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn the_order() {
        let n = |id: &str, pinned: bool, position: Option<f64>, at: &str| {
            json!({"id": id, "is_pinned": pinned, "position": position, "updated_at": at})
                .as_object()
                .unwrap()
                .clone()
        };
        let mut list = [
            n("second", false, Some(2.), "9"),
            n("first", false, Some(1.), "1"),
            n("old", false, None, "1"),
            n("new", false, None, "2"),
            n("pinned", true, Some(5.), "1"),
        ];
        list.sort_by(order);
        assert_eq!(
            list.each_ref().map(|n| words(n, "id")),
            ["pinned", "new", "old", "first", "second"]
        );
    }
}
