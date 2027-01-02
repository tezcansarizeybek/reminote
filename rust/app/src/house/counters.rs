//! Day counters: how long since a day, or until one, with the next round number coming up (web/src/counters.ts).
use super::{
    elapsed::{Alert, Kind, Milestone, Remind, alerts, next_milestone, read, span},
    expenses::Clock,
    stock::finds,
};
use crate::{
    amounts::{self, days_away, length},
    home::{Screen, use_add},
    language::{self, t, with, with_two},
    menu::{More, use_menu},
    plan::{
        dates::{local, today},
        items::{on, words},
    },
    platform,
    session::Account,
    ui::{
        Choice, DayField, Empty, Field, FormFoot, Icon, Sheet, Sign, Swatches, color_class, icon,
        read_time,
    },
};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::{Value, json};
use std::time::Duration;

const SIGNS: [&str; 12] = [
    "🎂", "💍", "❤️", "👶", "🏠", "✈️", "🎓", "💼", "🚭", "🏋️", "🎉", "🐶",
];
const REMINDS: [(Remind, &str); 6] = [
    (Remind::Never, "null"),
    (Remind::Before(0), "0"),
    (Remind::Before(1), "1"),
    (Remind::Before(3), "3"),
    (Remind::Before(7), "7"),
    (Remind::Daily, "daily"),
];

