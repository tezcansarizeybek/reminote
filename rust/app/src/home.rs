//! The first screen with real records: the to-dos. The whole planning screen takes its place later.
use crate::{
    language::{self, t},
    session::Account,
    sign_in::{Logo, SignOutButton},
};
use dioxus::{html::NamedKey, prelude::*};
use reminote_client::{Doc, Error, Place};
use serde_json::{Value, json};

#[derive(Clone, PartialEq)]
struct Task {
    id: String,
    title: String,
    done: bool,
    /// Finishing one of these moves it to its next time, which this screen cannot work out yet.
    repeats: bool,
}
fn words(d: &Doc, key: &str) -> String {
    d.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}
/// Open ones first, the newest at the top.
fn tasks(notes: Vec<Doc>) -> Vec<Task> {
    let mut found: Vec<_> = notes.into_iter().filter(|n| n["kind"] == "todo").collect();
    found.sort_by_cached_key(|n| {
        (
            n["is_done"] == true,
            std::cmp::Reverse(words(n, "created_at")),
        )
    });
    let task = |n: Doc| Task {
        id: words(&n, "id"),
        title: words(&n, "title"),
        done: n["is_done"] == true,
        repeats: n
            .get("repeat")
            .and_then(Value::as_str)
            .is_some_and(|r| !matches!(r, "" | "none"))
            && n["due_at"].is_string(),
    };
    found.into_iter().map(task).collect()
}
#[component]
pub fn Home() -> Element {
    let mut account = use_context::<Account>();
    let mut title = use_signal(String::new);
    let mut menu = use_signal(|| false);
    let mut error = use_signal(String::new);
    let client = account.records();
    let (list, unsent) = (
        tasks(client.records("notes")),
        client.unsent().unwrap_or_default(),
    );
    let mut done = move |result: Result<(), Error>| match result {
        Ok(()) => {
            error.set(String::new());
            account.send();
        }
        Err(_) => error.set(t("main.bir_seyler_ters_gitti_tekrar_deneyin")),
    };
    let mut add = move || {
        let text = title().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let new = json!({"kind": "todo", "title": text, "content": "", "is_done": false, "is_pinned": false, "due_at": null, "tags": [], "has_audio": false});
        let saved = account.client().save(
            "notes",
            new.as_object().cloned().unwrap_or_default(),
            &Place::Private,
        );
        if saved.is_ok() {
            title.set(String::new());
        }
        done(saved.map(drop));
    };
    let mut tick = move |id: &str, on: bool| {
        let client = account.client();
        let Some(mut note) = client.record("notes", id) else {
            return;
        };
        note.insert("is_done".into(), on.into());
        let place = note["_space"]
            .as_str()
            .map_or(Place::Private, |s| Place::Space(s.into()));
        done(client.save("notes", note, &place).map(drop));
    };
    let mut remove = move |id: &str| done(account.client().remove("notes", id));
    rsx! {
        header { class: "top",
            div { class: "brand", Logo {} "Reminote" }
            div { class: "state",
                if (account.offline)() { {t("main.baglanti_yok")} }
                // Nothing to say while a change is just on its way.
                if (account.offline)() && unsent > 0 { " · {unsent}" }
            }
            div { class: "menu",
                button { class: "btn", aria_expanded: menu(), onclick: move |_| menu.toggle(), {client.email().unwrap_or_else(|| t("main.hesap_menusu"))} }
                if menu() { div { class: "menu-list", SignOutButton {} } }
            }
        }
        main { id: "view", class: "tasks",
            h2 { class: "page-title", {t("focus.todos")} }
            div { class: "row add",
                input {
                    r#type: "text", value: "{title}", aria_label: t("shortcuts.yeni_gorev"),
                    oninput: move |e| title.set(e.value()),
                    onkeydown: move |e| if e.key() == Key::Named(NamedKey::Enter) { e.prevent_default(); add() },
                }
                button { class: "btn primary", onclick: move |_| add(), {t("admin.ekle")} }
            }
            div { class: "error", role: "alert", "{error}" }
            if (account.refused)() > 0 {
                div { class: "error", role: "alert", {language::with("sync.kayitlar_reddedildi", (account.refused)())} }
                button { class: "link", onclick: move |_| account.refused.set(0), {t("ui.tamam")} }
            }
            if !client.is_ready() {
                p { class: "waiting", {t("main.sifreli_kayitlariniz_hazirlaniyor")} }
            }
            div { class: "task-list", div { class: "grid",
                for task in list {
                    article { key: "{task.id}", class: if task.done { "card done" } else { "card" },
                        h3 {
                            input {
                                r#type: "checkbox", class: "todo-box", checked: task.done, disabled: task.repeats, aria_label: t("notes.tamamlandi"),
                                // The renderer tells of no "change" here.
                                oninput: { let id = task.id.clone(); move |_| tick(&id, !task.done) },
                            }
                            span { class: "title", "{task.title}" }
                            button { class: "link", onclick: { let id = task.id.clone(); move |_| remove(&id) }, {t("notes.sil")} }
                        }
                    }
                }
            } }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn open_ones_come_first() {
        let note = |id: &str, kind: &str, done: bool, at: &str, repeat: &str| {
            let d = json!({"id": id, "title": id, "kind": kind, "is_done": done, "created_at": at, "due_at": "2027-01-01T00:00:00.000Z", "repeat": repeat});
            d.as_object().unwrap().clone()
        };
        let list = tasks(vec![
            note("done", "todo", true, "3", "none"),
            note("old", "todo", false, "1", "weekly"),
            note("new", "todo", false, "2", ""),
            note("note", "note", false, "4", ""),
        ]);
        assert_eq!(
            list.iter()
                .map(|t| (t.id.as_str(), t.repeats))
                .collect::<Vec<_>>(),
            [("new", false), ("old", true), ("done", false)]
        );
    }
}
