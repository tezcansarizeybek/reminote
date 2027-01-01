//! Writing a to-do, or changing one.
use super::{
    dates::{Repeat, iso, local},
    items::{all_day, due, repeat, words},
};
use crate::{
    language::{t, with},
    session::Account,
    ui::{Choice, DayField, Sheet, read_time},
};
use chrono::{NaiveDate, NaiveTime};
use dioxus::prelude::*;
use reminote_client::{Doc, Place};
use serde_json::{Value, json};

/// What the editor has open.
#[derive(Clone, PartialEq)]
pub enum Open {
    New(Option<NaiveDate>),
    /// By its id.
    Task(String),
}
const MORNING: NaiveTime = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
/// Minutes before the due time.
const REMINDS: [Option<i64>; 9] = [
    None,
    Some(0),
    Some(10),
    Some(30),
    Some(60),
    Some(180),
    Some(1440),
    Some(2880),
    Some(10080),
];

pub fn repeat_label(r: Repeat) -> String {
    t(match r {
        Repeat::None => "tasks.tekrarlanmaz",
        Repeat::Daily => "tasks.her_gun",
        Repeat::Weekdays => "tasks.hafta_ici_her_gun",
        Repeat::Weekly => "tasks.her_hafta",
        Repeat::Monthly => "tasks.her_ay",
        Repeat::Yearly => "tasks.her_yil",
    })
}
fn remind_label(minutes: Option<i64>) -> String {
    match minutes {
        None => t("tasks.hatirlatma_yok"),
        Some(0) => t("tasks.zamaninda"),
        Some(m @ 1..60) => with("tasks.dakika_once", m),
        Some(m @ 60..1440) => with("tasks.saat_once", m / 60),
        Some(m) => with("tasks.gun_once", m / 1440),
    }
}
pub fn new_task(title: &str) -> Doc {
    let fields = json!({"kind": "todo", "title": title, "content": "", "is_done": false, "is_pinned": false, "due_at": null, "tags": [], "has_audio": false});
    fields.as_object().cloned().unwrap_or_default()
}
#[component]
pub fn Editor(open: Open, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let start = use_hook(|| match &open {
        Open::New(_) => new_task(""),
        Open::Task(id) => account
            .client()
            .record("notes", id)
            .unwrap_or_else(|| new_task("")),
    });
    let is_new = matches!(open, Open::New(_));
    let at = due(&start);
    let mut title = use_signal(|| words(&start, "title").to_owned());
    let mut content = use_signal(|| words(&start, "content").to_owned());
    let mut day = use_signal(|| match &open {
        Open::New(day) => *day,
        _ => at.map(|d| d.date_naive()),
    });
    let mut time = use_signal(|| at.map_or(MORNING, |d| d.time()).format("%H:%M").to_string());
    let mut again = use_signal(|| repeat(&start));
    let mut remind = use_signal(|| match start.get("remind") {
        Some(Value::Null) => None,
        v => Some(v.and_then(Value::as_i64).unwrap_or(0)),
    });
    // Its day is its date: a time would be made up.
    let (whole_day, occasion) = (
        all_day(&start),
        start.get("occasion").is_some_and(Value::is_object),
    );
    let bad_time = read_time(&time()).is_none();
    let id = words(&start, "id").to_owned();
    let save = {
        let start = start.clone();
        move |_| {
            let Some(at_time) = read_time(&time()) else {
                return;
            };
            if title().trim().is_empty() && content().trim().is_empty() {
                return;
            }
            // On top of the newest copy, and only what was changed here: another device may have changed the rest.
            let client = account.client();
            let mut doc = client
                .record("notes", words(&start, "id"))
                .unwrap_or_else(|| start.clone());
            let mut set = |key: &str, now: Value, before: Value| {
                if now != before {
                    doc.insert(key.into(), now);
                }
            };
            let of = |key: &str| start.get(key).cloned().unwrap_or(Value::Null);
            set("title", title().trim().into(), of("title"));
            set("content", content().into(), of("content"));
            set(
                "repeat",
                again().name().into(),
                repeat(&start).name().into(),
            );
            let reminds = start.get("remind").cloned().unwrap_or(json!(0));
            set("remind", json!(remind()), reminds);
            // Seconds that the field does not show stay as they were.
            let same = at.is_some_and(|d| {
                day() == Some(d.date_naive())
                    && d.format("%H:%M").to_string() == at_time.format("%H:%M").to_string()
            });
            if !same {
                set(
                    "due_at",
                    day().map_or(Value::Null, |d| iso(local(d.and_time(at_time))).into()),
                    of("due_at"),
                );
            }
            let place = doc
                .get("_space")
                .and_then(Value::as_str)
                .map_or(Place::Private, |s| Place::Space(s.into()));
            account.save("notes", doc, &place);
            onclose(());
        }
    };
    rsx! {
        Sheet { title: t(if is_new { "shortcuts.yeni_gorev" } else { "notes.gorev" }), onclose,
            label { class: "field", {t("planning.baslik")}
                input { r#type: "text", value: "{title}", disabled: occasion,
                    onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                    oninput: move |e| title.set(e.value()) }
            }
            label { class: "field", {t("planning.aciklama")}
                textarea { rows: "5", value: "{content}", oninput: move |e| content.set(e.value()) }
            }
            if !occasion {
                div { class: "fields",
                    DayField { label: t("tasks.son_tarih"), value: day(), onchoose: move |d| day.set(d) }
                    if day().is_some() && !whole_day {
                        label { class: if bad_time { "choice bad" } else { "choice" }, span { {t("habits.saat")} }
                            input { r#type: "text", class: "time", value: "{time}", oninput: move |e| time.set(e.value()) }
                        }
                    }
                }
            }
            if day().is_some() {
                div { class: "fields",
                    if !occasion {
                        Choice { label: t("tasks.tekrar"), value: again().name(), options: Repeat::ALL.iter().map(|r| (r.name().to_owned(), repeat_label(*r))).collect::<Vec<_>>(),
                            onchoose: move |r: String| again.set(Repeat::read(&r)) }
                    }
                    Choice { label: t("tasks.hatirlatici"), value: json!(remind()).to_string(), options: REMINDS.iter().map(|m| (json!(m).to_string(), remind_label(*m))).collect::<Vec<_>>(),
                        onchoose: move |m: String| remind.set(m.parse().ok()) }
                }
            }
            div { class: "row foot",
                if !is_new {
                    button { class: "btn danger", r#type: "button", onclick: move |_| { account.remove("notes", &id); onclose(()); }, {t("notes.sil")} }
                }
                span { class: "spacer" }
                button { class: "btn", r#type: "button", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                button { class: "btn primary", r#type: "button", disabled: bad_time, onclick: save, {t("ai.kaydet")} }
            }
        }
    }
}