fn remind(c: &Doc) -> Remind {
    match c.get("remind") {
        Some(Value::String(s)) if s == "daily" => Remind::Daily,
        Some(Value::Number(n)) => REMINDS
            .iter()
            .map(|r| r.0)
            .find(|r| matches!(r, Remind::Before(d) if Some(*d) == n.as_i64()))
            .unwrap_or(Remind::Never),
        _ => Remind::Never,
    }
}
fn remind_label(r: Remind) -> String {
    match r {
        Remind::Never => t("tasks.hatirlatma_yok"),
        Remind::Daily => t("tasks.her_gun"),
        Remind::Before(0) => t("counters.gununde"),
        Remind::Before(d) => with("tasks.gun_once", d),
    }
}
fn remind_at(c: &Doc) -> NaiveTime {
    read_time(words(c, "remind_time")).unwrap_or(crate::plan::editor::MORNING)
}
pub fn at(c: &Doc) -> Option<NaiveDateTime> {
    read(words(c, "date"))
}
fn has_time(c: &Doc) -> bool {
    words(c, "date").contains('T')
}
fn date_text(c: &Doc, at: NaiveDateTime) -> String {
    let day = language::plain_day(at.date());
    if has_time(c) {
        format!("{day} {}", language::time(at.time()))
    } else {
        day
    }
}
fn milestone_text(m: &Milestone) -> String {
    let what = match m.kind {
        Kind::Days => with(
            "counters.n_gun_kilometre",
            amounts::number(m.n.into(), 0, 0),
        ),
        Kind::Months => with("counters.n_ay_kilometre", m.n),
        Kind::Years => with("counters.n_yil_donumu", m.n),
    };
    with_two("counters.kilometre_tasi_satiri", what, days_away(m.away))
}
/// Days to its next milestone, or to the day it counts down to.
fn soonest(c: &Doc, now: NaiveDateTime) -> i64 {
    let Some(at) = at(c) else { return i64::MAX };
    if at > now {
        (at.date() - now.date()).num_days()
    } else {
        next_milestone(at.date(), now.date()).map_or(i64::MAX, |m| m.away)
    }
}
/// The big number, which way it runs, and the same in other units.
pub fn reading(c: &Doc, at: NaiveDateTime, now: NaiveDateTime) -> (String, String, Vec<String>) {
    if !has_time(c) && at.date() == now.date() {
        return (t("tasks.bugun"), String::new(), vec![]);
    }
    let (s, ahead) = (span(at, now), at > now);
    let way = t(if ahead {
        "counters.kaldi"
    } else {
        "counters.gecti"
    });
    let some = |n: i64, unit: &str| (n > 0).then(|| length(n, unit));
    if s.all_days < 2 {
        let parts = [
            some(s.days * 24 + s.hours, "hour short"),
            Some(length(s.minutes, "minute short")),
            ahead.then(|| length(s.seconds, "second short")),
        ];
        return (
            parts.into_iter().flatten().collect::<Vec<_>>().join(" "),
            way,
            vec![],
        );
    }
    let mut lines = vec![];
    if s.years > 0 || s.months > 0 {
        lines.push(
            [
                some(s.years, "year long"),
                some(s.months, "month long"),
                some(s.days, "day long"),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
        );
    }
    if s.all_days >= 7 {
        lines.push(
            [
                some(s.all_days / 7, "week long"),
                some(s.all_days % 7, "day long"),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
        );
    }
    (length(s.all_days, "day long"), way, lines)
}
#[component]
pub fn Counters() -> Element {
    let account = use_context::<Account>();
    let query = use_context::<Screen>().query;
    let mut editing = use_signal(|| None::<Option<String>>);
    use_add(move || editing.set(Some(None)));
    let mut now = use_signal(|| Local::now().naive_local());
    use_future(move || async move {
        loop {
            platform::sleep(Duration::from_secs(1)).await;
            now.set(Local::now().naive_local());
        }
    });
    let mut list = account.records().records("counters");
    let nothing = list.is_empty();
    // The order only changes with the day.
    list.sort_by_cached_key(|c| {
        (
            !on(c, "pinned"),
            soonest(c, now()),
            words(c, "title").to_owned(),
        )
    });
    list.retain(|c| finds(&query(), words(c, "title")));
    rsx! {
        if list.is_empty() { Empty { d: icon::HOURGLASS, text: t(if nothing { "counters.henuz_sayac_yok" } else { "counters.eslesen_sayac_yok" }) } }
        div { class: "counter-grid",
            for c in list { Card { key: "{words(&c, \"id\")}", counter: c, now, onopen: move |id| editing.set(Some(Some(id))) } }
        }
        if let Some(id) = editing() { CounterEditor { id, onclose: move |_| editing.set(None) } }
    }
}
#[component]
fn Card(counter: Doc, now: ReadSignal<NaiveDateTime>, onopen: EventHandler<String>) -> Element {
    let c = counter;
    let Some(at) = at(&c) else { return rsx! {} };
    // Only redraws when what it says changes.
    let of = c.clone();
    let read = use_memo(use_reactive!(|of| reading(&of, at, now())));
    let today = use_memo(move || now().date());
    let ahead = use_memo(move || at > now());
    let (big, way, lines) = read();
    let next = (!ahead())
        .then(|| next_milestone(at.date(), today()))
        .flatten();
    let id = words(&c, "id").to_owned();
    let date = with(
        if ahead() {
            "counters.tarihine_kadar"
        } else {
            "counters.tarihinden_beri"
        },
        date_text(&c, at),
    );
    let edit = {
        let id = id.clone();
        use_callback(move |()| onopen(id.clone()))
    };
    let menu = use_menu("counters", id.clone(), edit, None);
    rsx! {
        article { class: format!("counter {}", color_class(words(&c, "color"))), tabindex: "0", oncontextmenu: menu, onclick: move |_| edit(()),
            div { class: "counter-head",
                if !words(&c, "emoji").is_empty() { span { class: "counter-emoji", {words(&c, "emoji")} } }
                h3 { class: "counter-title", {words(&c, "title")} }
                if remind(&c) != Remind::Never { span { class: "counter-bell", title: remind_label(remind(&c)), Icon { d: icon::BELL } } }
                if on(&c, "pinned") { span { class: "counter-pin", title: t("counters.sabitlendi"), Icon { d: icon::PIN } } }
                More { coll: "counters", id, onedit: edit }
            }
            div { class: "counter-live",
                div { class: "counter-big", span { class: "counter-number", "{big}" } " " span { class: "counter-dir", "{way}" } }
                if !lines.is_empty() { div { class: "counter-breakdown", for line in lines { span { "{line}" } } } }
                if let Some(m) = next { div { class: if m.away == 0 { "counter-milestone today" } else { "counter-milestone" }, Icon { d: icon::FLAG } span { {milestone_text(&m)} } } }
            }
            div { class: "counter-date", "{date}" }
        }
    }
}
#[component]
fn CounterEditor(id: Option<String>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let old = use_hook(|| {
        id.as_ref()
            .and_then(|id| account.client().record("counters", id))
            .unwrap_or_default()
    });
    let title = use_signal(|| words(&old, "title").to_owned());
    let sign = use_signal(|| words(&old, "emoji").to_owned());
    let color = use_signal(|| {
        Some(words(&old, "color"))
            .filter(|c| !c.is_empty())
            .unwrap_or("default")
            .to_owned()
    });
    let mut day = use_signal(|| at(&old).map_or_else(today, |a| a.date()));
    let time = use_signal(|| {
        at(&old)
            .filter(|_| has_time(&old))
            .map(|a| a.format("%H:%M").to_string())
            .unwrap_or_default()
    });
    let mut when = use_signal(|| remind(&old));
    let ring = use_signal(|| remind_at(&old).format("%H:%M").to_string());
    let mut pinned = use_signal(|| on(&old, "pinned"));
    let clock = move || {
        if time().trim().is_empty() {
            Some(None)
        } else {
            read_time(&time()).map(Some)
        }
    };
    let bad = title().trim().is_empty()
        || clock().is_none()
        || (when() != Remind::Never && read_time(&ring()).is_none());
    let moment = move || day().and_time(clock().flatten().unwrap_or_default());
    let ahead = moment() > Local::now().naive_local();
    let save = {
        let (id, old) = (id.clone(), old.clone());
        move |_| {
            let mut doc = id
                .as_ref()
                .and_then(|id| account.client().record("counters", id))
                .unwrap_or_else(|| old.clone());
            let date = match clock().flatten() {
                Some(time) => format!("{}T{}", day(), time.format("%H:%M")),
                None => day().to_string(),
            };
            let rings = match when() {
                Remind::Never => Value::Null,
                Remind::Daily => json!("daily"),
                Remind::Before(d) => json!(d),
            };
            for (key, value) in [
                ("title", json!(title().trim())),
                ("emoji", json!(sign().trim())),
                ("color", json!(color())),
                ("date", json!(date)),
                ("direction", json!(if ahead { "until" } else { "since" })),
                ("pinned", json!(pinned())),
                ("remind", rings),
                (
                    "remind_time",
                    json!(
                        read_time(&ring())
                            .map_or_else(|| "09:00".into(), |r| r.format("%H:%M").to_string())
                    ),
                ),
            ] {
                doc.insert(key.into(), value);
            }
            account.put("counters", doc);
            onclose(());
        }
    };
    let name = |r: Remind| {
        REMINDS
            .iter()
            .find(|x| x.0 == r)
            .map_or("null", |x| x.1)
            .to_owned()
    };
    rsx! {
        Sheet { title: t(if id.is_none() { "counters.yeni_sayac" } else { "counters.sayaci_duzenle" }), onclose,
            Field { label: t("counters.baslik"), value: title, hint: t("counters.orn_sigarayi_biraktim") }
            Sign { value: sign, signs: SIGNS.to_vec() }
            div { class: "fields",
                DayField { label: t("counters.tarih"), value: day(), onchoose: move |d: Option<NaiveDate>| day.set(d.unwrap_or_else(today)) }
                OptionalClock { value: time, bad: clock().is_none() }
            }
            p { class: "hint", role: "status", {days_away((day() - today()).num_days())} " · " {t(if ahead { "counters.geri_sayim_olarak_sayilir" } else { "counters.gecen_sure_olarak_sayilir" })} }
            div { class: "fields",
                Choice { label: t("tasks.hatirlatici"), value: name(when()), options: REMINDS.iter().map(|r| (r.1.to_owned(), remind_label(r.0))).collect::<Vec<_>>(),
                    onchoose: move |r: String| when.set(REMINDS.iter().find(|x| x.1 == r).map_or(Remind::Never, |x| x.0)) }
                if when() != Remind::Never { Clock { label: t("habits.saat"), value: ring } }
            }
            if matches!(when(), Remind::Before(_)) { p { class: "hint", {t("counters.hatirlatma_ipucu")} } }
            label { class: "check-row", input { r#type: "checkbox", checked: pinned(), oninput: move |_| pinned.toggle() } {t("counters.ana_sayfaya_sabitle")} }
            Swatches { value: color }
            FormFoot { bad, onsave: save, onclose, onremove: id.map(|id| EventHandler::new(move |()| account.remove("counters", &id))) }
        }
    }
}
#[component]
fn OptionalClock(value: Signal<String>, bad: bool) -> Element {
    rsx! {
        label { class: if bad { "choice bad" } else { "choice" }, span { {t("counters.saat_istege_bagli")} } input { r#type: "text", class: "time", value: "{value}", oninput: move |e| value.set(e.value()) } }
    }
}
/// When it rings, the web client's name for that, and what it says.
pub fn rings(c: &Doc, now: DateTime<Local>) -> Vec<(DateTime<Local>, String, String, String)> {
    let (Some(start), remind) = (at(c), remind(c)) else {
        return vec![];
    };
    let title = format!("{} {}", words(c, "emoji"), words(c, "title"))
        .trim()
        .to_owned();
    alerts(start.date(), remind, remind_at(c), now)
        .into_iter()
        .map(|(when, alert)| {
            let (kind, body) = match alert {
                Alert::Milestone(m) => ("milestone", milestone_text(&m)),
                Alert::Day => (
                    "day",
                    format!(
                        "{} · {}",
                        days_away((local(start).date_naive() - when.date_naive()).num_days()),
                        date_text(c, start)
                    ),
                ),
                Alert::Daily => (
                    "daily",
                    match (when.date_naive() - start.date()).num_days() {
                        0 => t("tasks.bugun"),
                        n => format!(
                            "{} {}",
                            length(n.abs(), "day long"),
                            t(if n > 0 {
                                "counters.gecti"
                            } else {
                                "counters.kaldi"
                            })
                        ),
                    },
                ),
            };
            (
                when,
                format!(
                    "counter:{}:{kind}:{}",
                    words(c, "id"),
                    when.timestamp_millis()
                ),
                title.clone(),
                body,
            )
        })
        .collect()
}
