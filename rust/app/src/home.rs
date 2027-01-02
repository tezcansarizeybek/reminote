//! The signed-in window: the bar at the top, the chosen screen and what lies over it.
use crate::{
    admin::Admin,
    ads::AdSlot,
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
    menu::{Menu, MenuLayer},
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
    platform,
    reminders::Reminders,
    search::Finder,
    session::Account,
    settings::Settings,
    sharing::Sharing,
    sign_in::{Logo, SignOutButton},
    start::Start,
    tools::Tools,
    trash::{Trash, clear_old},
    ui::{Icon, Line, Sheet, icon},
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
    Admin,
}
type Named = (Tab, &'static str, &'static str);
/// The screens, in groups; the first `NEAR` are in the bar, the others under "More".
pub const GROUPS: [(&str, &str, &[Named]); 7] = [
    (
        icon::OVERVIEW,
        "home.ana_sayfa",
        &[(Tab::Home, icon::OVERVIEW, "home.ana_sayfa")],
    ),
    (
        icon::NOTE,
        "shortcuts.planlama",
        &[
            (Tab::Notes, icon::NOTE, "recipes.notlar"),
            (Tab::Tasks, icon::TODO, "notes.gorevler"),
            (Tab::Boards, icon::KANBAN, "planning.panolar"),
            (Tab::Calendar, icon::CALENDAR, "nav.takvim"),
            (Tab::Agenda, icon::CALENDAR, "tasks.ajanda"),
        ],
    ),
    (
        icon::HOUSE,
        "nav.household",
        &[
            (Tab::Shopping, icon::CART, "food.alisveris"),
            (Tab::Fridge, icon::FRIDGE, "ai.buzdolabi"),
            (Tab::Recipes, icon::BOOK, "home.tarifler"),
            (Tab::Meals, icon::UTENSILS, "nav.yemek_plani"),
        ],
    ),
    (
        icon::FOLDER,
        "nav.dosyalar",
        &[(Tab::Files, icon::FOLDER, "nav.dosyalar")],
    ),
    (
        icon::WALLET,
        "home.harcamalar",
        &[(Tab::Expenses, icon::WALLET, "home.harcamalar")],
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
/// The computer's own window has room for the files as well.
const NEAR: usize = if platform::HAS_WINDOWS { 4 } else { 3 };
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
    /// What is typed into the search at the top, for the screen below it.
    pub query: Signal<String>,
    /// The add button was pressed; the screen that is open takes it (`use_add`).
    pub add: Signal<bool>,
    /// Whose notes are shown (`menu::use_scope`).
    pub scope: Signal<String>,
}
/// What the add button does on this screen.
pub fn use_add(mut act: impl FnMut() + 'static) {
    let mut add = use_context::<Screen>().add;
    use_effect(move || {
        if add() {
            add.set(false);
            act();
        }
    });
}
impl Tab {
    /// What can be searched here; nothing where the search of everything is offered instead.
    fn hint(self) -> Option<&'static str> {
        Some(match self {
            Self::Notes => "home.notlarda_ara",
            Self::Tasks => "tasks.search",
            Self::Boards => "planning.panolarda_ara",
            Self::Agenda | Self::Calendar => "tasks.ajandada_ara",
            Self::Shopping => "shopping.listede_ara",
            Self::Fridge => "fridge.buzdolabinda_ara",
            Self::Recipes => "recipes.tariflerde_veya_malzemelerde_ara",
            Self::Meals => "meals.search",
            Self::Expenses => "expenses.harcamalarda_ara",
            Self::Habits => "habits.aliskanliklarda_ara",
            Self::Counters => "counters.sayaclarda_ara",
            Self::Files => "main.ara_2",
            _ => return None,
        })
    }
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
        query: Signal::new(String::new()),
        add: Signal::new(false),
        scope: Signal::new(platform::kept("scope").unwrap_or_else(|| "personal".into())),
    });
    use_context_provider(Menu::new);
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
    use_hook(platform::search_by_key);
    let tab = (screen.tab)();
    let group = GROUPS.iter().find(|g| g.2.iter().any(|x| x.0 == tab));
    let heading = match (group, tab) {
        (Some(group), _) => t(group.1),
        (None, Tab::Sharing) => t("sharing.ortak_alanlar"),
        (None, Tab::Admin) => t("main.yonetim"),
        _ => t("settings.baslik"),
    };
    // One screen without others beside it has its name in the bar only, as the web client does.
    let beside = group.map_or(&[][..], |g| g.2);
    let current = if tab == Tab::Agenda {
        Tab::Calendar
    } else {
        tab
    };
    rsx! {
        Top { heading: heading.clone(), fresh, onfind: move |()| finding.set(true), onmentions: move |()| mentions.set(true), ontrash: move |()| trash.set(true) }
        main { id: "view", class: "plan",
            if (account.failed)() { div { class: "error", role: "alert", {t("main.bir_seyler_ters_gitti_tekrar_deneyin")} } }
            if (account.refused)() > 0 {
                div { class: "error", role: "alert", {language::with("sync.kayitlar_reddedildi", (account.refused)())} }
                button { class: "link", onclick: move |_| account.refused.set(0), {t("ui.tamam")} }
            }
            if beside.len() > 1 {
                h1 { class: "page-title", "{heading}" }
                nav { class: "section-nav", aria_label: "{heading}",
                    for (to, d, label) in beside.iter().copied().filter(|x| x.0 != Tab::Agenda) {
                        a { key: "{label}", role: "button", tabindex: "0", "aria-current": if to == current { "page" }, onclick: move |_| screen.tab.set(to), Icon { d } {t(label)} }
                    }
                }
            }
            section { class: "screen",
                match tab {
                    Tab::Notes => rsx! { Notes {} },
                    Tab::Recipes => rsx! { Recipes {} },
                    Tab::Meals => rsx! { Meals {} },
                    Tab::Home => rsx! { Start {} },
                    Tab::Files => rsx! { Files {} },
                    Tab::Sharing => rsx! { Sharing {} },
                    Tab::Settings => rsx! { Settings {} },
                    Tab::Admin => rsx! { Admin {} },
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
        }
        AdSlot {}
        // It would lie over the buttons of the file that is open.
        if !matches!(tab, Tab::Sharing | Tab::Settings | Tab::Admin | Tab::Tools | Tab::Focus) && !(tab == Tab::Files && (screen.file)().is_some()) {
            button { class: "app-fab btn primary", onclick: move |_| if tab == Tab::Home { screen.editor.set(Some(Open::empty())) } else { screen.add.set(true) }, Icon { d: icon::PLUS } span { {t("admin.ekle")} } }
        }
        if let Some(note) = (account.note)() { div { class: "said", role: "status", "{note}" } }
        match (screen.editor)() {
            Some(Open::Card(id)) => rsx! { CardEditor { key: "{id}", id, onclose: move |_| screen.editor.set(None) } },
            Some(open @ (Open::Note(_) | Open::NewNote { .. })) => rsx! { NoteEditor { key: "{open:?}", open, onclose: move |_| screen.editor.set(None) } },
            Some(Open::Occasion) => rsx! { OccasionEditor { onclose: move |_| screen.editor.set(None) } },
            Some(open) => rsx! { Editor { open, onclose: move |_| screen.editor.set(None) } },
            None => rsx! {},
        }
        MenuLayer {}
        if mentions() { Mentions { onclose: move |_| mentions.set(false), onopen: move |open| { mentions.set(false); screen.editor.set(Some(open)) } } }
        if finding() { Finder { onclose: move |_| finding.set(false) } }
        if trash() { Trash { onclose: move |_| trash.set(false) } }
        Reminders {}
        Payments {}
        TellMentions {}
        if platform::HAS_WINDOWS { crate::shelf::Follow {} }
    }
}
/// The bar: the ways to the screens, the search and the account.
#[component]
fn Top(
    heading: String,
    fresh: usize,
    onfind: EventHandler<()>,
    onmentions: EventHandler<()>,
    ontrash: EventHandler<()>,
) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let (mut menu, mut more) = (use_signal(|| false), use_signal(|| false));
    // On a phone the search takes the place of the name of the screen.
    let mut searching = use_signal(|| false);
    use_effect(move || {
        (screen.tab)();
        screen.query.set(String::new());
        searching.set(false);
    });
    let client = account.records();
    let unsent = client.unsent().unwrap_or_default();
    let invited = client.listed().1.len();
    let offline = (account.offline)();
    let tab = (screen.tab)();
    let holds = move |tabs: &[Named]| tabs.iter().any(|x| x.0 == tab);
    let (near, far) = GROUPS.split_at(NEAR);
    let far_on = far.iter().any(|g| holds(g.2));
    let go = move |to: Tab| {
        menu.set(false);
        more.set(false);
        screen.tab.set(to);
    };
    let hint = tab.hint().map(t);
    let here = hint.is_some();
    let typed = move |v: String| screen.query.set(v);
    rsx! {
        header { class: if searching() { "top searching" } else { "top" },
            div { class: "brand", role: "button", onclick: { let mut go = go; move |_| go(Tab::Home) }, Logo {} "Reminote" }
            nav { class: "nav plan-tabs", aria_label: t("main.ana_gezinme"),
                for (d, label, tabs) in near.iter().copied() {
                    a { key: "{label}", class: if holds(tabs) { "on" }, role: "button", tabindex: "0", title: t(label), onclick: { let mut go = go; move |_| if !holds(tabs) { go(tabs[0].0) } }, Icon { d } span { class: "label", {t(label)} } }
                }
                button { class: if far_on { "nav-more on" } else { "nav-more" }, r#type: "button", aria_haspopup: "dialog", onclick: move |_| more.set(true), Icon { d: icon::GRID } span { class: "label", {t("main.daha_fazla")} } }
            }
            div { class: "top-title", "{heading}" }
            button { class: "icon-btn search-toggle", r#type: "button", aria_label: t("main.ara"), onclick: move |_| if here { searching.set(true) } else { onfind(()) }, Icon { d: icon::SEARCH } }
            if let Some(hint) = hint {
                div { class: "top-search", Icon { d: icon::SEARCH }
                    // Made anew when it takes the whole bar, so that it can be written in at once.
                    for alone in [searching()] { Line { key: "{alone}", value: (screen.query)(), hint: hint.clone(), first: alone, oninput: typed } }
                    if searching() || !(screen.query)().is_empty() {
                        button { class: "search-clear", r#type: "button", aria_label: t("create.kapat"), onclick: move |_| { screen.query.set(String::new()); searching.set(false) }, Icon { d: icon::CLOSE } }
                    } else if cfg!(target_arch = "wasm32") { kbd { class: "search-kbd", "aria-hidden": "true", "/" } }
                }
            } else {
                button { class: "top-search search-all", r#type: "button", aria_haspopup: "dialog", onclick: move |_| onfind(()), Icon { d: icon::SEARCH } span { {t("palette.komut_ya_da_kayit_ara")} }
                    if cfg!(target_arch = "wasm32") { kbd { class: "search-kbd", "aria-hidden": "true", "/" } }
                }
            }
            // Nothing to say while a change is just on its way.
            if offline { div { class: "state", {t("main.baglanti_yok")} if unsent > 0 { " · {unsent}" } } }
            Pill { onopen: move |_| screen.tab.set(Tab::Focus) }
            div { class: "menu",
                button { class: "btn", r#type: "button", title: t("main.hesap_menusu"), aria_label: t("main.hesap_menusu"), aria_expanded: menu(), onclick: move |_| menu.toggle(), Icon { d: icon::MENU } if fresh + invited > 0 { span { class: "badge-dot" } } }
                if menu() {
                    div { class: "menu-catch", onclick: move |_| menu.set(false) }
                    div { class: "menu-list",
                        div { class: "who", {client.email().unwrap_or_default()} }
                        button { onclick: { let mut go = go; move |_| go(Tab::Settings) }, {t("settings.baslik")} }
                        if (account.me)().is_some_and(|me| me.admin) { button { onclick: { let mut go = go; move |_| go(Tab::Admin) }, {t("main.yonetim")} } }
                        button { onclick: { let mut go = go; move |_| go(Tab::Sharing) }, {t("sharing.ortak_alanlar")} if invited > 0 { span { class: "badge-count", "{invited}" } } }
                        button { onclick: move |_| { menu.set(false); onmentions(()) }, {t("comments.bahsetmeler")} if fresh > 0 { span { class: "badge-count", "{fresh}" } } }
                        button { onclick: move |_| { menu.set(false); onfind(()) }, {t("main.ara")} }
                        button { onclick: move |_| { menu.set(false); ontrash(()) }, {t("nav.cop_kutusu")} }
                        SignOutButton {}
                    }
                }
            }
        }
        if more() {
            Sheet { title: t("main.daha_fazla"), class: "more-sheet", onclose: move |_| more.set(false),
                div { class: "more-grid",
                    for (d, label, tabs) in far.iter().copied() {
                        button { key: "{label}", class: if holds(tabs) { "more-link on" } else { "more-link" }, r#type: "button", onclick: { let mut go = go; move |_| go(tabs[0].0) }, Icon { d } span { {t(label)} } }
                    }
                }
            }
        }
    }
}
