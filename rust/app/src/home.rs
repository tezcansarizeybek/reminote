//! The signed-in window: the bar at the top, the chosen screen and what lies over it.
use crate::{
    language::{self, t},
    plan::{
        agenda::Agenda,
        calendar::Calendar,
        editor::{Editor, Open},
        items::passed,
        tasks::Tasks,
    },
    session::Account,
    sign_in::{Logo, SignOutButton},
    ui::{Icon, icon},
};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Tasks,
    Agenda,
    Calendar,
}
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
}
#[component]
pub fn Home() -> Element {
    let mut account = use_context::<Account>();
    let mut screen = use_context_provider(|| Screen {
        tab: Signal::new(Tab::Tasks),
        look: Signal::new(Look::Month),
        editor: Signal::new(None),
    });
    let mut menu = use_signal(|| false);
    // Special days that have gone by move on by themselves.
    use_effect(move || {
        let client = account.records();
        if client.is_ready() {
            account.move_on(passed(client.records("notes")));
        }
    });
    let client = account.records();
    let unsent = client.unsent().unwrap_or_default();
    let offline = (account.offline)();
    let tab = (screen.tab)();
    rsx! {
        header { class: "top",
            div { class: "brand", Logo {} "Reminote" }
            nav { class: "nav plan-tabs", aria_label: t("main.ana_gezinme"),
                for (to, d, label) in [(Tab::Tasks, icon::TODO, "notes.gorevler"), (Tab::Agenda, icon::BELL, "tasks.ajanda"), (Tab::Calendar, icon::CALENDAR, "nav.takvim")] {
                    a { class: if to == tab { "on" }, role: "button", tabindex: "0", onclick: move |_| screen.tab.set(to), Icon { d } span { {t(label)} } }
                }
            }
            div { class: "state",
                if offline { {t("main.baglanti_yok")} }
                // Nothing to say while a change is just on its way.
                if offline && unsent > 0 { " · {unsent}" }
            }
            div { class: "menu",
                button { class: "btn account", aria_expanded: menu(), onclick: move |_| menu.toggle(), {client.email().unwrap_or_else(|| t("main.hesap_menusu"))} }
                if menu() { div { class: "menu-list", SignOutButton {} } }
            }
        }
        main { id: "view", class: "plan",
            if (account.failed)() { div { class: "error", role: "alert", {t("main.bir_seyler_ters_gitti_tekrar_deneyin")} } }
            if (account.refused)() > 0 {
                div { class: "error", role: "alert", {language::with("sync.kayitlar_reddedildi", (account.refused)())} }
                button { class: "link", onclick: move |_| account.refused.set(0), {t("ui.tamam")} }
            }
            match tab {
                Tab::Tasks => rsx! { Tasks {} },
                Tab::Agenda => rsx! { Agenda {} },
                Tab::Calendar => rsx! { Calendar {} },
            }
        }
        if let Some(note) = (account.note)() { div { class: "note", role: "status", "{note}" } }
        if let Some(open) = (screen.editor)() { Editor { open, onclose: move |_| screen.editor.set(None) } }
    }
}
