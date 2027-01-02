//! Reminote's client in Rust: the web client's look and texts, drawn by Blitz on desktops and by the browser on
//! the web.
mod admin;
mod ads;
mod amounts;
mod assistant;
mod backup;
mod code;
mod comments;
mod files;
mod focus;
mod history;
mod home;
mod house;
mod language;
mod layouts;
mod lock;
mod markdown;
mod meeting;
mod menu;
mod notes;
mod office;
mod opened;
mod pictures;
mod plan;
mod platform;
mod reminders;
mod rich;
mod search;
mod senses;
mod session;
mod settings;
mod sharing;
mod shelf;
mod sign_in;
mod sky;
mod start;
mod sums;
mod templates;
mod tools;
mod trash;
mod ui;
mod weather;
mod widgets;
mod workbook;

use dioxus::prelude::*;
use language::t;
use lock::{Lock, Locked};
use reminote_client::Client;
use session::{Account, Screen};
use std::rc::Rc;

const STYLES: [&str; 20] = [
    include_str!("../../../web/src/style.css"),
    include_str!("../../../web/src/components.css"),
    include_str!("../../../web/src/pages.css"),
    include_str!("../../../web/src/calendar.css"),
    include_str!("../../../web/src/reminder-card.css"),
    include_str!("../../../web/src/budgets.css"),
    include_str!("../../../web/src/recurring.css"),
    include_str!("../../../web/src/habits.css"),
    include_str!("../../../web/src/counters.css"),
    include_str!("../../../web/src/comments.css"),
    include_str!("../../../web/src/meals.css"),
    include_str!("../../../web/src/focus.css"),
    include_str!("../../../web/src/trash.css"),
    include_str!("../../../web/src/tools.css"),
    include_str!("../../../web/src/templates.css"),
    include_str!("../../../web/src/home.css"),
    include_str!("../../../web/src/assistants.css"),
    include_str!("../../../web/src/ads.css"),
    include_str!("../../../web/src/fridge-scan.css"),
    include_str!("app.css"),
];

pub fn run() {
    platform::launch(App);
}
#[component]
fn App() -> Element {
    let mut account = use_signal(|| None);
    use_future(move || async move {
        let store = platform::open_store().await;
        let client =
            store.and_then(|s| Client::new(platform::config(), s).map_err(|e| format!("{e:?}")));
        account.set(Some(client.map(|c| Account::new(Rc::new(c)))));
    });
    rsx! {
        for css in STYLES { style { {css} } }
        div { dir: if language::right_to_left() { "rtl" } else { "ltr" }, lang: language::current(),
            match account() {
                None => rsx! {},
                Some(Ok(account)) => rsx! { Signed { account } },
                // Another copy of the app, a full disk, a folder that cannot be written
                Some(Err(e)) => rsx! { sign_in::Message { title: "Reminote", text: e } },
            }
        }
    }
}
#[component]
fn Signed(account: Account) -> Element {
    let account = use_context_provider(|| account);
    use_future(move || account.run());
    let lock = use_context_provider(Lock::new);
    use_future(move || lock.watch());
    let locked = (lock.closed)() && (account.screen)() != Screen::SignIn;
    match (account.screen)() {
        Screen::Opening => {
            rsx! { sign_in::Message { title: t("main.aciliyor"), text: t("main.sifreli_kayitlariniz_hazirlaniyor") } }
        }
        Screen::Moving(percent) => rsx! {
            sign_in::Message { title: language::with("main.veriler_tasiniyor", percent), text: t("main.tasima_bir_kez") }
        },
        Screen::Failed(text) => {
            rsx! { sign_in::Message { title: t("main.baglanti_kurulamadi"), text: t(text), retry: true } }
        }
        Screen::SignIn => rsx! { sign_in::SignInForm {} },
        Screen::Key => rsx! { sign_in::KeyForm {} },
        // What is open stays as it was behind the lock.
        Screen::Home => rsx! {
            div { class: if locked { "locked" } else { "window" }, onpointerdown: move |_| lock.touch(), onkeydown: move |_| lock.touch(), home::Home {} }
            if locked { Locked {} }
        },
    }
}
