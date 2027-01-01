//! The signed-in window: the bar at the top, the chosen screen and what lies over it.
use crate::{
    comments::{Mentions, TellMentions, unseen},
    files::Files,
    focus::{Focus, Pill, Timer},
    house::{
        counters::Counters,
        expenses::Expenses,
        habits::Habits,
        recurring::Payments,
        stock::{Fridge, Shopping},
    },
    house::{meals::Meals, recipes::Recipes},
    language::{self, t},
    notes::{NoteEditor, Notes},
    plan::{
        agenda::Agenda,
        boards::Planning,
        calendar::Calendar,
        card::CardEditor,
        editor::{Editor, Open},
        items::passed,
        occasion::OccasionEditor,
        tasks::Tasks,
    },
    reminders::Reminders,
    search::Finder,
    session::Account,
    settings::Settings,
    sharing::Sharing,
    sign_in::{Logo, SignOutButton},
    start::Start,
    tools::Tools,
    trash::{Trash, clear_old},
    ui::{Icon, icon},
};
use dioxus::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Home,
    Files,
    Notes,
    Tasks,
    Boards,
    Agenda,
    Calendar,
    Shopping,
    Fridge,
    Recipes,
    Meals,
    Expenses,
    Habits,
    Counters,
    Focus,
    Tools,
    Sharing,
    Settings,
}
type Named = (Tab, &'static str, &'static str);
/// The screens, in groups.
pub const GROUPS: [(&str, &str, &[Named]); 5] = [
    (
        icon::OVERVIEW,
        "home.ana_sayfa",
        &[(Tab::Home, icon::OVERVIEW, "home.ana_sayfa")],
    ),
    (
        icon::TODO,
        "shortcuts.planlama",
        &[
            (Tab::Notes, icon::NOTE, "recipes.notlar"),
            (Tab::Tasks, icon::TODO, "notes.gorevler"),
            (Tab::Boards, icon::KANBAN, "planning.panolar"),
            (Tab::Agenda, icon::BELL, "tasks.ajanda"),
            (Tab::Calendar, icon::CALENDAR, "nav.takvim"),
            (Tab::Files, icon::FOLDER, "nav.dosyalar"),
        ],
    ),
    (
        icon::HOUSE,
        "nav.household",
        &[
            (Tab::Shopping, icon::CART, "food.alisveris"),
            (Tab::Fridge, icon::FRIDGE, "ai.buzdolabi"),
            (Tab::Recipes, icon::BOOK, "trash.tarifler"),
            (Tab::Meals, icon::UTENSILS, "nav.yemek_plani"),
            (Tab::Expenses, icon::WALLET, "home.harcamalar"),
        ],
    ),
    (
        icon::HABIT,
        "nav.takip",
        &[
            (Tab::Habits, icon::HABIT, "nav.aliskanliklar"),
            (Tab::Counters, icon::HOURGLASS, "nav.gun_sayaclari"),
            (Tab::Focus, icon::TIMER, "nav.odak"),
        ],
    ),
    (
        icon::GRID,
        "nav.tools",
        &[(Tab::Tools, icon::GRID, "nav.tools")],
    ),
];
#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Month,
    Week,
}
/// What is on the screen; every part of it can change that.
#[derive(Clone, Copy)]
pub struct Screen {
    pub tab: Signal<Tab>,
    pub look: Signal<Look>,
    pub editor: Signal<Option<Open>>,
    /// The planning board that is open.
    pub board: Signal<Option<String>>,
    /// The recipe that is open.
    pub recipe: Signal<Option<String>>,
    /// The file that is open.
    pub file: Signal<Option<String>>,
    /// It is shown as a tree.
    pub tree: Signal<bool>,
}
#[component]
pub fn Home() -> Element {
    let mut account = use_context::<Account>();
    let mut screen = use_context_provider(|| Screen {
        tab: Signal::new(Tab::Home),
        file: Signal::new(None),
        look: Signal::new(Look::Month),
        editor: Signal::new(None),
        board: Signal::new(None),
        recipe: Signal::new(None),
        tree: Signal::new(false),
    });
    let mut menu = use_signal(|| false);
    let mut mentions = use_signal(|| false);
    let mut trash = use_signal(|| false);
    let mut finding = use_signal(|| false);
    let timer = use_context_provider(Timer::new);
    use_future(move || timer.run(account));
    let fresh = unseen(account);
    // Special days that have gone by move on by themselves.
    use_effect(move || {
        let client = account.records();
        if client.is_ready() {
            clear_old(account);
            account.move_on(passed(client.records("notes")));
        }
    });
    let client = account.records();
    let unsent = client.unsent().unwrap_or_default();
    let invited = client.listed().1.len();
    let offline = (account.offline)();
    let tab = (screen.tab)();
    rsx! {
        header { class: "top",
            div { class: "brand", Logo {} "Reminote" }
            nav { class: "nav plan-tabs", aria_label: t("main.ana_gezinme"),
                for (d, label, tabs) in GROUPS {
                    a { class: if tabs.iter().any(|x| x.0 == tab) { "on" }, role: "button", tabindex: "0", onclick: move |_| if !tabs.iter().any(|x| x.0 == tab) { screen.tab.set(tabs[0].0) }, Icon { d } span { {t(label)} } }
                }
            }
            div { class: "state",
                if offline { {t("main.baglanti_yok")} }
                // Nothing to say while a change is just on its way.
                if offline && unsent > 0 { " · {unsent}" }
            }
            button { class: "btn small", title: t("main.ara"), aria_label: t("main.ara"), onclick: move |_| finding.set(true), Icon { d: icon::SEARCH } }
            Pill { onopen: move |_| screen.tab.set(Tab::Focus) }
            if fresh > 0 { button { class: "btn small primary", title: t("comments.bahsetmeler"), aria_label: t("comments.bahsetmeler"), onclick: move |_| mentions.set(true), Icon { d: icon::AT } "{fresh}" } }
            if invited > 0 { button { class: "btn small primary", title: t("sharing.davetler"), aria_label: t("sharing.davetler"), onclick: move |_| screen.tab.set(Tab::Sharing), Icon { d: icon::USERS } "{invited}" } }
            div { class: "menu",
                button { class: "btn account", aria_expanded: menu(), onclick: move |_| menu.toggle(), {client.email().unwrap_or_else(|| t("main.hesap_menusu"))} }
                if menu() { div { class: "menu-list", button { onclick: move |_| { menu.set(false); mentions.set(true) }, {t("comments.bahsetmeler")} } button { onclick: move |_| { menu.set(false); screen.tab.set(Tab::Sharing) }, {t("sharing.ortak_alanlar")} } button { onclick: move |_| { menu.set(false); screen.tab.set(Tab::Settings) }, {t("settings.baslik")} } button { onclick: move |_| { menu.set(false); trash.set(true) }, {t("nav.cop_kutusu")} } SignOutButton {} } }
            }
        }
        main { id: "view", class: "plan",
            if (account.failed)() { div { class: "error", role: "alert", {t("main.bir_seyler_ters_gitti_tekrar_deneyin")} } }
            if (account.refused)() > 0 {
                div { class: "error", role: "alert", {language::with("sync.kayitlar_reddedildi", (account.refused)())} }
                button { class: "link", onclick: move |_| account.refused.set(0), {t("ui.tamam")} }
            }
            div { class: "subtabs", role: "navigation",
                for (to, d, label) in GROUPS.iter().find(|g| g.2.len() > 1 && g.2.iter().any(|x| x.0 == tab)).map_or(&[][..], |g| g.2).iter().copied() {
                    button { key: "{label}", class: if to == tab { "chip on" } else { "chip" }, aria_pressed: to == tab, onclick: move |_| screen.tab.set(to), Icon { d } {t(label)} }
                }
            }
            match tab {
                Tab::Notes => rsx! { Notes {} },
                Tab::Recipes => rsx! { Recipes {} },
                Tab::Meals => rsx! { Meals {} },
                Tab::Home => rsx! { Start {} },
                Tab::Files => rsx! { Files {} },
                Tab::Sharing => rsx! { Sharing {} },
                Tab::Settings => rsx! { Settings {} },
                Tab::Focus => rsx! { Focus {} },
                Tab::Tools => rsx! { Tools {} },
                Tab::Tasks => rsx! { Tasks {} },
                Tab::Boards => rsx! { Planning {} },
                Tab::Agenda => rsx! { Agenda {} },
                Tab::Calendar => rsx! { Calendar {} },
                Tab::Shopping => rsx! { Shopping {} },
                Tab::Fridge => rsx! { Fridge {} },
                Tab::Expenses => rsx! { Expenses {} },
                Tab::Habits => rsx! { Habits {} },
                Tab::Counters => rsx! { Counters {} },
            }
        }
        if let Some(note) = (account.note)() { div { class: "said", role: "status", "{note}" } }
        match (screen.editor)() {
            Some(Open::Card(id)) => rsx! { CardEditor { key: "{id}", id, onclose: move |_| screen.editor.set(None) } },
            Some(open @ (Open::Note(_) | Open::NewNote { .. })) => rsx! { NoteEditor { key: "{open:?}", open, onclose: move |_| screen.editor.set(None) } },
            Some(Open::Occasion) => rsx! { OccasionEditor { onclose: move |_| screen.editor.set(None) } },
            Some(open) => rsx! { Editor { open, onclose: move |_| screen.editor.set(None) } },
            None => rsx! {},
        }
        if mentions() { Mentions { onclose: move |_| mentions.set(false), onopen: move |open| { mentions.set(false); screen.editor.set(Some(open)) } } }
        if finding() { Finder { onclose: move |_| finding.set(false) } }
        if trash() { Trash { onclose: move |_| trash.set(false) } }
        Reminders {}
        Payments {}
        TellMentions {}
        if crate::platform::HAS_WINDOWS { crate::shelf::Follow {} }
    }
}
