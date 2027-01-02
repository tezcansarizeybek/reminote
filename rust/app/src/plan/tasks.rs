//! The list of to-dos, with the folders they are kept in.
use super::{
    dates::Repeat,
    editor::{Open, new_task, repeat_label},
    items::{all_day, by_position, due, folder, is_special, is_todo, overdue, repeat, words},
    when::parse_when,
};
use crate::{
    home::{Screen, use_add},
    house::stock::{finds, space},
    language::{self, t, with, with_two},
    menu::{Bulk, More, Picked, Scopes, pick, shows, use_menu, use_scope},
    session::Account,
    templates::Templates,
    ui::{Ask, Icon, Line, Sheet, color_class, icon},
};
use chrono::Local;
use dioxus::prelude::*;
use reminote_client::Doc;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

/// Pinned ones first.
pub fn order(a: &Doc, b: &Doc) -> Ordering {
    let loose = |n: &Doc| n.get("is_pinned") != Some(&true.into());
    loose(a)
        .cmp(&loose(b))
        .then_with(|| by_position(a, b))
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
fn title_of(n: &Doc) -> String {
    match (words(n, "title").trim(), words(n, "content").trim()) {
        ("", "") => t("notes.basliksiz"),
        ("", text) => text.lines().next().unwrap_or_default().into(),
        (title, _) => title.into(),
    }
}
#[component]
pub fn Tasks() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut title = use_signal(String::new);
    let mut done = use_signal(|| false);
    // The open folder; the list shows what is outside of all of them otherwise.
    let mut inside = use_signal(|| None::<String>);
    let mut picked: Picked = use_signal(|| None);
    let mut templates = use_signal(|| false);
    use_add(move || screen.editor.set(Some(Open::New(None))));
    let (client, scope) = (account.records(), use_scope()());
    let everywhere: Vec<Doc> = client
        .records("notes")
        .into_iter()
        .filter(|n| is_todo(n) && !is_special(n))
        .collect();
    let query = (screen.query)();
    let searching = !query.trim().is_empty();
    let all: Vec<Doc> = everywhere
        .iter()
        .filter(|n| shows(&scope, space(n).as_deref()))
        .filter(|n| {
            let tags = n.get("tags").map(ToString::to_string);
            let text = [
                words(n, "title"),
                words(n, "content"),
                tags.as_deref().unwrap_or_default(),
            ];
            finds(&query, &text.join(" "))
        })
        .cloned()
        .collect();
    // Gone once its last to-do has left it
    let here = inside().filter(|f| all.iter().any(|n| folder(n).as_ref() == Some(f)));
    let shown: Vec<Doc> = all
        .iter()
        .filter(|n| (n["is_done"] == true) == done())
        .cloned()
        .collect();
    let mut folders: BTreeMap<String, Vec<Doc>> = BTreeMap::new();
    for n in &shown {
        if let Some(f) = folder(n) {
            folders.entry(f).or_default().push(n.clone());
        }
    }
    let total = shown.len();
    let mut list: Vec<Doc> = shown
        .into_iter()
        .filter(|n| searching && here.is_none() || folder(n) == here)
        .collect();
    list.sort_by(order);
    let visible = list.clone();
    let count = with(
        "notes.kayit",
        if here.is_some() { list.len() } else { total },
    );
    let mut add = {
        let here = here.clone();
        move || {
            let text = title().trim().to_owned();
            if text.is_empty() {
                return;
            }
            // A time in it ("yarın 9'da") becomes its date.
            let (due, rest) = parse_when(&text, Local::now()).unzip();
            let mut task = new_task(rest.as_deref().filter(|r| !r.is_empty()).unwrap_or(&text));
            if let Some(due) = due {
                task.insert("due_at".into(), super::dates::iso(due).into());
            }
            if let Some(f) = &here {
                task.insert("folder".into(), f.clone().into());
            }
            if account.save("notes", task, &account.place("notes").into()) {
                title.set(String::new());
                if let Some(due) = due {
                    account.say(with(
                        "notes.tarihi_ayarla",
                        format!(
                            "{} {}",
                            language::short_day(due.date_naive()),
                            language::time(due.time())
                        ),
                    ));
                }
            }
        }
    };
    let mut add_too = add.clone();
    let nothing = list.is_empty();
    let (pinned, rest): (Vec<Doc>, Vec<Doc>) = list
        .into_iter()
        .partition(|n| n.get("is_pinned") == Some(&true.into()));
    let both = !pinned.is_empty() && !rest.is_empty();
    rsx! {
        div { class: "page-head",
            Scopes { scope, records: everywhere.iter().filter(|n| n["is_done"] != true).cloned().collect::<Vec<_>>() }
        }
        if templates() { Templates { onclose: move |_| templates.set(false), onopen: move |open| { templates.set(false); screen.editor.set(Some(open)) } } }
        div { class: "line-add task-add",
            Line { value: title(), hint: t("tasks.hizli_ekle"), oninput: move |v| title.set(v), onenter: move |_| add() }
            button { class: "btn primary", onclick: move |_| add_too(), Icon { d: icon::PLUS } span { class: "hide-narrow", {t("admin.ekle")} } }
        }
        div { class: "toolbar list-tools",
            div { class: "seg",
                button { class: if !done() { "on" }, aria_pressed: !done(), onclick: move |_| done.set(false), {t("tasks.acik")} }
                button { class: if done() { "on" }, aria_pressed: done(), onclick: move |_| done.set(true), {t("notes.tamamlanan")} }
            }
            span { class: "status", "{count}" }
            span { class: "spacer" }
            button { class: "btn small", onclick: move |_| templates.set(true), Icon { d: icon::LAYOUT } {t("templates.sablondan")} }
            button { class: if picked().is_some() { "btn small on" } else { "btn small" }, "data-select-mode": "true", aria_pressed: picked().is_some(), onclick: move |_| { let on = picked.peek().is_some(); picked.set((!on).then(BTreeSet::new)) }, Icon { d: icon::LIST_CHECKS } {t("bulk.sec")} }
        }
        if let Some(name) = here.clone() {
            FolderHead { name: name.clone(), back: t("notes.gorevler"), notes: all.iter().filter(|n| folder(n).as_ref() == Some(&name)).cloned().collect::<Vec<_>>(), onmove: move |to| inside.set(to) }
        } else if !folders.is_empty() && !searching {
            div { class: "folder-row",
                for (name, notes) in folders.clone() {
                    button { key: "{name}", class: "folder-tile", onclick: { let name = name.clone(); move |_| inside.set(Some(name.clone())) },
                        span { class: "folder-ico", Icon { d: icon::FOLDER } }
                        span { class: "folder-text", b { "{name}" } small { {inside_of(&notes)} } }
                    }
                }
            }
        }
        if !client.is_ready() {
            p { class: "hint", {t("main.sifreli_kayitlariniz_hazirlaniyor")} }
        } else if nothing && (searching || here.is_some() || folders.is_empty()) {
            p { class: "hint", {t(if searching { "notes.eslesen_not_yok" } else if here.is_some() { "folders.klasor_bos" } else { "home.liste_bos" })} }
        }
        div { class: if picked().is_some() { "task-list selecting" } else { "task-list" },
            for (label, list) in [("notes.sabitlenenler", pinned), ("notes.digerleri", rest)] {
                if !list.is_empty() {
                    if both { h3 { class: "section-title", {t(label)} } }
                    div { class: "grid",
                        for n in list {
                            Task { key: "{words(&n, \"id\")}", note: n, picked, onopen: move |id| screen.editor.set(Some(Open::Task(id))) }
                        }
                    }
                }
            }
        }
        Bulk { picked, shown: visible }
    }
}
/// How many, and what is due next.
fn inside_of(notes: &[Doc]) -> String {
    let count = with("notes.kayit", notes.len());
    let open = notes
        .iter()
        .filter(|n| n["is_done"] != true && due(n).is_some());
    match open.min_by_key(|n| due(n)) {
        Some(next) => format!("{count} · {}", with("folders.siradaki", title_of(next))),
        None => count,
    }
}
#[component]
pub fn FolderHead(
    name: String,
    back: String,
    notes: Vec<Doc>,
    onmove: EventHandler<Option<String>>,
) -> Element {
    let account = use_context::<Account>();
    let mut renaming = use_signal(|| None::<String>);
    let mut asked = use_signal(|| false);
    let place = move |notes: &[Doc], to: &str| {
        for n in notes {
            let mut n = n.clone();
            n.insert("folder".into(), to.into());
            account.put("notes", n);
        }
    };
    let question = with_two("folders.klasoru_kaldir_onay", &name, notes.len());
    let (all, old) = (notes.clone(), name.clone());
    let rename = move |_| {
        let to = renaming()
            .unwrap_or_default()
            .trim()
            .trim_start_matches('@')
            .to_owned();
        if !to.is_empty() && to != old {
            place(&all, &to);
            onmove(Some(to));
        }
        renaming.set(None);
    };
    rsx! {
        div { class: "folder-head",
            button { class: "btn small", onclick: move |_| onmove(None), Icon { d: icon::BACK } "{back}" }
            h3 { span { class: "folder-ico", Icon { d: icon::FOLDER } } "{name}" }
            button { class: "btn small", onclick: { let name = name.clone(); move |_| renaming.set(Some(name.clone())) }, Icon { d: icon::EDIT } {t("folders.yeniden_adlandir")} }
            button { class: "btn small", title: t("folders.klasoru_kaldir_aciklama"), onclick: move |_| asked.set(true), {t("folders.klasoru_kaldir")} }
        }
        if let Some(text) = renaming() {
            Sheet { title: t("folders.yeniden_adlandir"), onclose: move |_| renaming.set(None),
                label { class: "field", {t("folders.yeni_ad")} input { r#type: "text", value: "{text}", oninput: move |e| renaming.set(Some(e.value())) } }
                div { class: "row foot", span { class: "spacer" } button { class: "btn primary", onclick: rename, {t("ai.kaydet")} } }
            }
        }
        if asked() {
            Ask { text: question, yes: t("folders.klasoru_kaldir"), onanswer: move |yes| { asked.set(false); if yes { place(&notes, ""); onmove(None) } } }
        }
    }
}
#[component]
fn Task(note: Doc, picked: Picked, onopen: EventHandler<String>) -> Element {
    let account = use_context::<Account>();
    let (id, finished) = (words(&note, "id").to_owned(), note["is_done"] == true);
    let pinned = note.get("is_pinned") == Some(&true.into());
    let late = !finished && due(&note).is_some_and(|d| overdue(d, all_day(&note)));
    let title = title_of(&note);
    let tags: Vec<String> = note["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| Some(format!("#{}", t.as_str()?)))
        .collect();
    let (at, again) = (when(&note), repeat(&note));
    let pin = {
        let note = note.clone();
        move |_| {
            let mut note = note.clone();
            note.insert("is_pinned".into(), (!pinned).into());
            account.put("notes", note);
        }
    };
    let chosen = picked().is_some_and(|ids| ids.contains(&id));
    let open = {
        let id = id.clone();
        use_callback(move |()| {
            if picked.peek().is_some() {
                pick(picked, &id);
            } else {
                onopen(id.clone());
            }
        })
    };
    let menu = use_menu("notes", id.clone(), open, Some(picked));
    let text = if words(&note, "title").trim().is_empty() {
        String::new()
    } else {
        beginning(words(&note, "content"), 160)
    };
    let shared = space(&note);
    let class = [
        ("card note", true),
        ("done", finished),
        ("pinned", pinned),
        ("selected", chosen),
        (&color_class(words(&note, "color")), true),
    ];
    let class: Vec<&str> = class.iter().filter(|c| c.1).map(|c| c.0).collect();
    rsx! {
        article { class: class.join(" "), oncontextmenu: menu, onclick: move |_| if picked.peek().is_some() { open(()) },
            h3 {
                input {
                    r#type: "checkbox", class: "todo-box", checked: finished, aria_label: t("notes.tamamlandi"),
                    oninput: move |_| account.tick("notes", &note, !finished),
                }
                button { class: "link title", onclick: move |e| { e.stop_propagation(); open(()) }, "{title}" }
                button { class: "pin-toggle", aria_pressed: pinned, aria_label: t(if pinned { "notes.sabitlemeyi_kaldir" } else { "notes.sabitle" }), onclick: pin, Icon { d: icon::PIN } }
                More { coll: "notes", id: id.clone(), onedit: open, picked }
            }
            if !text.is_empty() { p { class: "task-text", "{text}" } }
            if at.is_some() || again != Repeat::None || !tags.is_empty() || shared.is_some() {
                div { class: "meta shown",
                    if let Some(at) = at { span { class: if late { "due late" } else { "due" }, Icon { d: icon::BELL } "{at}" } }
                    if again != Repeat::None { span { class: "pill", Icon { d: icon::REPEAT } {repeat_label(again)} } }
                    for tag in tags { span { class: "tag", "{tag}" } }
                    crate::ui::Shared { space: shared }
                }
            }
        }
    }
}

/// The first words of its text, on one line.
pub fn beginning(text: &str, most: usize) -> String {
    let text = crate::markdown::plain(text);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text,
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
