//! Writing a to-do, or changing one.
use super::{
    dates::{Repeat, iso, local},
    items::{all_day, due, repeat, words},
};
use crate::{
    comments::Comments,
    house::stock::space,
    language::{t, with},
    rich::{Bar, RichText, use_hand},
    session::Account,
    ui::{Choice, DayField, Line, Sheet, Who, read_time},
};
use chrono::{DateTime, Local, NaiveDate, NaiveTime, Timelike};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::{Value, json};

/// What the editor has open.
#[derive(Clone, Debug, PartialEq)]
pub enum Open {
    New(Option<NaiveDate>),
    /// A note that is no to-do, by its id.
    Note(String),
    NewNote {
        title: String,
        content: String,
        folder: String,
        tags: Vec<String>,
    },
    /// A new special day.
    Occasion,
    /// By its id.
    Task(String),
    /// A card of a board, by its id.
    Card(String),
}
impl Open {
    /// A note with nothing in it yet.
    pub fn empty() -> Self {
        Self::note_in(String::new())
    }
    pub fn note_in(folder: String) -> Self {
        Self::NewNote {
            title: String::new(),
            content: String::new(),
            folder,
            tags: vec![],
        }
    }
}
pub const MORNING: NaiveTime = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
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
/// A day, and the time on it.
#[component]
pub fn When(
    day: Signal<Option<NaiveDate>>,
    time: Signal<String>,
    #[props(default)] whole_day: bool,
) -> Element {
    let bad = read_time(&time()).is_none();
    rsx! {
        div { class: "fields",
            DayField { label: t("tasks.son_tarih"), value: day(), onchoose: move |d| day.set(d) }
            if day().is_some() && !whole_day {
                label { class: if bad { "choice bad" } else { "choice" }, span { {t("habits.saat")} }
                    input { r#type: "text", class: "time", value: "{time}", oninput: move |e| time.set(e.value()) }
                }
            }
        }
    }
}
/// The due time to store, or None when it is as it was: seconds that are not shown stay.
pub fn due_change(
    before: Option<DateTime<Local>>,
    day: Option<NaiveDate>,
    time: NaiveTime,
) -> Option<Value> {
    let shown = |t: NaiveTime| (t.hour(), t.minute());
    let same = match (before, day) {
        (Some(b), Some(d)) => b.date_naive() == d && shown(b.time()) == shown(time),
        (b, d) => b.is_none() && d.is_none(),
    };
    (!same).then(|| day.map_or(Value::Null, |d| iso(local(d.and_time(time))).into()))
}
#[component]
pub fn Remind(value: Signal<Option<i64>>) -> Element {
    let options: Vec<_> = REMINDS
        .iter()
        .map(|m| (json!(m).to_string(), remind_label(*m)))
        .collect();
    rsx! { Choice { label: t("tasks.hatirlatici"), value: json!(value()).to_string(), options, onchoose: move |m: String| value.set(m.parse().ok()) } }
}
/// What a record says about reminding: without a word it is at the due time.
pub fn reminds(d: &Doc) -> Option<i64> {
    match d.get("remind") {
        Some(Value::Null) => None,
        v => Some(v.and_then(Value::as_i64).filter(|m| *m >= 0).unwrap_or(0)),
    }
}
#[component]
pub fn Editor(open: Open, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let start = use_hook(|| match &open {
        Open::Task(id) => account
            .client()
            .record("notes", id)
            .unwrap_or_else(|| new_task("")),
        _ => new_task(""),
    });
    let is_new = matches!(open, Open::New(_));
    let at = due(&start);
    let mut title = use_signal(|| words(&start, "title").to_owned());
    let content = use_signal(|| words(&start, "content").to_owned());
    let day = use_signal(|| match &open {
        Open::New(day) => *day,
        _ => at.map(|d| d.date_naive()),
    });
    let time = use_signal(|| at.map_or(MORNING, |d| d.time()).format("%H:%M").to_string());
    let mut again = use_signal(|| repeat(&start));
    let remind = use_signal(|| reminds(&start));
    let mut folder = use_signal(|| words(&start, "folder").to_owned());
    // Its day is its date: a time would be made up.
    let (whole_day, occasion) = (
        all_day(&start),
        start.get("occasion").is_some_and(Value::is_object),
    );
    let bad_time = read_time(&time()).is_none();
    let id = words(&start, "id").to_owned();
    let who = use_signal(|| {
        if is_new {
            account.place("notes")
        } else {
            space(&start)
        }
    });
    let hand = use_hand(who);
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
            set(
                "folder",
                folder().trim().into(),
                words(&start, "folder").into(),
            );
            if let Some(at_time) = due_change(at, day(), at_time) {
                set("due_at", at_time, of("due_at"));
            }
            account.put_in("notes", doc, who());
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
            p { class: "opts-label", {t("planning.aciklama")} }
            div { class: "rich small-rich", Bar { hand } RichText { text: content, label: t("notes.metin"), hand, oninput: |_| () } }
            if !occasion {
                When { day, time, whole_day }
            }
            if day().is_some() {
                div { class: "fields",
                    if !occasion {
                        Choice { label: t("tasks.tekrar"), value: again().name(), options: Repeat::ALL.iter().map(|r| (r.name().to_owned(), repeat_label(*r))).collect::<Vec<_>>(),
                            onchoose: move |r: String| again.set(Repeat::read(&r)) }
                    }
                    Remind { value: remind }
                }
            }
            if !occasion && !words(&start, "folder").starts_with('@') {
                label { class: "field", {t("folders.klasor")} Line { value: folder(), hint: t("folders.ornek_is"), oninput: move |v| folder.set(v) } }
            }
            Who { coll: "notes", value: who }
            if !is_new { Comments { on: "notes", id: id.clone(), space: words(&start, "_space").to_owned() } }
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
