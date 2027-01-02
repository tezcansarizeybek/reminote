//! The account, its privacy and the app itself (web/src/settings.ts).
use crate::{
    ads::{Offer, status},
    backup::Backup,
    language::{t, with},
    lock::LockSettings,
    platform,
    session::Account,
    sign_in::{LanguagePicker, SignOutButton},
    trash::Trash,
    ui::{Icon, Sheet, icon},
};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Lock,
    Key,
    Backup,
    Trash,
}
#[component]
fn Row(
    d: &'static str,
    title: String,
    #[props(default)] hint: String,
    onclick: EventHandler<()>,
) -> Element {
    rsx! {
        button { r#type: "button", class: "set-row", onclick: move |_| onclick(()),
            span { class: "set-icon", Icon { d } }
            span { class: "grow", b { "{title}" } if !hint.is_empty() { small { "{hint}" } } }
            Icon { d: icon::CHEVRON }
        }
    }
}
#[component]
pub fn Settings() -> Element {
    let account = use_context::<Account>();
    let mut open = use_signal(|| None::<Part>);
    let mut may_ask = use_signal(platform::may_ask_to_notify);
    let close = move |()| open.set(None);
    // What changed on another device or at the payment page
    use_future(move || account.ask_about_me());
    rsx! {
        div { class: "column-page settings",
            h1 { class: "page-title", {t("settings.baslik")} }
            Offer {}
            section { class: "set-group", h2 { {t("settings.hesap")} }
                div { class: "set-rows",
                    div { class: "set-row", span { class: "set-icon", Icon { d: icon::USER } } span { class: "grow", b { {account.client().email().unwrap_or_default()} } } div { SignOutButton {} } }
                    div { class: "set-row", span { class: "set-icon", Icon { d: icon::EYE_OFF } } span { class: "grow", b { {t("ads.durum")} } small { role: "status", {t(status((account.me)().as_ref()))} } } }
                    div { class: "set-row", span { class: "set-icon", Icon { d: icon::GLOBE } } span { class: "grow", LanguagePicker {} } }
                }
            }
            section { class: "set-group", h2 { {t("settings.gizlilik")} }
                div { class: "set-rows",
                    Row { d: icon::LOCK, title: t("lock.baslik"), hint: t("lock.aciklama"), onclick: move |()| open.set(Some(Part::Lock)) }
                    Row { d: icon::SHIELD, title: t("main.kurtarma_anahtarini_goster"), hint: t("settings.anahtar_aciklama"), onclick: move |()| open.set(Some(Part::Key)) }
                    Row { d: icon::SAVE, title: t("trash.yedekleme"), hint: t("trash.yedek_aciklama"), onclick: move |()| open.set(Some(Part::Backup)) }
                }
            }
            section { class: "set-group", h2 { {t("settings.uygulama")} }
                div { class: "set-rows",
                    if may_ask() { Row { d: icon::BELL, title: t("tasks.bildirimleri_ac"), onclick: move |()| { spawn(async move { platform::ask_to_notify().await; may_ask.set(platform::may_ask_to_notify()) }); } } }
                    Row { d: icon::TRASH, title: t("nav.cop_kutusu"), onclick: move |()| open.set(Some(Part::Trash)) }
                }
                p { class: "muted", {with("update.surum", env!("CARGO_PKG_VERSION"))} }
            }
        }
        match open() {
            Some(Part::Lock) => rsx! { LockSettings { onclose: close } },
            Some(Part::Key) => rsx! { Key { onclose: close } },
            Some(Part::Backup) => rsx! { Backup { onclose: close } },
            Some(Part::Trash) => rsx! { Trash { onclose: close } },
            None => rsx! {},
        }
    }
}
#[component]
fn Key(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let key = account.client().recovery_key().unwrap_or_default();
    rsx! {
        Sheet { title: t("main.kurtarma_anahtari"), onclose,
            p { {t("main.kurtarma_anahtariniz_guvenli_bir_yerde_saklayin")} }
            div { class: "invite-row",
                input { r#type: "text", readonly: true, aria_label: t("main.kurtarma_anahtari"), value: "{key}" }
                button { class: "btn", onclick: { let key = key.clone(); move |_| account.say(t(if platform::copy(&key) { "notes.panoya_kopyalandi" } else { "notes.kopyalanamadi" })) }, Icon { d: icon::COPY } }
            }
        }
    }
}
