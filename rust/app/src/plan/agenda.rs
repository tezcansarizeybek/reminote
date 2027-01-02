//! Everything with a time on it, in one list by day.
use super::{
    editor::{Open, repeat_label},
    items::{Group, Item, Sort, items},
};
use crate::{
    home::{Look, Screen, Tab, use_add},
    house::stock::finds,
    language::{self, t, with},
    reminders::AskToNotify,
    session::Account,
    ui::{Icon, icon},
};
use chrono::Local;
use dioxus::prelude::*;
use std::collections::HashSet;

/// Groups longer than this show their first rows and a button for the rest.
const FOLD: usize = 8;
const GROUPS: [(Group, &str, &str); 7] = [
    (Group::Late, "late", "tasks.geciken"),
    (Group::Today, "today", "tasks.bugun"),
    (Group::Tomorrow, "tomorrow", "tasks.yarin"),
    (Group::Week, "week", "tasks.bu_hafta"),
    (Group::Later, "later", "tasks.daha_sonra"),
    (Group::Undated, "undated", "tasks.tarihsiz"),
    (Group::Done, "done", "notes.tamamlanan"),
];
const SORTS: [(Sort, &str); 3] = [
    (Sort::Todos, "notes.gorevler"),
    (Sort::Occasions, "folders.ozel_gunler"),
    (Sort::Plans, "planning.panolar"),
];

