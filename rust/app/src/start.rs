//! The home screen: parts of the other screens, in the order and width the user gives them. Kept per device, since a
//! phone and a wide screen want different things (web/src/home.ts).
use crate::{
    ads::OfferLink,
    amounts::{days_away, percent},
    home::{Screen, Tab},
    house::{
        counters,
        expenses::{Budget, budget_space, period_day, signed},
        food::{amount, days_left, split},
        habit::Habit,
        habits::set_count,
        meals,
        money::{
            boundary, budget_progress, entries, is_income, label, main_currency, period, within,
        },
        stock::{add_to_shopping, quantity, sort_key},
    },
    language::{self, t, with},
    layouts::Layouts,
    notes::title_of,
    plan::{
        agenda::{Box as Tick, opens, when},
        board::{board_cards, boards, percent as done_of, progress},
        boards::Bar,
        dates::today,
        editor::{Open, new_task},
        items::{Group, Item, Sort, due, is_special, is_todo, items, on, words},
    },
    platform,
    search::Goal,
    session::Account,
    ui::{Ask, Icon, Line, Sheet, color_class, icon},
    weather::{Now, Weather},
    widgets,
};
use chrono::{Datelike, Local, Timelike};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

/// Name, drawing, label, width, there from the start, and the screen it belongs to.
type Known = (
    &'static str,
    &'static str,
    &'static str,
    u8,
    bool,
    Option<Tab>,
);
const WIDGETS: [Known; 45] = [
    ("clock", icon::TIMER, "widgets.saat", 3, true, None),
    (
        "modules",
        icon::OVERVIEW,
        "widgets.bir_bakista",
        3,
        true,
        None,
    ),
    (
        "habits",
        icon::HABIT,
        "nav.aliskanliklar",
        2,
        true,
        Some(Tab::Habits),
    ),
    ("weather", icon::CLOUD_SUN, "widgets.hava", 1, true, None),
    (
        "notes",
        icon::NOTE,
        "widgets.kisisel_notlar",
        2,
        true,
        Some(Tab::Notes),
    ),
    (
        "todo",
        icon::TODO,
        "notes.gorevler",
        1,
        true,
        Some(Tab::Tasks),
    ),
    (
        "agenda",
        icon::CALENDAR,
        "tasks.ajanda",
        1,
        true,
        Some(Tab::Agenda),
    ),
    (
        "shopping",
        icon::CART,
        "food.alisveris",
        1,
        true,
        Some(Tab::Shopping),
    ),
    (
        "counters",
        icon::HOURGLASS,
        "nav.gun_sayaclari",
        1,
        true,
        Some(Tab::Counters),
    ),
    (
        "spend",
        icon::WALLET,
        "home.bu_donem",
        1,
        true,
        Some(Tab::Expenses),
    ),
    ("jot", icon::EDIT, "widgets.hizli_not", 1, false, None),
    (
        "meals",
        icon::UTENSILS,
        "widgets.bugunun_ogunleri",
        1,
        false,
        Some(Tab::Meals),
    ),
    (
        "expiring",
        icon::FRIDGE,
        "fridge.tarihi_yakin",
        1,
        false,
        Some(Tab::Fridge),
    ),
    (
        "occasions",
        icon::GIFT,
        "folders.ozel_gunler",
        1,
        false,
        Some(Tab::Agenda),
    ),
    (
        "pinned",
        icon::PIN,
        "notes.sabitlenenler",
        1,
        false,
        Some(Tab::Notes),
    ),
    (
        "tomorrow",
        icon::CALENDAR,
        "tasks.yarin",
        1,
        false,
        Some(Tab::Agenda),
    ),
    (
        "late",
        icon::BELL,
        "tasks.geciken",
        1,
        false,
        Some(Tab::Agenda),
    ),
    (
        "boards",
        icon::KANBAN,
        "widgets.pano_ilerlemesi",
        1,
        false,
        Some(Tab::Boards),
    ),
    (
        "spent",
        icon::WALLET,
        "widgets.son_harcamalar",
        1,
        false,
        Some(Tab::Expenses),
    ),
    (
        "recipe",
        icon::BOOK,
        "widgets.ne_pissin",
        1,
        false,
        Some(Tab::Recipes),
    ),
    (
        "year",
        icon::CALENDAR,
        "widgets.yil_ilerleyisi",
        1,
        false,
        None,
    ),
    ("water", icon::GLASS, "widgets.su_takibi", 1, false, None),
    ("dice", icon::DICE, "widgets.zar", 1, false, None),
    (
        "month",
        icon::CALENDAR,
        "nav.takvim",
        1,
        false,
        Some(Tab::Calendar),
    ),
    ("moon", icon::MOON, "widgets.ay", 1, false, None),
    ("sun", icon::SUN, "widgets.gunes", 1, false, None),
    (
        "golden",
        icon::SUN,
        "widgets.altin_mavi_saat",
        1,
        false,
        None,
    ),
    ("links", icon::GRID, "home.kisayollar", 2, false, None),
    ("onenote", icon::NOTE, "widgets.secili_not", 1, false, None),
    (
        "budget",
        icon::CHART,
        "nav.butceler",
        1,
        false,
        Some(Tab::Expenses),
    ),
    ("rates", icon::COINS, "widgets.doviz", 1, false, None),
    (
        "exchange",
        icon::COINS,
        "widgets.doviz_cevirici",
        1,
        false,
        None,
    ),
    (
        "units",
        icon::RESIZE,
        "widgets.birim_cevirici",
        1,
        false,
        None,
    ),
    (
        "calculator",
        icon::GRID,
        "widgets.hesap_makinesi",
        1,
        false,
        None,
    ),
    ("analog", icon::TIMER, "widgets.analog", 1, false, None),
    (
        "worldclock",
        icon::GLOBE,
        "widgets.dunya_saatleri",
        1,
        false,
        None,
    ),
    (
        "timer",
        icon::HOURGLASS,
        "widgets.zamanlayici",
        1,
        false,
        None,
    ),
    (
        "stopwatch",
        icon::TIMER,
        "widgets.kronometre",
        1,
        false,
        None,
    ),
    ("breathe", icon::FLAME, "widgets.nefes", 1, false, None),
    ("bookmarks", icon::PIN, "widgets.yer_imleri", 1, false, None),
    ("photo", icon::IMAGE, "widgets.fotograf", 1, false, None),
    (
        "hourly",
        icon::CHART,
        "widgets.sicaklik_yagis",
        1,
        false,
        None,
    ),
    ("battery", icon::BATTERY, "widgets.pil", 1, false, None),
    (
        "system",
        icon::MONITOR,
        "widgets.bilgisayar",
        1,
        false,
        None,
    ),
    (
        "desktopfiles",
        icon::FOLDER,
        "widgets.masaustu_dosyalari",
        2,
        false,
        None,
    ),
];
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    id: String,
    size: u8,
}
/// Only a computer tells how it is doing and what lies on its desktop.
fn is_here(id: &str) -> bool {
    platform::HAS_WINDOWS || !matches!(id, "system" | "desktopfiles")
}
fn known(id: &str) -> Option<&'static Known> {
    WIDGETS.iter().find(|w| w.0 == id && is_here(id))
}
/// Without widgets that this app does not have and with nothing twice.
pub fn clean(saved: &serde_json::Value) -> Vec<Placed> {
    let mut out: Vec<Placed> = vec![];
    for p in saved.as_array().into_iter().flatten() {
        let Some(k) = p["id"].as_str().and_then(known) else {
            continue;
        };
        if !out.iter().any(|o| o.id == k.0) {
            let size = p["size"].as_u64().map_or(k.3, |s| s.clamp(1, 3) as u8);
            out.push(Placed {
                id: k.0.into(),
                size,
            });
        }
    }
    out
}
/// The starting one when none was saved.
fn read_layout(saved: Option<&str>) -> Vec<Placed> {
    match saved.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()) {
        Some(list) if list.is_array() => clean(&list),
        _ => WIDGETS
            .iter()
            .filter(|w| w.4)
            .map(|w| Placed {
                id: w.0.into(),
                size: w.3,
            })
            .collect(),
    }
}
fn greeting(hour: u32) -> &'static str {
    match hour {
        5..12 => "home.gunaydin",
        12..18 => "home.iyi_gunler",
        18..23 => "home.iyi_aksamlar",
        _ => "home.iyi_geceler",
    }
}
/// The time, drawn again when the minute changes.
pub fn use_minute() -> Signal<chrono::DateTime<Local>> {
    let mut now = use_signal(Local::now);
    use_future(move || async move {
        loop {
            platform::sleep(Duration::from_secs(1)).await;
            let at = Local::now();
            if at.minute() != now.peek().minute() {
                now.set(at);
            }
        }
    });
    now
}
#[component]
pub fn Start() -> Element {
    let mut screen = use_context::<Screen>();
    let mut layout = use_signal(|| read_layout(platform::kept("home").as_deref()));
    let mut editing = use_signal(|| false);
    let mut picking = use_signal(|| false);
    let mut asked = use_signal(|| false);
    let mut arranging = use_signal(|| false);
    let now = use_minute();
    let mut keep = move |next: Vec<Placed>| {
        platform::keep("home", &serde_json::to_string(&next).unwrap_or_default());
        layout.set(next);
    };
    let mut shift = move |id: &str, step: isize| {
        let mut list = layout();
        if let Some(from) = list.iter().position(|p| p.id == id)
            && let Some(to) = from.checked_add_signed(step).filter(|to| *to < list.len())
        {
            let one = list.remove(from);
            list.insert(to, one);
            keep(list);
        }
    };
    let last = layout().len().saturating_sub(1);
    let shown: Vec<(usize, Placed, &Known)> = layout()
        .into_iter()
        .enumerate()
        .filter_map(|(i, p)| known(&p.id).map(|k| (i, p, k)))
        .collect();
    rsx! {
        div { class: if editing() { "start home-editing" } else { "start" },
            div { class: "home-bar",
                h1 { {t(greeting(now().hour()))} if !layout().iter().any(|p| p.id == "clock") { small { {language::long_day(now().date_naive())} } } }
                div { class: "home-tools",
                    if editing() {
                        button { class: "btn", onclick: move |_| picking.set(true), Icon { d: icon::PLUS } {t("home.widget_ekle")} }
                        button { class: "btn", onclick: move |_| asked.set(true), Icon { d: icon::UNDO } span { class: "hide-narrow", {t("home.varsayilana_don")} } }
                        button { class: "btn primary", onclick: move |_| editing.set(false), Icon { d: icon::CHECK } {t("home.bitti")} }
                    } else {
                        button { class: "btn quiet", onclick: move |_| arranging.set(true), title: t("layouts.duzenler"), aria_label: t("layouts.duzenler"), Icon { d: icon::LAYOUT } span { class: "hide-narrow", {t("layouts.duzenler")} } }
                        button { class: "btn quiet", onclick: move |_| editing.set(true), title: t("home.duzenle"), aria_label: t("home.duzenle"), Icon { d: icon::GEAR } span { class: "hide-narrow", {t("home.duzenle")} } }
                    }
                }
            }
            OfferLink {}
            div { class: "start-grid",
                for (i, p, (id, d, label, _, _, tab)) in shown {
                    section { key: "{id}", class: if matches!(*id, "clock" | "modules") && !editing() { "widget bare" } else { "widget" }, "data-size": "{p.size}", aria_label: t(label),
                        header { class: "widget-head",
                            h2 { if let (Some(tab), false) = (tab, editing()) { a { role: "button", tabindex: "0", onclick: move |_| screen.tab.set(*tab), Icon { d: *d } span { {t(label)} } } } else { Icon { d: *d } span { {t(label)} } } }
                            if let (Some(add), false) = (adds(id), editing()) {
                                button { class: "icon-btn", r#type: "button", title: t("admin.ekle"), aria_label: format!("{}: {}", t(label), t("admin.ekle")), onclick: move |_| add.go(screen), Icon { d: icon::PLUS } }
                            }
                            if editing() {
                                span { class: "widget-tools",
                                    button { class: "icon-btn", disabled: i == 0, title: t("home.one_al"), aria_label: t("home.one_al"), onclick: move |_| shift(id, -1), Icon { d: icon::BACK } }
                                    button { class: "icon-btn", disabled: i == last, title: t("home.arkaya_al"), aria_label: t("home.arkaya_al"), onclick: move |_| shift(id, 1), Icon { d: icon::FORWARD } }
                                    button { class: "icon-btn", title: t("home.genislik"), aria_label: t("home.genislik"), onclick: move |_| { let mut list = layout(); list[i].size = list[i].size % 3 + 1; keep(list) }, Icon { d: icon::RESIZE } }
                                    button { class: "icon-btn", title: t("home.kaldir"), aria_label: t("home.kaldir"), onclick: move |_| { let mut list = layout(); list.remove(i); keep(list) }, Icon { d: icon::CLOSE } }
                                }
                            }
                        }
                        div { class: "widget-body", Body { id } }
                    }
                }
            }
        }
        if arranging() { Layouts { now: layout(), onshow: keep, onclose: move |_| arranging.set(false) } }
        if picking() {
            Sheet { title: t("home.widget_ekle"), class: "wide-sheet", onclose: move |_| picking.set(false),
                div { class: "module-checks",
                    for (id, d, label, size, _, _) in WIDGETS.into_iter().filter(|w| is_here(w.0)) {
                        {
                            let here = layout().iter().any(|p| p.id == id);
                            rsx! { button { key: "{id}", class: if here { "chip on" } else { "chip" }, aria_pressed: here, onclick: move |_| { let mut list = layout(); if here { list.retain(|p| p.id != id) } else { list.push(Placed { id: id.into(), size }) } keep(list) }, Icon { d: if here { icon::CHECK } else { d } } " " {t(label)} } }
                        }
                    }
                }
            }
        }
        if asked() { Ask { text: t("home.varsayilana_don_soru"), yes: t("home.varsayilana_don"), onanswer: move |yes| { asked.set(false); if yes { keep(read_layout(None)) } } } }
    }
}
/// What the plus of a widget opens.
enum Add {
    Editor(Open),
    /// The form of its screen
    On(Tab),
}
impl Add {
    fn go(&self, mut screen: Screen) {
        match self {
            Self::Editor(open) => screen.editor.set(Some(open.clone())),
            Self::On(tab) => {
                screen.tab.set(*tab);
                screen.add.set(true);
            }
        }
    }
}
fn adds(widget: &str) -> Option<Add> {
    Some(match widget {
        "notes" => Add::Editor(Open::empty()),
        "todo" => Add::Editor(Open::New(None)),
        "occasions" => Add::Editor(Open::Occasion),
        "habits" => Add::On(Tab::Habits),
        "counters" => Add::On(Tab::Counters),
        "spend" | "spent" => Add::On(Tab::Expenses),
        _ => return None,
    })
}
#[component]
fn Body(id: &'static str) -> Element {
    match id {
        "clock" => rsx! { Clock {} },
        "modules" => rsx! { Glance {} },
        "habits" => rsx! { Habits {} },
        "weather" => rsx! { Weather {} },
        "notes" => rsx! { Notes { pinned: false } },
        "pinned" => rsx! { Notes { pinned: true } },
        "todo" => rsx! { Todo {} },
        "agenda" => {
            rsx! { Coming { groups: vec![Group::Late, Group::Today, Group::Tomorrow, Group::Week], empty: "widgets.yaklasan_bir_sey_yok" } }
        }
        "tomorrow" => rsx! { Coming { groups: vec![Group::Tomorrow], empty: "widgets.yarin_bos" } },
        "late" => rsx! { Coming { groups: vec![Group::Late], empty: "widgets.geciken_yok" } },
        "occasions" => rsx! { Occasions {} },
        "shopping" => rsx! { Shopping {} },
        "counters" => rsx! { Counters {} },
        "spend" => rsx! { Spend {} },
        "spent" => rsx! { Spent {} },
        "jot" => rsx! { Jot {} },
        "meals" => rsx! { Meals {} },
        "expiring" => rsx! { Expiring {} },
        "boards" => rsx! { Boards {} },
        "recipe" => rsx! { Recipe {} },
        "year" => rsx! { widgets::Year {} },
        "month" => rsx! { widgets::Month {} },
        "moon" => rsx! { widgets::Moon {} },
        "sun" => rsx! { widgets::Sun {} },
        "golden" => rsx! { widgets::Golden {} },
        "links" => rsx! { widgets::Links {} },
        "onenote" => rsx! { widgets::OneNote {} },
        "budget" => rsx! { Budgets {} },
        "rates" => rsx! { widgets::RateList {} },
        "exchange" => rsx! { widgets::Exchange {} },
        "units" => rsx! { widgets::Units {} },
        "calculator" => rsx! { widgets::Calculator {} },
        "analog" => rsx! { widgets::Analog {} },
        "worldclock" => rsx! { widgets::WorldClock {} },
        "timer" => rsx! { widgets::Timer {} },
        "stopwatch" => rsx! { widgets::Stopwatch {} },
        "breathe" => rsx! { widgets::Breathe {} },
        "bookmarks" => rsx! { widgets::Bookmarks {} },
        "photo" => rsx! { widgets::Photo {} },
        "hourly" => rsx! { crate::weather::Hourly {} },
        "battery" => rsx! { widgets::Battery {} },
        "system" => rsx! { widgets::Computer {} },
        "desktopfiles" => rsx! { widgets::Desktop {} },
        "water" => rsx! { Water {} },
        _ => rsx! { Dice {} },
    }
}
#[component]
pub fn Nothing(key_of: &'static str) -> Element {
    rsx! { div { class: "w-empty", p { {t(key_of)} } } }
}
#[component]
fn Clock() -> Element {
    let now = use_minute()();
    let part = match now.hour() {
        5..8 => "dawn",
        8..17 => "day",
        17..20 => "dusk",
        _ => "night",
    };
    rsx! { div { class: "w-clock", "data-part": part, div { strong { {language::time(now.time())} } span { "data-date": "", {language::long_day(now.date_naive())} } } Now {} } }
}
fn todos(notes: Vec<Doc>) -> Vec<Doc> {
    let mut list: Vec<Doc> = notes
        .into_iter()
        .filter(|n| is_todo(n) && !is_special(n) && !on(n, "is_done"))
        .collect();
    list.sort_by(crate::plan::tasks::order);
    list
}
/// How much there is of everything, and the way to it.
#[component]
fn Glance() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let client = account.records();
    let notes = client.records("notes");
    let soon = client
        .records("fridge")
        .iter()
        .filter(|f| days_left(words(f, "expires_at")).is_some_and(|d| d <= 3))
        .count();
    let now = Local::now();
    let kept = notes
        .iter()
        .filter(|n| !is_todo(n) && !is_special(n))
        .count();
    let open = todos(notes);
    let late = open
        .iter()
        .filter(|n| due(n).is_some_and(|d| d < now))
        .count();
    let shopping = client.records("shopping");
    let buy = shopping.iter().filter(|i| !on(i, "checked")).count();
    let day = period_day(account);
    let from = period(today(), day);
    let (start, end) = (boundary(from, day, 0), boundary(from, day, 1));
    let rows = entries(&client.records("expenses"));
    let rows: Vec<_> = rows.into_iter().filter(|e| within(e, start, end)).collect();
    let main = main_currency(&rows);
    let paid = rows
        .iter()
        .filter(|e| e.currency == main && !is_income(&e.category));
    let paid = crate::amounts::money(paid.map(|e| e.amount).sum(), &main);
    let month = t(if day == 1 {
        "home.bu_ay"
    } else {
        "home.bu_donem"
    });
    let house = if buy > 0 {
        with("home.shoppingCount", buy)
    } else {
        t("home.liste_bos")
    };
    let tiles = [
        (
            Tab::Notes,
            icon::NOTE,
            "recipes.notlar",
            "#0D9488",
            with("notes.kayit", kept),
            None,
        ),
        (
            Tab::Tasks,
            icon::TODO,
            "notes.gorevler",
            "#2563EB",
            with("tasks.openCount", open.len()),
            (late > 0).then(|| with("tasks.geciken_sayi", late)),
        ),
        (
            Tab::Shopping,
            icon::HOUSE,
            "nav.household",
            "#EA580C",
            house,
            (soon > 0).then(|| with("home.tarihi_yakin", soon)),
        ),
        (
            Tab::Expenses,
            icon::WALLET,
            "home.harcamalar",
            "#7C3AED",
            format!("{month} {paid}"),
            None,
        ),
    ];
    rsx! {
        div { class: "modules highlights",
            for (tab, d, label, color, sum, warn) in tiles {
                button { key: "{label}", class: "module", r#type: "button", style: "--c:{color}", onclick: move |_| screen.tab.set(tab),
                    span { class: "m-icon", Icon { d } }
                    span { class: "m-text", span { class: "m-label", {t(label)} } span { class: "m-sum", "{sum}" } if let Some(warn) = warn { span { class: "m-sum warn", "{warn}" } } }
                }
            }
        }
    }
}
#[component]
fn Habits() -> Element {
    let account = use_context::<Account>();
    let mut list: Vec<Habit> = account
        .records()
        .records("habits")
        .into_iter()
        .map(Habit)
        .filter(|h| !h.archived() && h.is_due(today()))
        .collect();
    list.sort_by(|a, b| {
        let order = |h: &Habit| {
            h.0.get("order")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.)
        };
        order(a).total_cmp(&order(b))
    });
    if list.is_empty() {
        let any = account
            .client()
            .records("habits")
            .into_iter()
            .any(|h| !Habit(h).archived());
        let text = if any {
            "habits.bugun_serbest"
        } else {
            "habits.henuz_aliskanlik_yok"
        };
        return rsx! { Nothing { key_of: text } };
    }
    let done = list.iter().filter(|h| h.is_done(today())).count();
    let all = list.len();
    rsx! {
        div { class: "habit-strip",
            div { class: "habit-strip-head", div { class: "habit-bar", span { style: "width:{done * 100 / all}%" } } b { "{done}/{all}" } }
            div { class: "habit-chips",
                for h in list {
                    {
                        let (id, n, goal, done) = (words(&h.0, "id").to_owned(), h.count(today()), h.target(), h.is_done(today()));
                        let (sign, color) = (words(&h.0, "emoji").to_owned(), color_class(words(&h.0, "color")));
                        rsx! {
                            button { key: "{id}", class: if done { "habit-chip {color} done" } else { "habit-chip {color}" }, r#type: "button", aria_pressed: done,
                                onclick: { let id = id.clone(); move |_| set_count(account, &id, today(), |h| if h.is_done(today()) { 0 } else { h.count(today()) + 1 }) },
                                span { class: "habit-chip-icon", if done { Icon { d: icon::CHECK } } else if sign.is_empty() { Icon { d: icon::HABIT } } else { "{sign}" } }
                                span { class: "habit-chip-name", {words(&h.0, "name")} }
                                if goal > 1 { span { class: "habit-chip-count", "{n}/{goal}" } }
                            }
                        }
                    }
                }
            }
        }
    }
}
#[component]
fn Notes(pinned: bool) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut list: Vec<Doc> = account
        .records()
        .records("notes")
        .into_iter()
        // Those of the spaces are on the notes screen.
        .filter(|n| {
            !is_todo(n)
                && !is_special(n)
                && if pinned {
                    on(n, "is_pinned")
                } else {
                    crate::house::stock::space(n).is_none()
                }
        })
        .collect();
    list.sort_by(|a, b| {
        (on(b, "is_pinned"), words(b, "updated_at"))
            .cmp(&(on(a, "is_pinned"), words(a, "updated_at")))
    });
    list.truncate(8);
    if list.is_empty() {
        let empty = if pinned {
            "widgets.sabitlenmis_not_yok"
        } else {
            "notes.henuz_not_yok_ekle_ile_ekleyin"
        };
        return rsx! { Nothing { key_of: empty } };
    }
    rsx! {
        div { class: "w-notes",
            for n in list {
                {
                    let (id, title) = (words(&n, "id").to_owned(), title_of(&n));
                    let text = crate::plan::tasks::beginning(words(&n, "content"), 110);
                    let day = crate::plan::dates::parse(words(&n, "updated_at")).map(|d| language::short_day(d.date_naive()));
                    let text = if words(&n, "title").trim().is_empty() && text.trim_end_matches('…') == title.trim_end_matches('…') { String::new() } else { text };
                    rsx! {
                        button { key: "{id}", class: format!("w-note {}", color_class(words(&n, "color"))), r#type: "button", onclick: { let id = id.clone(); move |_| screen.editor.set(Some(Open::Note(id.clone()))) },
                            b { if on(&n, "is_pinned") { Icon { d: icon::PIN } } span { "{title}" } }
                            if !text.is_empty() { span { class: "w-note-text", "{text}" } }
                            if let Some(day) = day { small { "{day}" } }
                        }
                    }
                }
            }
        }
    }
}
/// A line that adds something to the list above it.
#[component]
pub fn AddLine(hint: String, onadd: EventHandler<String>) -> Element {
    let mut line = use_signal(String::new);
    let mut add = move |()| {
        let text = line.peek().trim().to_owned();
        if !text.is_empty() {
            line.set(String::new());
            onadd(text);
        }
    };
    rsx! { div { class: "w-add", Line { value: line(), hint, oninput: move |v| line.set(v), onenter: add } button { class: "icon-btn", aria_label: t("admin.ekle"), onclick: move |_| add(()), Icon { d: icon::PLUS } } } }
}
#[component]
fn Todo() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let all = todos(account.records().records("notes"));
    rsx! {
        ul { class: "w-list",
            for n in all.into_iter().take(7) {
                {
                    let id = words(&n, "id").to_owned();
                    let (open, title, day) = (id.clone(), title_of(&n), due(&n).map(|d| language::short_day(d.date_naive())));
                    rsx! { li { key: "{id}", input { r#type: "checkbox", checked: false, aria_label: "{title}", oninput: move |_| account.tick("notes", &n, true) } button { onclick: move |_| screen.editor.set(Some(Open::Task(open.clone()))), span { "{title}" } } if let Some(day) = day { small { "{day}" } } } }
                }
            }
        }
        AddLine { hint: t("notes.not_veya_gorev_ekle"), onadd: move |text: String| { let place = account.place("notes"); account.put_in("notes", new_task(&text), place); } }
    }
}
pub fn all_items(account: Account) -> Vec<Item> {
    let client = account.records();
    items(
        &client.records("notes"),
        &client.records("plans"),
        &client.uid().unwrap_or_default(),
        false,
    )
}
#[component]
fn Rows(list: Vec<Item>) -> Element {
    let mut screen = use_context::<Screen>();
    rsx! { ul { class: "w-list", for i in list { li { key: "{i.id}", Tick { item: i.clone() } button { disabled: i.milestone, onclick: { let open = opens(&i); move |_| screen.editor.set(Some(open.clone())) }, span { "{i.title}" } } small { class: if i.group(Local::now()) == Group::Late { "warn" }, {when(&i)} } } } } }
}
#[component]
fn Coming(groups: Vec<Group>, empty: &'static str) -> Element {
    let now = Local::now();
    let list: Vec<Item> = all_items(use_context::<Account>())
        .into_iter()
        .filter(|i| groups.contains(&i.group(now)))
        .take(8)
        .collect();
    rsx! { if list.is_empty() { Nothing { key_of: empty } } else { Rows { list } } }
}
#[component]
fn Occasions() -> Element {
    let list: Vec<Item> = all_items(use_context::<Account>())
        .into_iter()
        .filter(|i| i.sort == Sort::Occasions)
        .take(6)
        .collect();
    rsx! { if list.is_empty() { Nothing { key_of: "widgets.ozel_gun_yok" } } else { Rows { list } } }
}
#[component]
fn Shopping() -> Element {
    let account = use_context::<Account>();
    let mut list: Vec<Doc> = account
        .records()
        .records("shopping")
        .into_iter()
        .filter(|i| !on(i, "checked"))
        .collect();
    list.sort_by_cached_key(|i| sort_key(words(i, "name")));
    let more = list.len().saturating_sub(8);
    rsx! {
        ul { class: "w-list",
            for i in list.into_iter().take(8) {
                li { key: "{words(&i, \"id\")}", label { input { r#type: "checkbox", checked: false, oninput: { let i = i.clone(); move |_| { let mut i = i.clone(); i.insert("checked".into(), true.into()); account.put("shopping", i); } } } span { {words(&i, "name")} } } small { {amount(quantity(&i), words(&i, "unit"))} } }
            }
        }
        if more > 0 { p { class: "muted", {with("folders.daha_fazla_goster", more)} } }
        AddLine { hint: t("shopping.orn_sut_1_kg_domates"), onadd: move |text: String| for one in split(&text) { add_to_shopping(account, &one, None, None); } }
    }
}
#[component]
fn Counters() -> Element {
    let account = use_context::<Account>();
    let now = use_minute()().naive_local();
    let mut list: Vec<(Doc, String, String)> = account
        .records()
        .records("counters")
        .into_iter()
        .filter_map(|c| {
            let (big, way, _) = counters::reading(&c, counters::at(&c)?, now);
            Some((c, big, way))
        })
        .collect();
    list.sort_by_key(|c| !on(&c.0, "pinned"));
    list.truncate(6);
    if list.is_empty() {
        return rsx! { Nothing { key_of: "widgets.sayac_sabitle" } };
    }
    rsx! { ul { class: "w-list", for (c, big, way) in list { li { key: "{words(&c, \"id\")}", span { class: "grow", {words(&c, "emoji")} " " {words(&c, "title")} } small { "{big} {way}" } } } } }
}
#[component]
fn Spend() -> Element {
    let account = use_context::<Account>();
    let day = period_day(account);
    let from = period(today(), day);
    let all = entries(&account.records().records("expenses"));
    let of = |months: i32| {
        let (start, end) = (boundary(from, day, months), boundary(from, day, months + 1));
        let rows: Vec<_> = all
            .iter()
            .filter(|e| within(e, start, end))
            .cloned()
            .collect();
        rows
    };
    let (now, before) = (of(0), of(-1));
    let main = main_currency(if now.is_empty() { &before } else { &now });
    let sum = |rows: &[crate::house::money::Entry], income: bool| {
        rows.iter()
            .filter(|e| e.currency == main && is_income(&e.category) == income)
            .map(|e| e.amount)
            .sum::<f64>()
    };
    let money = |n: f64| crate::amounts::money(n, &main);
    rsx! {
        div { class: "w-sum", b { {money(sum(&now, false))} } small { {t("expenses.harcama")} } }
        ul { class: "w-list",
            li { span { class: "grow", {t("expenses.gelir_2")} } small { {money(sum(&now, true))} } }
            li { span { class: "grow", {t("expenses.onceki_donem")} } small { {money(sum(&before, false))} } }
        }
    }
}
#[component]
fn Spent() -> Element {
    let list = entries(&use_context::<Account>().records().records("expenses"));
    if list.is_empty() {
        return rsx! { Nothing { key_of: "summary.bu_ay_harcama_yok" } };
    }
    rsx! { ul { class: "w-list", for e in list.into_iter().take(7) { li { key: "{e.id}", span { class: "grow", {if e.note.is_empty() { label(&e.category) } else { e.note.clone() }} } small { {signed(e.amount, &e.currency, &e.category)} } } } } }
}
/// A note without opening anything.
#[component]
fn Jot() -> Element {
    let account = use_context::<Account>();
    let mut text = use_signal(String::new);
    let save = move |_| {
        let note = json!({"kind": "note", "title": "", "content": text().trim(), "is_done": false, "is_pinned": false, "due_at": null, "tags": [], "has_audio": false});
        let note = note.as_object().cloned().unwrap_or_default();
        if !text().trim().is_empty() && account.put_in("notes", note, account.place("notes")) {
            text.set(String::new());
            account.say(t("widgets.not_kaydedildi"));
        }
    };
    rsx! { textarea { class: "note-text", rows: "4", placeholder: t("widgets.aklindakini_yaz"), aria_label: t("widgets.aklindakini_yaz"), value: "{text}", oninput: move |e| text.set(e.value()) } button { class: "btn primary", disabled: text().trim().is_empty(), onclick: save, {t("ai.kaydet")} } }
}
#[component]
fn Meals() -> Element {
    let mut list: Vec<Doc> = use_context::<Account>()
        .records()
        .records("meals")
        .into_iter()
        .filter(|m| meals::day(m) == Some(today()))
        .collect();
    list.sort_by_key(|m| meals::SLOTS.iter().position(|s| s.0 == meals::slot(m)));
    if list.is_empty() {
        return rsx! { Nothing { key_of: "widgets.ogun_yok" } };
    }
    rsx! { ul { class: "w-list", for m in list { li { key: "{words(&m, \"id\")}", span { class: "grow", {words(&m, "title")} } small { {t(meals::SLOTS.iter().find(|s| s.0 == meals::slot(&m)).map_or("", |s| s.1))} } } } } }
}
#[component]
fn Expiring() -> Element {
    let mut list: Vec<(i64, Doc)> = use_context::<Account>()
        .records()
        .records("fridge")
        .into_iter()
        .filter_map(|f| Some((days_left(words(&f, "expires_at")).filter(|d| *d <= 7)?, f)))
        .collect();
    list.sort_by_key(|f| f.0);
    if list.is_empty() {
        return rsx! { Nothing { key_of: "widgets.tarihi_yakin_yok" } };
    }
    rsx! { ul { class: "w-list", for (left, f) in list.into_iter().take(8) { li { key: "{words(&f, \"id\")}", span { class: "grow", {words(&f, "name")} } small { class: if left <= 1 { "warn" }, {days_away(left)} } } } } }
}
#[component]
fn Boards() -> Element {
    let screen = use_context::<Screen>();
    let plans = use_context::<Account>().records().records("plans");
    let list = boards(&plans);
    if list.is_empty() {
        return rsx! { Nothing { key_of: "planning.henuz_pano_yok" } };
    }
    rsx! { ul { class: "w-list", for b in list.into_iter().take(6) { {
        let id = words(&b, "id").to_owned();
        let done = done_of(progress(&board_cards(&plans, &id)));
        rsx! { li { key: "{id}", button { onclick: { let id = id.clone(); move |_| Goal::Board(id.clone()).open(screen) }, span { {words(&b, "title")} } } Bar { percent: done } small { {percent(done as i64)} } } }
    } } } }
}
/// Something to cook today: another one every day, and on asking.
#[component]
fn Recipe() -> Element {
    let screen = use_context::<Screen>();
    let mut turn = use_signal(|| 0);
    let list = use_context::<Account>().records().records("recipes");
    if list.is_empty() {
        return rsx! { Nothing { key_of: "widgets.tarif_yok" } };
    }
    let r = &list[(today().ordinal0() as usize + turn()) % list.len()];
    let id = words(r, "id").to_owned();
    rsx! { button { class: "link w-pick", onclick: move |_| Goal::Recipe(id.clone()).open(screen), b { {words(r, "title")} } } button { class: "btn small", onclick: move |_| turn += 1, {t("widgets.baska")} } }
}
#[component]
fn Budgets() -> Element {
    let account = use_context::<Account>();
    let client = account.records();
    let day = period_day(account);
    let from = period(today(), day);
    let rows = budget_progress(
        &client.records("budgets"),
        budget_space(account).as_deref(),
        &entries(&client.records("expenses")),
        boundary(from, day, 0),
        boundary(from, day, 1),
    );
    rsx! { if rows.is_empty() { Nothing { key_of: "budgets.henuz_butce_yok" } } else { div { class: "budget-list", for row in rows.into_iter().take(5) { Budget { key: "{row.category}", row } } } } }
}
/// Glasses of water today, on this device only.
#[component]
fn Water() -> Element {
    #[derive(Clone, Serialize, Deserialize)]
    struct Kept {
        day: String,
        glasses: u32,
        goal: u32,
    }
    let mut kept = use_signal(|| {
        platform::kept("water")
            .and_then(|w| serde_json::from_str::<Kept>(&w).ok())
            .unwrap_or(Kept {
                day: String::new(),
                glasses: 0,
                goal: 8,
            })
    });
    let now = today().to_string();
    let glasses = if kept().day == now { kept().glasses } else { 0 };
    let goal = kept().goal;
    let mut set = move |glasses: u32, goal: u32| {
        let next = Kept {
            day: today().to_string(),
            glasses,
            goal: goal.clamp(1, 30),
        };
        platform::keep("water", &serde_json::to_string(&next).unwrap_or_default());
        kept.set(next);
    };
    rsx! {
        div { class: "w-sum", b { {language::with_two("widgets.bardak", glasses, goal)} } }
        Bar { percent: (glasses * 100 / goal).min(100) as usize }
        div { class: "row", button { class: "btn", aria_label: "-1", disabled: glasses == 0, onclick: move |_| set(glasses - 1, goal), Icon { d: icon::MINUS } } button { class: "btn primary", aria_label: "+1", onclick: move |_| set(glasses + 1, goal), Icon { d: icon::PLUS } } span { class: "spacer" }
            button { class: "link", onclick: move |_| set(glasses, goal - 1), {t("widgets.hedef_azalt")} } button { class: "link", onclick: move |_| set(glasses, goal + 1), {t("widgets.hedef_artir")} } }
    }
}
#[component]
fn Dice() -> Element {
    let mut shown = use_signal(|| "—".to_owned());
    let random = |most: u32| {
        u32::from_str_radix(
            &reminote_client::new_id()
                .unwrap_or_default()
                .chars()
                .take(6)
                .collect::<String>(),
            16,
        )
        .unwrap_or(0)
            % most
    };
    rsx! { div { class: "w-sum", role: "status", b { "{shown}" } } div { class: "row", button { class: "btn", onclick: move |_| shown.set((random(6) + 1).to_string()), Icon { d: icon::DICE } } button { class: "btn", onclick: move |_| shown.set(t(if random(2) == 0 { "widgets.yazi" } else { "widgets.tura" })), {t("widgets.yazi_tura")} } } }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layouts() {
        let fresh = read_layout(None);
        assert!(fresh.len() > 5 && read_layout(Some("{")) == fresh);
        let saved = r#"[{"id":"dice","size":9},{"id":"gone","size":1},{"id":"dice","size":1},{"id":"todo","size":2}]"#;
        let list: Vec<_> = read_layout(Some(saved))
            .into_iter()
            .map(|p| (p.id, p.size))
            .collect();
        assert_eq!(list, [("dice".to_owned(), 3), ("todo".to_owned(), 2)]);
        assert!(read_layout(Some("[]")).is_empty());
        assert_eq!(
            [4, 5, 12, 18, 23].map(greeting),
            [
                "home.iyi_geceler",
                "home.gunaydin",
                "home.iyi_gunler",
                "home.iyi_aksamlar",
                "home.iyi_geceler"
            ]
        );
    }
}
