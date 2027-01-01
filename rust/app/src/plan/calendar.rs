//! The agenda's dated items on a month or a week. A day opens a panel with its items.
use super::{
    agenda::{Box, Looks},
    dates::{add, add_months, month_grid, move_to, occurrences, start_of_week, today},
    editor::Open,
    items::{Item, Sort, items},
};
use crate::{
    home::{Look, Screen},
    language::{self, t, with},
    session::Account,
    ui::{Icon, icon},
};
use chrono::{Datelike, NaiveDate, Weekday};
use dioxus::{html::NamedKey, prelude::*};
use std::collections::BTreeMap;

const PER_CELL: usize = 3;

#[derive(Clone, PartialEq)]
struct Entry {
    item: Item,
    /// Another day of a repeating item, not its own due date.
    repeated: bool,
}
fn by_day(all: Vec<Item>, days: &[NaiveDate]) -> BTreeMap<NaiveDate, Vec<Entry>> {
    let mut found: BTreeMap<NaiveDate, Vec<Entry>> = BTreeMap::new();
    let (Some(from), Some(to)) = (days.first(), days.last()) else {
        return found;
    };
    for item in all {
        let Some(own) = item.due.map(|d| d.date_naive()) else {
            continue;
        };
        for day in occurrences(own, item.repeat, *from, add(*to, 1)) {
            found.entry(day).or_default().push(Entry {
                item: item.clone(),
                repeated: day != own,
            });
        }
    }
    found
        .values_mut()
        .for_each(|list| list.sort_by_key(|e| e.item.order()));
    found
}
fn color(i: &Item) -> &'static str {
    match i.sort {
        _ if i.milestone => "k-milestone",
        Sort::Todos => "k-todos",
        Sort::Occasions => "k-occasions",
        Sort::Plans => "k-plans",
    }
}
/// Cards and milestones without a time, and days, show none.
fn time(i: &Item) -> String {
    i.due
        .filter(|_| !i.whole_day)
        .map(|d| language::time(d.time()))
        .unwrap_or_default()
}
#[component]
pub fn Calendar() -> Element {
    let account = use_context::<Account>();
    let screen = use_context::<Screen>();
    let mut cursor = use_signal(today);
    let mut open = use_signal(|| None::<NaiveDate>);
    // What is being dragged to another day
    let mut held = use_signal(|| None::<Item>);
    let (look, first) = ((screen.look)(), language::week_start());
    let days = match look {
        Look::Month => month_grid(cursor(), first),
        Look::Week => (0..7)
            .map(|n| add(start_of_week(cursor(), first), n))
            .collect(),
    };
    let client = account.records();
    let all = items(
        &client.records("notes"),
        &client.records("plans"),
        &client.uid().unwrap_or_default(),
        true,
    );
    let mut entries = by_day(all, &days);
    let title = match look {
        Look::Month => language::month(cursor()),
        Look::Week => format!(
            "{} – {}",
            language::short_day(days[0]),
            language::plain_day(days[6])
        ),
    };
    let mut step = move |by: i64| {
        let to = match look {
            Look::Month => add_months(cursor(), by as i32, 1),
            Look::Week => add(cursor(), 7 * by),
        };
        cursor.set(to);
    };
    let panel = open().map(|d| (d, entries.get(&d).cloned().unwrap_or_default()));
    let mut key = move |e: KeyboardEvent, day: NaiveDate| match e.key() {
        Key::Named(NamedKey::Enter) => open.set(Some(day)),
        Key::Named(NamedKey::Escape) => open.set(None),
        Key::Named(NamedKey::PageUp) => step(-1),
        Key::Named(NamedKey::PageDown) => step(1),
        _ => {}
    };
    let looks = if look == Look::Month {
        "cal-month"
    } else {
        "cal-week"
    };
    rsx! {
        section { class: if open().is_some() { "view calendar {looks} has-panel" } else { "view calendar {looks}" },
            div { class: "page-head",
                h2 { class: "module-heading", "{title}" }
                div { class: "cal-nav",
                    button { class: "icon-btn", aria_label: t("calendar.onceki"), onclick: move |_| step(-1), "‹" }
                    button { class: "btn small", "data-today": "true", onclick: move |_| cursor.set(today()), {t("tasks.bugun")} }
                    button { class: "icon-btn", aria_label: t("calendar.sonraki"), onclick: move |_| step(1), "›" }
                    span { class: "cal-range", "{title}" }
                }
                Looks {}
            }
            div { class: "cal-legend",
                for (k, label) in [("k-todos", "notes.gorevler"), ("k-plans", "planning.panolar"), ("k-milestone", "planning.kilometre_tasi"), ("k-occasions", "folders.ozel_gunler")] {
                    span { class: k, span { class: "cal-dot" } {t(label)} }
                }
            }
            div { class: "cal-body",
                div { class: "cal-grid", role: "grid", aria_label: "{title}",
                    div { class: "cal-head", role: "row",
                        for d in &days[..7] { span { role: "columnheader", {language::weekday(*d)} } }
                    }
                    div { class: "cal-cells",
                        for week in days.chunks(7) {
                            div { class: "cal-row", role: "row",
                                for day in week.iter().copied() {
                                    Day { key: "{day}", day, look, out: look == Look::Month && day.month() != cursor().month(), open: open() == Some(day),
                                        entries: entries.remove(&day).unwrap_or_default(),
                                        onopen: move |_| open.set(Some(day)), onkey: move |e| key(e, day),
                                        onhold: move |i| held.set(Some(i)),
                                        ondrop: move |_| if let Some(i) = held.take() { account.move_item(&i, day) },
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some((day, entries)) = panel { Panel { day, entries, onclose: move |_| open.set(None) } }
            }
        }
    }
}
#[component]
fn Day(
    day: NaiveDate,
    look: Look,
    out: bool,
    open: bool,
    entries: Vec<Entry>,
    onopen: EventHandler<()>,
    onkey: EventHandler<KeyboardEvent>,
    onhold: EventHandler<Item>,
    ondrop: EventHandler<()>,
) -> Element {
    let n = entries.len();
    let most = if look == Look::Week || n <= PER_CELL + 1 {
        n
    } else {
        PER_CELL
    };
    let class = [
        (
            "weekend",
            matches!(day.weekday(), Weekday::Sat | Weekday::Sun),
        ),
        ("out", out),
        ("today", day == today()),
        ("open", open),
    ];
    let class = class
        .iter()
        .filter(|c| c.1)
        .fold("cal-day".to_owned(), |all, c| all + " " + c.0);
    let label = format!(
        "{}, {}",
        language::long_day(day),
        with("calendar.kayit_sayisi", n)
    );
    rsx! {
        div { class, role: "gridcell", tabindex: "0", aria_label: "{label}",
            onclick: move |_| onopen(()), onkeydown: onkey,
            ondragover: move |e| e.prevent_default(),
            ondrop: move |e| { e.prevent_default(); ondrop(()) },
            span { class: "cal-num", if look == Look::Week { small { {language::weekday(day)} } " " } "{day.day()}" }
            if n > 0 {
                ul { class: "cal-items",
                    for (i, e) in entries.into_iter().take(most).enumerate() {
                        li { key: "{i}", class: if e.item.done && e.item.sort != Sort::Occasions { "cal-chip {color(&e.item)} done" } else { "cal-chip {color(&e.item)}" },
                            title: "{e.item.title}", draggable: !e.repeated && !e.item.fixed,
                            ondragstart: { let item = e.item.clone(); move |_| onhold(item.clone()) },
                            span { class: "cal-dot" }
                            if look == Look::Week && !e.item.whole_day { span { class: "cal-time", {time(&e.item)} } }
                            span { class: "cal-t", "{e.item.title}" }
                        }
                    }
                }
            }
            if most < n { span { class: "cal-more", {with("calendar.daha_fazla", n - most)} } }
        }
    }
}
#[component]
fn Panel(day: NaiveDate, entries: Vec<Entry>, onclose: EventHandler<()>) -> Element {
    let mut screen = use_context::<Screen>();
    rsx! {
        div { class: "cal-backdrop", onclick: move |_| onclose(()) }
        aside { class: "cal-panel",
            header {
                h3 { {language::long_day(day)} }
                button { class: "icon-btn", aria_label: t("calendar.bu_gune_gorev_ekle"), onclick: move |_| screen.editor.set(Some(Open::New(Some(day)))), Icon { d: icon::PLUS } }
                button { class: "icon-btn", aria_label: t("create.kapat"), onclick: move |_| onclose(()), Icon { d: icon::CLOSE } }
            }
            if entries.is_empty() { p { class: "empty", {t("calendar.gun_bos")} } }
            ul { class: "cal-list",
                for Entry { item, repeated } in entries {
                    li { key: "{item.id}", class: if item.done && item.sort != Sort::Occasions { "{color(&item)} done" } else { "{color(&item)}" },
                        if repeated { span { class: "cal-dot" } } else { Box { item: item.clone() } }
                        if !item.whole_day { span { class: "cal-time", {time(&item)} } }
                        button { class: "link title", disabled: item.coll != "notes",
                            onclick: { let id = item.id.clone(); move |_| screen.editor.set(Some(Open::Task(id.clone()))) }, "{item.title}"
                        }
                        span { class: "muted where", "{item.place}" }
                    }
                }
            }
        }
    }
}
/// The same item at the same time of another day.
pub fn moved(item: &Item, day: NaiveDate) -> Option<String> {
    let at = item.due.filter(|d| !item.fixed && d.date_naive() != day)?;
    Some(super::dates::iso(move_to(at, day)))
}
