//! Writing a card of a board, and the small marks a card carries.
use super::{
    board::milestones,
    editor::{MORNING, Remind, When, due_change, reminds},
    items::{assignees, due, noon, on, overdue, plan_done, running, spent, toggle_timer, words},
};
use crate::{
    comments::Comments,
    language::{self, t, with, with_two},
    rich::{Bar, RichText, use_hand},
    session::Account,
    ui::{Ask, Choice, Icon, Sheet, icon, read_time},
};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::{Value, json};

pub const PRIORITIES: [(&str, &str, &str); 4] = [
    ("low", "tasks.dusuk", "#64748b"),
    ("normal", "tasks.normal", "#2563eb"),
    ("high", "tasks.yuksek", "#ea580c"),
    ("urgent", "tasks.acil", "#dc2626"),
];
const HARD: [&str; 3] = ["tasks.kolay", "tasks.orta", "tasks.zor"];

pub fn priority(card: &Doc) -> &'static str {
    PRIORITIES
        .iter()
        .find(|p| p.0 == words(card, "priority"))
        .map_or("normal", |p| p.0)
}
/// "1 sa 30 dk"
pub fn duration(minutes: f64) -> String {
    let all = minutes.max(0.).round() as i64;
    match (all / 60, all % 60) {
        (0, m) => with("tasks.dk", m),
        (h, 0) => with("tasks.sa", h),
        (h, m) => with_two("tasks.sa_dk", h, m),
    }
}
/// Cards and milestones without a time are stored at noon: late only once the day is over.
pub fn late(p: &Doc) -> bool {
    !on(p, "done") && due(p).is_some_and(|d| overdue(d, noon(d)))
}
#[component]
pub fn Due(plan: Doc) -> Element {
    let Some(at) = due(&plan) else { return rsx! {} };
    let day = language::short_day(at.date_naive());
    let text = if noon(at) {
        day
    } else {
        format!("{day} {}", language::time(at.time()))
    };
    rsx! { span { class: if late(&plan) { "due late" } else { "due" }, Icon { d: icon::BELL } "{text}" } }
}
#[component]
pub fn Priority(card: Doc) -> Element {
    let Some((_, label, color)) = PRIORITIES
        .iter()
        .find(|p| p.0 == priority(&card) && p.0 != "normal")
    else {
        return rsx! {};
    };
    rsx! { span { class: "pill prio", style: "--c:{color}", Icon { d: icon::FLAG } {t(label)} } }
}
#[component]
pub fn Hard(card: Doc) -> Element {
    let Some(n @ 1..=3) = card
        .get("difficulty")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
    else {
        return rsx! {};
    };
    rsx! { span { class: "pill diff", title: t(HARD[n - 1]), {"●".repeat(n)} {"○".repeat(3 - n)} } }
}
#[component]
pub fn Time(card: Doc) -> Element {
    let (estimate, used) = (
        card.get("estimate_min")
            .and_then(Value::as_f64)
            .unwrap_or_default(),
        spent(&card),
    );
    if estimate <= 0. && used <= 0. && !running(&card) {
        return rsx! {};
    }
    let text = if estimate > 0. {
        format!("{} / {}", duration(used), duration(estimate))
    } else {
        duration(used)
    };
    let class = match (running(&card), estimate > 0. && used > estimate) {
        (true, _) => "pill time running",
        (_, true) => "pill time over",
        _ => "pill time",
    };
    rsx! { span { class, Icon { d: icon::TIMER } "{text}" } }
}
fn initials(email: &str) -> String {
    let name = email.split('@').next().unwrap_or_default();
    let letters = name
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|w| w.chars().next())
        .take(2);
    Some(letters.flat_map(char::to_uppercase).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "?".into())
}
/// Everyone on a card: three at most, then "+n".
#[component]
pub fn People(people: Vec<(String, String)>, me: String) -> Element {
    let more = people.len().saturating_sub(3);
    rsx! {
        if !people.is_empty() {
            span { class: "avatars",
                for (uid, email) in people.into_iter().take(3) {
                    span { key: "{uid}", class: if uid == me { "avatar me" } else { "avatar" }, title: with("tasks.atanan", &email), {initials(&email)} }
                }
                if more > 0 { span { class: "avatar more", "+{more}" } }
            }
        }
    }
}
/// Whether I may hand out a board's cards: always on a private one, else only its maker.
pub fn can_assign(board: &Doc, me: &str) -> bool {
    words(board, "_space").is_empty()
        || words(board, "owner").is_empty()
        || words(board, "owner") == me
}
#[component]
pub fn CardEditor(id: String, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let (card, plans) = use_hook(|| {
        (
            account.client().record("plans", &id).unwrap_or_default(),
            account.client().records("plans"),
        )
    });
    let me = account.client().uid().unwrap_or_default();
    let board = plans
        .iter()
        .find(|p| words(p, "id") == words(&card, "board_id"))
        .cloned()
        .unwrap_or_default();
    let columns: Vec<_> = milestones(&plans, words(&board, "id"))
        .iter()
        .map(|m| (words(m, "id").to_owned(), words(m, "title").to_owned()))
        .collect();
    // Someone who left the space stays listed until they are unticked.
    let before = assignees(&card);
    let space = account
        .client()
        .spaces()
        .into_iter()
        .find(|s| s.id == words(&card, "_space"));
    let shared = space.is_some();
    let mut people = space.map(|s| s.members).unwrap_or_default();
    people.extend(
        before
            .iter()
            .filter(|b| !people.iter().any(|p| p.0 == b.0))
            .cloned()
            .collect::<Vec<_>>(),
    );

    let at = due(&card);
    let mut title = use_signal(|| words(&card, "title").to_owned());
    let content = use_signal(|| words(&card, "content").to_owned());
    let hand = use_hand(use_signal(|| crate::house::stock::space(&card)));
    let mut done = use_signal(|| on(&card, "done"));
    let mut column = use_signal(|| words(&card, "milestone_id").to_owned());
    let day = use_signal(|| at.map(|d| d.date_naive()));
    let time = use_signal(|| at.map_or(MORNING, |d| d.time()).format("%H:%M").to_string());
    let remind = use_signal(|| reminds(&card));
    let mut level = use_signal(|| priority(&card).to_owned());
    let mut hard = use_signal(|| card.get("difficulty").and_then(Value::as_u64).unwrap_or(0));
    let hours = card
        .get("estimate_min")
        .and_then(Value::as_f64)
        .filter(|m| *m > 0.)
        .map(|m| (m / 60.).to_string());
    let mut estimate = use_signal(|| hours.unwrap_or_default());
    let mut chosen = use_signal(|| before.clone());
    let mut timer = use_signal(|| card.clone());
    let mut asked = use_signal(|| false);
    let hours = move || match estimate().trim().replace(',', ".") {
        none if none.is_empty() => Some(0.),
        text => text
            .parse::<f64>()
            .ok()
            .filter(|h| (0. ..10_000.).contains(h)),
    };
    let bad = read_time(&time()).is_none() || hours().is_none();
    let save = {
        let (card, before, me) = (card.clone(), before.clone(), me.clone());
        move |_| {
            let (Some(at_time), Some(hours)) = (read_time(&time()), hours()) else {
                return;
            };
            // On top of the newest copy, and only what was changed here.
            let mut doc = account
                .client()
                .record("plans", words(&card, "id"))
                .unwrap_or_else(|| card.clone());
            let of = |key: &str| card.get(key).cloned().unwrap_or(Value::Null);
            let mut set = |key: &str, now: Value, was: Value| {
                if now != was {
                    doc.insert(key.into(), now);
                }
            };
            if !title().trim().is_empty() {
                set("title", title().trim().into(), of("title"));
            }
            set("content", content().into(), words(&card, "content").into());
            if let Some(due) = due_change(at, day(), at_time) {
                set("due_at", due, of("due_at"));
            }
            set("remind", json!(remind()), json!(reminds(&card)));
            set("priority", level().into(), priority(&card).into());
            set(
                "difficulty",
                if hard() == 0 {
                    Value::Null
                } else {
                    hard().into()
                },
                of("difficulty"),
            );
            let minutes = (hours * 60.).round() as i64;
            set(
                "estimate_min",
                if minutes == 0 {
                    Value::Null
                } else {
                    minutes.into()
                },
                of("estimate_min"),
            );
            set(
                "spent_min",
                timer().get("spent_min").cloned().unwrap_or(json!(0)),
                card.get("spent_min").cloned().unwrap_or(json!(0)),
            );
            set(
                "timer_started",
                timer().get("timer_started").cloned().unwrap_or(Value::Null),
                of("timer_started"),
            );
            if column() != words(&card, "milestone_id") {
                set("milestone_id", column().into(), Value::Null);
                doc.remove("position");
            }
            let new: Vec<String> = chosen()
                .iter()
                .filter(|c| !before.contains(c))
                .map(|c| c.0.clone())
                .filter(|c| *c != me)
                .collect();
            if chosen() != before {
                let list: Vec<Value> = chosen()
                    .iter()
                    .map(|(uid, email)| json!({"uid": uid, "email": email}))
                    .collect();
                doc.insert("assignees".into(), list.into());
                doc.insert("assignee".into(), Value::Null);
                doc.insert("assignee_email".into(), Value::Null);
                if !new.is_empty() {
                    doc.insert("assigned_by".into(), me.clone().into());
                }
            }
            if done() != on(&card, "done") {
                doc = plan_done(doc, done());
            }
            if account.put("plans", doc) {
                account.tell("assigned", words(&card, "_space"), new);
            }
            onclose(());
        }
    };
    let ticking = running(&timer());
    rsx! {
        Sheet { title: t("notes.gorev"), onclose,
            label { class: "check-row", input { r#type: "checkbox", checked: done(), oninput: move |_| done.toggle() } {t("planning.tamamlandi")} }
            label { class: "field", {t("planning.baslik")} input { r#type: "text", value: "{title}", oninput: move |e| title.set(e.value()) } }
            p { class: "opts-label", {t("planning.aciklama")} }
            div { class: "rich small-rich", Bar { hand } RichText { text: content, label: t("planning.aciklama"), hand, oninput: |_| () } }
            When { day, time }
            div { class: "fields",
                Choice { label: t("planning.kilometre_tasi"), value: column(), options: columns, onchoose: move |c| column.set(c) }
                Choice { label: t("tasks.oncelik"), value: level(), options: PRIORITIES.iter().map(|p| (p.0.to_owned(), t(p.1))).collect::<Vec<_>>(), onchoose: move |p| level.set(p) }
                Choice { label: t("tasks.zorluk"), value: hard().to_string(), options: std::iter::once(("0".to_owned(), "—".to_owned())).chain((1..=3).map(|n| (n.to_string(), t(HARD[n - 1])))).collect::<Vec<_>>(),
                    onchoose: move |n: String| hard.set(n.parse().unwrap_or(0)) }
                if day().is_some() { Remind { value: remind } }
            }
            div { class: "fields",
                label { class: if hours().is_none() { "choice bad" } else { "choice" }, span { {t("tasks.tahmini_sure_saat")} } input { r#type: "text", value: "{estimate}", oninput: move |e| estimate.set(e.value()) } }
                div { class: "choice", span { {t("tasks.harcanan_sure")} }
                    button { class: "btn", r#type: "button", onclick: move |_| { let next = toggle_timer(timer()); timer.set(next) },
                        Icon { d: if ticking { icon::STOP } else { icon::PLAY } } {duration(spent(&timer()))} " · " {t(if ticking { "tasks.durdur" } else { "tasks.baslat" })}
                    }
                }
            }
            if shared {
                p { class: "opts-label", {t("tasks.atanan_kisiler")} }
                div { class: "people",
                    for (uid, email) in people {
                        label { key: "{uid}", class: if chosen().iter().any(|c| c.0 == uid) { "person-chip on" } else { "person-chip" },
                            input { r#type: "checkbox", checked: chosen().iter().any(|c| c.0 == uid), disabled: !can_assign(&board, &me),
                                oninput: {
                                    let person = (uid.clone(), email.clone());
                                    move |_| {
                                        let mut list = chosen();
                                        let all = list.len();
                                        list.retain(|c| c.0 != person.0);
                                        if list.len() == all {
                                            list.push(person.clone());
                                        }
                                        chosen.set(list);
                                    }
                                }
                            }
                            People { people: vec![(uid.clone(), email.clone())], me: me.clone() }
                            span { "{email}" if uid == me { " (" {t("sharing.sen")} ")" } }
                        }
                    }
                }
                if !can_assign(&board, &me) { p { class: "hint", {t("tasks.yalnizca_pano_sahibi_atayabilir")} } }
            }
            Comments { on: "plans", id: id.clone(), space: words(&card, "_space").to_owned() }
            div { class: "row foot",
                button { class: "btn danger", r#type: "button", onclick: move |_| asked.set(true), {t("notes.sil")} }
                span { class: "spacer" }
                button { class: "btn", r#type: "button", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                button { class: "btn primary", r#type: "button", disabled: bad, onclick: save, {t("ai.kaydet")} }
            }
            if asked() {
                Ask { text: t("ui.silinsin_mi"), yes: t("notes.sil"), onanswer: move |yes| { asked.set(false); if yes { account.remove("plans", &id); onclose(()) } } }
            }
        }
    }
}