/// The calendar's three looks: this list, a month and a week.
#[component]
pub fn Looks() -> Element {
    let mut screen = use_context::<Screen>();
    let now = if (screen.tab)() == Tab::Agenda {
        None
    } else {
        Some((screen.look)())
    };
    let mut go = move |look: Option<Look>| {
        if let Some(look) = look {
            screen.look.set(look);
        }
        screen.tab.set(if look.is_some() {
            Tab::Calendar
        } else {
            Tab::Agenda
        });
    };
    rsx! {
        div { class: "seg", role: "group", aria_label: t("calendar.gorunum"),
            for (look, label) in [(None, "calendar.liste"), (Some(Look::Month), "calendar.ay"), (Some(Look::Week), "calendar.hafta")] {
                button { class: if look == now { "on" }, aria_pressed: look == now, onclick: move |_| go(look), {t(label)} }
            }
        }
    }
}
#[component]
pub fn AddOccasion() -> Element {
    let mut screen = use_context::<Screen>();
    rsx! { button { class: "btn small", onclick: move |_| screen.editor.set(Some(Open::Occasion)), Icon { d: icon::GIFT } {t("occasions.ozel_gun_ekle")} } }
}
/// What stands before an item: a box to tick, or for a special day, which nobody finishes, its sign.
#[component]
pub fn Box(item: Item) -> Element {
    let account = use_context::<Account>();
    if item.sort == Sort::Occasions {
        return rsx! { span { class: "day-sign", Icon { d: if item.fixed { icon::GIFT } else { icon::CALENDAR } } } };
    }
    let done = item.done;
    let label = format!("{} · {}", t("planning.tamamlandi"), item.title);
    rsx! { input { r#type: "checkbox", checked: done, aria_label: "{label}", oninput: move |_| account.tick_item(&item, !done) } }
}
/// What an item opens.
pub fn opens(i: &Item) -> Open {
    if i.coll == "notes" {
        Open::Task(i.id.clone())
    } else {
        Open::Card(i.id.clone())
    }
}
pub fn when(i: &Item) -> String {
    let Some(at) = i.due else {
        return String::new();
    };
    let today = at.date_naive() == Local::now().date_naive();
    match (today, i.whole_day) {
        (true, true) => t("tasks.bugun"),
        (true, false) => language::time(at.time()),
        (false, true) => format!(
            "{} {}",
            language::short_day(at.date_naive()),
            language::weekday(at.date_naive())
        ),
        (false, false) => format!(
            "{} {} {}",
            language::short_day(at.date_naive()),
            language::weekday(at.date_naive()),
            language::time(at.time())
        ),
    }
}
#[component]
pub fn Agenda() -> Element {
    let account = use_context::<Account>();
    let mut show = use_signal(|| None::<Sort>);
    let mut done = use_signal(|| false);
    let mut importing = use_signal(|| false);
    let mut unfolded = use_signal(HashSet::<&str>::new);
    let mut screen = use_context::<Screen>();
    use_add(move || screen.editor.set(Some(Open::New(None))));
    let client = account.records();
    let mut all = items(
        &client.records("notes"),
        &client.records("plans"),
        &client.uid().unwrap_or_default(),
        done(),
    );
    all.retain(|i| finds(&(screen.query)(), &i.title));
    let count = |s: Sort| all.iter().filter(|i| i.sort == s).count();
    let sorts: Vec<_> = SORTS
        .iter()
        .map(|(s, label)| (*s, *label, count(*s)))
        .filter(|s| s.2 > 0)
        .collect();
    // A filter with nothing left behind it would hide the rest for no reason.
    let chosen = show().filter(|s| count(*s) > 0);
    let (now, total) = (Local::now(), all.len());
    let shown: Vec<Item> = all
        .into_iter()
        .filter(|i| chosen.is_none_or(|s| i.sort == s))
        .collect();
    let in_group = |(group, name, label): &(Group, &'static str, &'static str)| {
        let mut rows: Vec<Item> = shown
            .iter()
            .filter(|i| i.group(now) == *group)
            .cloned()
            .collect();
        let n = rows.len();
        if n > FOLD + 2 && !unfolded.read().contains(name) {
            rows.truncate(FOLD);
        }
        (n > 0).then_some((*name, *label, n, rows))
    };
    let groups: Vec<_> = GROUPS.iter().filter_map(in_group).collect();
    rsx! {
        div { class: "page-head",
            h2 { class: "module-heading", {t("tasks.ajanda")} }
            Looks {}
            AddOccasion {}
            button { class: "btn small", onclick: move |_| importing.set(true), Icon { d: icon::UPLOAD } {t("occasions.googledan_aktar")} }
            button { class: "btn small", title: t("agenda.takvime_aktar_aciklama"), onclick: move |_| super::ics::export(account), Icon { d: icon::DOWNLOAD } {t("agenda.takvime_aktar")} }
            label { class: "check-row",
                input { r#type: "checkbox", checked: done(), oninput: move |_| done.toggle() }
                {t("tasks.tamamlananlari_goster")}
            }
        }
        if importing() { super::google::GoogleImport { onclose: move |()| importing.set(false) } }
        AskToNotify {}
        if sorts.len() > 1 {
            div { class: "chips agenda-shows",
                button { class: if chosen.is_none() { "chip on" } else { "chip" }, onclick: move |_| show.set(None), {t("fridge.tumu")} " " span { class: "count", "{total}" } }
                for (sort, label, n) in sorts {
                    button { class: if chosen == Some(sort) { "chip on" } else { "chip" }, onclick: move |_| show.set(Some(sort)), {t(label)} " " span { class: "count", "{n}" } }
                }
            }
        }
        if shown.is_empty() { p { class: "hint", {t("tasks.ajanda_bos")} } }
        for (name, label, n, rows) in groups {
            section { key: "{name}", class: "agenda-group {name}",
                h3 { {t(label)} " " span { class: "count", "{n}" } }
                if rows.len() < n {
                    ul { for item in rows.iter().cloned() { Row { key: "{item.id}", item } } }
                    button { class: "link more-rows", onclick: move |_| { unfolded.write().insert(name); }, {with("folders.daha_fazla_goster", n - rows.len())} }
                } else {
                    ul { for item in rows { Row { key: "{item.id}", item } } }
                }
            }
        }
    }
}
#[component]
fn Row(item: Item) -> Element {
    let mut screen = use_context::<Screen>();
    let (open, editable) = (opens(&item), !item.milestone);
    rsx! {
        li { class: if item.sort == Sort::Occasions { "special" } else if item.done { "done" },
            Box { item: item.clone() }
            if item.due.is_some() { span { class: "when", {when(&item)} } }
            button { class: "link title", disabled: !editable, onclick: move |_| screen.editor.set(Some(open.clone())), "{item.title}" }
            span { class: "muted where", "{item.place}" }
            if item.milestone { span { class: "pill", Icon { d: icon::FLAG } {t("planning.kilometre_tasi")} } }
            if item.repeat != super::dates::Repeat::None { span { class: "pill", Icon { d: icon::REPEAT } {repeat_label(item.repeat)} } }
        }
    }
}
