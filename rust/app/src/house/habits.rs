//! Habits: a big check for today, streaks, and a small map of the last weeks where any past day can be ticked
//! (web/src/habits.ts).
use super::{
    expenses::Clock,
    habit::{Habit, Schedule, clock, spread},
    stock::finds,
};
use crate::{
    amounts,
    home::{Screen, use_add},
    language::{self, t, with, with_two},
    menu::{More, use_menu},
    plan::{
        dates::{add, start_of_week, today},
        items::words,
    },
    session::Account,
    ui::{
        Choice, Empty, Field, FormFoot, Icon, Sheet, Sign, Swatches, color_class, icon, read_time,
    },
};
use chrono::{NaiveDate, Weekday};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::{Value, json};

const WEEKS: i64 = 16;
const SIGNS: [&str; 12] = [
    "💧", "🏃", "📚", "🧘", "💊", "🥗", "😴", "✍️", "🦷", "🚶", "🎸", "🧹",
];

fn all(docs: Vec<Doc>) -> Vec<Habit> {
    let mut list: Vec<Habit> = docs.into_iter().map(Habit).collect();
    let order = |h: &Habit| h.0.get("order").and_then(Value::as_f64).unwrap_or_default();
    list.sort_by(|a, b| {
        order(a)
            .total_cmp(&order(b))
            .then_with(|| words(&a.0, "created_at").cmp(words(&b.0, "created_at")))
    });
    list
}
/// Monday first, with the number a record keeps for it (Sunday is 0).
fn weekdays() -> Vec<(u32, String)> {
    let monday = start_of_week(today(), Weekday::Mon);
    (0..7)
        .map(|n| ((n as u32 + 1) % 7, language::weekday(add(monday, n))))
        .collect()
}
fn schedule_text(h: &Habit) -> String {
    match h.schedule() {
        Schedule::Daily => t("habits.her_gun"),
        Schedule::Weekly => with("habits.haftada_n_gun", h.times()),
        Schedule::Weekdays => {
            let days = h.days();
            let names: Vec<String> = weekdays()
                .into_iter()
                .filter(|d| days.contains(&d.0))
                .map(|d| d.1)
                .collect();
            if names.is_empty() {
                t("habits.gun_secilmedi")
            } else {
                names.join(", ")
            }
        }
    }
}
fn ring_text(h: &Habit) -> String {
    match h.rings()[..] {
        [] => String::new(),
        [one] => clock(one),
        [first, .., last] => format!("{}–{} · {}×", clock(first), clock(last), h.rings().len()),
    }
}
/// The newest copy with another count; says so when that was the last of today's.
pub fn set_count(account: Account, id: &str, day: NaiveDate, change: impl FnOnce(&Habit) -> i64) {
    let Some(h) = account.client().record("habits", id).map(Habit) else {
        return;
    };
    let n = change(&h);
    let more = n > h.count(day);
    let finished = |list: &[Habit]| {
        let mut due = list
            .iter()
            .filter(|h| !h.archived() && h.is_due(today()))
            .peekable();
        due.peek().is_some() && due.all(|h| h.is_done(today()))
    };
    let before = finished(&all(account.client().records("habits")));
    if account.put("habits", h.with_count(day, n))
        && more
        && day == today()
        && !before
        && finished(&all(account.client().records("habits")))
    {
        account.say(t("habits.bugunun_hepsi_tamam"));
    }
}
#[component]
pub fn Habits() -> Element {
    let account = use_context::<Account>();
    let query = use_context::<Screen>().query;
    let mut editing = use_signal(|| None::<Option<String>>);
    use_add(move || editing.set(Some(None)));
    let mut archive = use_signal(|| false);
    let list = all(account.records().records("habits"));
    let day = today();
    let due: Vec<&Habit> = list
        .iter()
        .filter(|h| !h.archived() && h.is_due(day))
        .collect();
    let (done, total) = (due.iter().filter(|h| h.is_done(day)).count(), due.len());
    let shown: Vec<Habit> = list
        .iter()
        .filter(|h| finds(&query(), words(&h.0, "name")))
        .cloned()
        .collect();
    let (archived, active): (Vec<Habit>, Vec<Habit>) =
        shown.iter().cloned().partition(Habit::archived);
    let (now, free): (Vec<Habit>, Vec<Habit>) = active.into_iter().partition(|h| h.is_due(day));
    rsx! {
        if total > 0 {
            div { class: if done == total { "habit-today complete" } else { "habit-today" }, role: "status",
                div { class: "habit-today-text", b { {t("tasks.bugun")} } span { {if done == total { t("habits.bugunun_hepsi_tamam") } else { with_two("habits.n_tamamlandi", done, total) }} } }
                div { class: "habit-bar", span { style: "width:{done * 100 / total}%" } }
            }
        }
        if list.is_empty() { Empty { d: icon::HABIT, text: t("habits.henuz_aliskanlik_yok") } }
        else if shown.is_empty() { Empty { d: icon::HABIT, text: t("habits.eslesen_aliskanlik_yok") } }
        for (title, list) in [("habits.bugun_yapilacaklar", now), ("habits.bugun_serbest", free)] {
            if !list.is_empty() {
                h3 { class: "section-title", {t(title)} " " span { "{list.len()}" } }
                div { class: "habit-list", for h in list { Card { key: "{words(&h.0, \"id\")}", habit: h, onopen: move |id| editing.set(Some(Some(id))) } } }
            }
        }
        if !archived.is_empty() {
            button { class: "link archive", aria_expanded: archive(), onclick: move |_| archive.toggle(), {t("habits.arsiv")} " " "{archived.len()}" }
            if archive() { div { class: "habit-list", for h in archived { Card { key: "{words(&h.0, \"id\")}", habit: h, onopen: move |id| editing.set(Some(Some(id))) } } } }
        }
        if let Some(id) = editing() { HabitEditor { id, onclose: move |_| editing.set(None) } }
    }
}
/// How much of a day is done, as a ring of a hundred units round the check.
#[component]
fn Ring(share: f64) -> Element {
    let length = share.clamp(0., 1.) * 100.53;
    let circle = "M18 2a16 16 0 0 1 0 32a16 16 0 0 1 0-32";
    rsx! {
        svg { class: "habit-ring rest", view_box: "0 0 36 36", width: "60", height: "60", fill: "none", stroke: "currentColor", stroke_width: "3", "aria-hidden": "true", path { d: circle } }
        if share > 0. {
            svg { class: "habit-ring full", view_box: "0 0 36 36", width: "60", height: "60", fill: "none", stroke: "currentColor", stroke_width: "3", stroke_linecap: "round", "aria-hidden": "true",
                path { d: circle, stroke_dasharray: "{length:.2} 101" }
            }
        }
    }
}
#[component]
fn Card(habit: Habit, onopen: EventHandler<String>) -> Element {
    let account = use_context::<Account>();
    let (h, day) = (habit, today());
    let id = words(&h.0, "id").to_owned();
    let (n, goal, done, archived) = (h.count(day), h.target(), h.is_done(day), h.archived());
    let (name, sign) = (
        words(&h.0, "name").to_owned(),
        words(&h.0, "emoji").to_owned(),
    );
    let (streak, best) = h.streaks(day);
    let unit = if h.schedule() == Schedule::Weekly {
        "week short"
    } else {
        "day short"
    };
    let rate = h.kept(day, 30).map_or_else(
        || "—".into(),
        |k| amounts::percent((k * 100.).round() as i64),
    );
    let first = add(start_of_week(day, Weekday::Mon), -7 * (WEEKS - 1));
    let state = |h: &Habit, d: NaiveDate| {
        if goal > 1 {
            format!("{}/{goal}", h.count(d))
        } else {
            t(if h.is_done(d) {
                "habits.yapildi"
            } else {
                "habits.yapilmadi"
            })
        }
    };
    let cell = |d: NaiveDate| {
        let mut class = format!("hm-cell l{}", h.level(d));
        for (is, name) in [
            (
                h.schedule() != Schedule::Weekly && !h.is_scheduled(d),
                " off",
            ),
            (
                h.count(d) == 0 && h.since().is_some_and(|s| d < s),
                " before",
            ),
            (d == day, " today"),
        ] {
            if is {
                class += name;
            }
        }
        class
    };
    let check = {
        let id = id.clone();
        move |_| {
            set_count(account, &id, day, |h| {
                let (n, goal) = (h.count(day), h.target());
                if goal == 1 {
                    i64::from(n == 0)
                } else {
                    (n + 1).min(goal)
                }
            })
        }
    };
    let less = {
        let id = id.clone();
        move |_| set_count(account, &id, day, |h| h.count(day) - 1)
    };
    let edit = {
        let id = id.clone();
        use_callback(move |()| onopen(id.clone()))
    };
    let menu = use_menu("habits", id.clone(), edit, None);
    let more = id.clone();
    rsx! {
        article { class: format!("habit {}{}{}", color_class(words(&h.0, "color")), if done { " is-done" } else { "" }, if archived { " archived" } else { "" }), oncontextmenu: menu,
            button { class: if done { "habit-check done" } else { "habit-check" }, disabled: archived, aria_pressed: done, aria_label: format!("{name}: {}", state(&h, day)), onclick: check,
                Ring { share: n as f64 / goal as f64 }
                span { class: "habit-check-face", if done { Icon { d: icon::CHECK } } else if sign.is_empty() { Icon { d: icon::HABIT } } else { "{sign}" } }
                if goal > 1 { span { class: "habit-check-count", "{n}/{goal}" } }
            }
            div { class: "habit-main",
                button { class: "link title", onclick: move |_| edit(()), if !sign.is_empty() { "{sign} " } "{name}" }
                div { class: "habit-sub", {schedule_text(&h)} if goal > 1 { " · " {with("habits.gunde_n", goal)} } if !h.rings().is_empty() { " · " Icon { d: icon::BELL } {ring_text(&h)} } }
                div { class: "habit-stats",
                    span { class: if streak > 0 { "habit-stat streak hot" } else { "habit-stat streak" }, title: t("habits.seri"), Icon { d: icon::FLAME } {amounts::length(streak, unit)} }
                    span { class: "habit-stat", title: t("habits.en_iyi_seri"), {with("habits.en_iyi", amounts::length(best, unit))} }
                    span { class: "habit-stat", title: t("habits.son_30_gun_tamamlama"), {with("habits.son_30_gun", rate)} }
                    if n > 0 && goal > 1 && !archived { button { class: "habit-stat", title: t("habits.bugunu_geri_al"), aria_label: t("habits.bugunu_geri_al"), onclick: less, "−1" } }
                }
            }
            More { coll: "habits", id: more, onedit: edit }
            div { class: "habit-heat", role: "group", aria_label: with("habits.son_haftalar", WEEKS),
                for d in (0..WEEKS * 7).map(|i| add(first, i)) {
                    if d > day { span { key: "{d}", class: "hm-cell future" } }
                    else {
                        button { key: "{d}", class: cell(d), disabled: archived, title: format!("{} · {}", language::short_day(d), state(&h, d)), aria_label: format!("{}: {}", language::short_day(d), state(&h, d)),
                            onclick: { let id = id.clone(); move |_| set_count(account, &id, d, |h| if h.is_done(d) { 0 } else { h.target() }) } }
                    }
                }
            }
        }
    }
}
#[component]
fn HabitEditor(id: Option<String>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let old = use_hook(|| {
        Habit(
            id.as_ref()
                .and_then(|id| account.client().record("habits", id))
                .unwrap_or_default(),
        )
    });
    let is_new = id.is_none();
    let word = |key: &str, otherwise: &str| {
        Some(words(&old.0, key))
            .filter(|w| !w.is_empty())
            .unwrap_or(otherwise)
            .to_owned()
    };
    let name = use_signal(|| word("name", ""));
    let sign = use_signal(|| word("emoji", ""));
    let color = use_signal(|| word("color", "default"));
    let mut schedule = use_signal(|| word("schedule", "daily"));
    let mut days = use_signal(|| {
        if old.schedule() == Schedule::Weekdays {
            old.days()
        } else {
            vec![1, 2, 3, 4, 5]
        }
    });
    let times = use_signal(|| old.times().to_string());
    let target = use_signal(|| old.target().to_string());
    let mut mode = use_signal(|| {
        match (word("remind_at", ""), word("remind_until", "")) {
            (at, _) if at.is_empty() => "none",
            (_, until) if until.is_empty() => "once",
            _ => "spread",
        }
        .to_owned()
    });
    let from = use_signal(|| word("remind_at", "09:00"));
    let until = use_signal(|| word("remind_until", "21:00"));
    let whole = |text: String, most: i64| {
        text.trim()
            .parse::<i64>()
            .ok()
            .filter(|n| (1..=most).contains(n))
    };
    let time = |text: String| read_time(&text).map(|t| t.format("%H:%M").to_string());
    let goal = whole(target(), 999);
    let rings = spread(
        &time(from()).unwrap_or_default(),
        &time(until()).unwrap_or_default(),
        goal.unwrap_or(1).max(2),
    );
    let bad_spread = mode() == "spread" && rings.len() < 2;
    let bad = name().trim().is_empty()
        || goal.is_none()
        || bad_spread
        || (mode() != "none" && time(from()).is_none())
        || match schedule().as_str() {
            "weekly" => whole(times(), 7).is_none(),
            "weekdays" => days().is_empty(),
            _ => false,
        };
    let save = {
        let (id, old) = (id.clone(), old.clone());
        move |_| {
            let mut doc = id
                .as_ref()
                .and_then(|id| account.client().record("habits", id))
                .unwrap_or_else(|| old.0.clone());
            let mut on = if schedule() == "weekdays" {
                days()
            } else {
                vec![]
            };
            on.sort_unstable();
            for (key, value) in [
                ("name", json!(name().trim())),
                ("emoji", json!(sign().trim())),
                ("color", json!(color())),
                ("schedule", json!(schedule())),
                ("days", json!(on)),
                ("times", json!(whole(times(), 7).unwrap_or(3))),
                ("target", json!(whole(target(), 999).unwrap_or(1))),
                (
                    "remind_at",
                    json!((mode() != "none").then(|| time(from())).flatten()),
                ),
                (
                    "remind_until",
                    json!((mode() == "spread").then(|| time(until())).flatten()),
                ),
            ] {
                doc.insert(key.into(), value);
            }
            if is_new {
                let last = account
                    .client()
                    .records("habits")
                    .iter()
                    .filter_map(|h| h.get("order")?.as_f64())
                    .fold(0., f64::max);
                doc.insert("order".into(), json!(last + 1.));
                doc.insert("archived".into(), false.into());
                doc.insert("done".into(), json!({}));
            }
            account.put("habits", doc);
            onclose(());
        }
    };
    let keep = {
        let id = id.clone().unwrap_or_default();
        move |_| {
            if let Some(mut doc) = account.client().record("habits", &id) {
                let away = !Habit(doc.clone()).archived();
                doc.insert("archived".into(), away.into());
                account.put("habits", doc);
            }
            onclose(());
        }
    };
    let list = |keys: &[(&str, &str)]| {
        keys.iter()
            .map(|k| (k.0.to_owned(), t(k.1)))
            .collect::<Vec<_>>()
    };
    rsx! {
        Sheet { title: t(if is_new { "habits.yeni_aliskanlik" } else { "habits.aliskanligi_duzenle" }), onclose,
            Field { label: t("habits.ad"), value: name, hint: t("habits.orn_su_ic") }
            Sign { value: sign, signs: SIGNS.to_vec() }
            div { class: "fields",
                Choice { label: t("habits.siklik"), value: schedule(), options: list(&[("daily", "habits.her_gun"), ("weekdays", "habits.belirli_gunler"), ("weekly", "habits.haftada_birkac_gun")]), onchoose: move |s| schedule.set(s) }
                Choice { label: t("habits.hatirlatma"), value: mode(), options: list(&[("none", "tasks.hatirlatma_yok"), ("once", "habits.gunde_bir_kez"), ("spread", "habits.hedef_kadar_yay")]), onchoose: move |m| mode.set(m) }
                if mode() != "none" { Clock { label: t(if mode() == "spread" { "habits.baslangic" } else { "habits.saat" }), value: from } }
                if mode() == "spread" { Clock { label: t("habits.bitis"), value: until } }
            }
            if schedule() == "weekdays" {
                div { class: "habit-days", role: "group", aria_label: t("habits.gunler"),
                    for (day, name) in weekdays() {
                        button { key: "{day}", r#type: "button", class: if days().contains(&day) { "chip on" } else { "chip" }, aria_pressed: days().contains(&day),
                            onclick: move |_| { let mut on = days(); if on.contains(&day) { on.retain(|d| *d != day) } else { on.push(day) } days.set(on) }, "{name}" }
                    }
                }
                if days().is_empty() { p { class: "error", {t("habits.en_az_bir_gun_secin")} } }
            }
            if mode() == "spread" {
                p { class: "hint", role: "status", {if goal.is_some_and(|g| g < 2) { t("habits.hedefi_artirin") } else if bad_spread { t("habits.bitis_sonra_olmali") } else { with_two("habits.saatler_onizleme", rings.len(), rings.iter().map(|r| clock(*r)).collect::<Vec<_>>().join(", ")) }} }
            }
            div { class: "fields wide",
                if schedule() == "weekly" { Field { label: t("habits.haftada_kac_gun"), value: times, bad: whole(times(), 7).is_none() } }
                Field { label: format!("{} ({})", t("habits.gunluk_hedef"), t("habits.gunluk_hedef_ipucu")), value: target, bad: goal.is_none() }
            }
            Swatches { value: color }
            if !is_new { button { class: "btn", r#type: "button", onclick: keep, {t(if old.archived() { "habits.arsivden_cikar" } else { "habits.arsivle" })} } }
            FormFoot { bad, onsave: save, onclose, onremove: id.map(|id| EventHandler::new(move |()| account.remove("habits", &id))) }
        }
    }
}
