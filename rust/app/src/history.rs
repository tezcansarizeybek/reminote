//! The earlier versions of a note: who wrote them and when, what they said, and a way back to one
//! (web/src/note-history.ts).
use crate::{
    language::{self, t},
    markdown::Markdown,
    plan::items::words,
    session::Account,
    ui::{Icon, Sheet, icon},
};
use chrono::{Local, TimeZone};
use dioxus::prelude::*;
use reminote_client::{Doc, files::Version};

/// Where more versions may come from.
#[derive(Clone)]
struct Source {
    space: Option<String>,
    before: Option<i64>,
    more: bool,
}
pub fn moment(ms: i64) -> String {
    let at = Local.timestamp_millis_opt(ms).single().unwrap_or_default();
    format!(
        "{} {}",
        language::plain_day(at.date_naive()),
        language::time(at.time())
    )
}
/// The newest first, without those that say the same as the one before them: a pin, a colour or a move is no version.
fn told(mut found: Vec<Version>, same: fn(&Doc, &Doc) -> bool) -> Vec<Version> {
    found.sort_by_key(|v| std::cmp::Reverse((v.at, v.number)));
    let keep: Vec<bool> = (0..found.len())
        .map(|i| {
            found
                .get(i + 1)
                .is_none_or(|older| !same(&found[i].doc, &older.doc))
        })
        .collect();
    found
        .into_iter()
        .zip(keep)
        .filter_map(|(v, k)| k.then_some(v))
        .collect()
}
fn same_note(a: &Doc, b: &Doc) -> bool {
    ["title", "content"]
        .iter()
        .all(|k| words(a, k) == words(b, k))
}
fn same_file(a: &Doc, b: &Doc) -> bool {
    words(a, "content") == words(b, "content") && a.get("attachment") == b.get("attachment")
}
#[component]
pub fn History(
    coll: &'static str,
    id: String,
    space: Option<String>,
    onrestore: EventHandler<Doc>,
    onclose: EventHandler<()>,
) -> Element {
    let account = use_context::<Account>();
    let mut sources = use_signal(|| {
        // One shared later has its first versions among this account's own.
        let places = if space.is_some() {
            vec![space.clone(), None]
        } else {
            vec![None]
        };
        places
            .into_iter()
            .map(|space| Source {
                space,
                before: None,
                more: true,
            })
            .collect::<Vec<_>>()
    });
    let mut found = use_signal(Vec::<Version>::new);
    let mut failed = use_signal(|| false);
    let mut busy = use_signal(|| true);
    let mut picked = use_signal(|| 0);
    let load = use_callback(move |()| {
        let id = id.clone();
        spawn(async move {
            busy.set(true);
            failed.set(false);
            let mut asked = sources();
            for s in asked.iter_mut().filter(|s| s.more) {
                match account
                    .client()
                    .versions(coll, &id, s.space.as_deref(), s.before)
                    .await
                {
                    Ok((some, next)) => {
                        found.extend(some);
                        (s.before, s.more) = (next, next.is_some());
                    }
                    Err(_) => failed.set(true),
                }
            }
            sources.set(asked);
            busy.set(false);
        });
    });
    use_hook(|| load(()));
    let shown = told(
        found(),
        if coll == "notes" {
            same_note
        } else {
            same_file
        },
    );
    let more = sources().iter().any(|s| s.more);
    let now = picked().min(shown.len().saturating_sub(1));
    let chosen = shown.get(now).cloned();
    let writer = |v: &Version| {
        let client = account.client();
        let space = v
            .space
            .as_ref()
            .and_then(|s| client.spaces().into_iter().find(|x| x.id == *s))?;
        if client.uid().is_ok_and(|me| me == v.by) {
            Some(t("sharing.sen"))
        } else {
            space.members.into_iter().find(|m| m.0 == v.by).map(|m| m.1)
        }
    };
    let rows: Vec<(usize, String, String)> = shown
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let about: Vec<String> = (i == 0)
                .then(|| t("notes.simdiki_surum"))
                .into_iter()
                .chain(writer(v))
                .collect();
            (i, moment(v.at), about.join(" · "))
        })
        .collect();
    rsx! {
        Sheet { title: t("notes.duzenleme_gecmisi"), class: "wide-sheet", onclose,
            div { class: "versions",
                div { class: "version-list",
                    for (i, at, about) in rows { button { key: "{i}", r#type: "button", class: if i == now { "version on" } else { "version" }, aria_pressed: i == now, onclick: move |_| picked.set(i), b { "{at}" } small { "{about}" } } }
                    if busy() { p { class: "hint", role: "status", {t("admin.yukleniyor")} } }
                    else if failed() { p { class: "hint", role: "status", {t("notes.gecmis_acilamadi")} } button { class: "btn small", onclick: move |_| load(()), {t("notes.yeniden_dene")} } }
                    else if more { button { class: "btn small", onclick: move |_| load(()), {t("notes.daha_eski_surumler")} } }
                    else if shown.is_empty() { p { class: "hint", {t("notes.kayitli_surum_yok")} } }
                }
                div { class: "version-view",
                    if let Some(v) = chosen.clone() {
                        if coll == "notes" { h3 { {words(&v.doc, "title")} } Markdown { text: words(&v.doc, "content"), pictures: true } }
                        else if v.doc.get("attachment").is_some_and(|a| a.is_string()) { p { class: "pill", Icon { d: icon::CLIP } {words(&v.doc, "path")} } }
                        else { pre { {words(&v.doc, "content")} } }
                    }
                }
            }
            div { class: "row foot", span { class: "spacer" }
                button { class: "btn", onclick: move |_| onclose(()), {t("create.kapat")} }
                button { class: "btn primary", disabled: now == 0 || chosen.is_none(), onclick: move |_| if let Some(v) = chosen.clone() { onrestore(v.doc); onclose(()) }, {t("notes.bu_surume_don")} }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_what_was_written() {
        let v = |number: i64, title: &str, color: &str| Version {
            number,
            at: number,
            by: String::new(),
            space: None,
            doc: json!({"title": title, "color": color})
                .as_object()
                .unwrap()
                .clone(),
        };
        let list = told(
            vec![v(1, "a", ""), v(3, "b", "red"), v(2, "b", "")],
            same_note,
        );
        assert_eq!(list.iter().map(|v| v.number).collect::<Vec<_>>(), [2, 1]);
    }
}
