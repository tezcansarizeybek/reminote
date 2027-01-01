//! Signing in, and the recovery key when nothing else opens the account.
use crate::{
    language::{self, t},
    platform,
    session::{Account, reason},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use dioxus::{core::spawn_forever, html::NamedKey, prelude::*};
use reminote_client::SignIn;

const LOGO: &[u8] = include_bytes!("../../../web/public/icon.png");

#[component]
pub fn Logo() -> Element {
    let src = use_hook(|| format!("data:image/png;base64,{}", STANDARD.encode(LOGO)));
    rsx! { img { class: "logo", src, alt: "" } }
}
/// The renderer has no `select` of its own yet.
#[component]
fn LanguagePicker() -> Element {
    let mut open = use_signal(|| false);
    let name = language::all()
        .find(|l| l.0 == language::current())
        .map_or("", |l| l.1);
    rsx! {
        div { class: "language-picker menu",
            span { {t("common.language")} }
            button { class: "btn", r#type: "button", aria_expanded: open(), onclick: move |_| open.toggle(), "{name}" }
            if open() {
                div { class: "menu-list languages",
                    for (code, name) in language::all() {
                        button { r#type: "button", lang: code, onclick: move |_| { language::select(code); open.set(false); }, "{name}" }
                    }
                }
            }
        }
    }
}
#[component]
fn Panel(title: String, children: Element) -> Element {
    rsx! { div { class: "center", div { class: "panel", Logo {} h1 { "{title}" } {children} } } }
}
#[component]
pub fn Message(title: String, text: String, #[props(default)] retry: bool) -> Element {
    rsx! {
        Panel { title,
            p { "{text}" }
            if retry { Retry {} }
        }
    }
}
#[component]
fn Retry() -> Element {
    let account = use_context::<Account>();
    rsx! {
        button { class: "btn primary wide", onclick: move |_| async move { account.open().await }, {t("notes.yeniden_dene")} }
        SignOutButton {}
    }
}
/// Asks first when records written here have not reached the server: they go with this device's copy.
#[component]
pub fn SignOutButton() -> Element {
    let account = use_context::<Account>();
    let mut asked = use_signal(|| None::<usize>);
    let leave = move |_| match account.client().unsent().unwrap_or(1) {
        0 => account.sign_out(),
        n => asked.set(Some(n)),
    };
    rsx! {
        if let Some(n) = asked() {
            p { class: "error", role: "alert", {language::with("main.gonderilmemis_kayitlar", n)} }
            div { class: "row",
                button { class: "btn", r#type: "button", onclick: move |_| asked.set(None), {t("ai.vazgec")} }
                button { class: "btn danger", r#type: "button", onclick: move |_| account.sign_out(), {t("main.cikis_yap")} }
            }
        } else {
            button { class: "btn wide", r#type: "button", onclick: leave, {t("main.cikis_yap")} }
        }
    }
}
#[derive(Clone, Copy)]
enum Way {
    Enter,
    Register,
    Google,
    Reset,
}
#[component]
pub fn SignInForm() -> Element {
    let account = use_context::<Account>();
    let mut email = use_signal(String::new);
    let mut password = use_signal(String::new);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut go = move |way: Way| {
        if busy() {
            return;
        }
        message.set(String::new());
        if email().trim().is_empty() && !matches!(way, Way::Google) {
            return message.set(t("main.once_e_posta_adresinizi_yazin"));
        }
        busy.set(true);
        // Not tied to this form, which is gone once the account opens.
        spawn_forever(async move {
            let client = account.client();
            let (email, password) = (email.peek().clone(), password.peek().clone());
            let done = match way {
                Way::Enter => {
                    client
                        .sign_in(SignIn::Password {
                            email: &email,
                            password: &password,
                        })
                        .await
                }
                Way::Register => {
                    client
                        .sign_in(SignIn::Register {
                            email: &email,
                            password: &password,
                        })
                        .await
                }
                Way::Google => match platform::google_token().await {
                    Some(id_token) => {
                        client
                            .sign_in(SignIn::Google {
                                id_token: &id_token,
                            })
                            .await
                    }
                    None => return busy.set(false),
                },
                Way::Reset => client.reset_password(&email).await,
            };
            busy.set(false);
            match (done, way) {
                (Err(e), _) => message.set(reason(&e)),
                (Ok(()), Way::Reset) => {
                    message.set(t("main.sifre_sifirlama_baglantisi_gonderildi"))
                }
                (Ok(()), _) => account.open().await,
            }
        });
    };
    let on_enter = move |e: KeyboardEvent| {
        if e.key() == Key::Named(NamedKey::Enter) {
            e.prevent_default();
            go(Way::Enter);
        }
    };
    rsx! {
        div { class: "center", div { class: "panel",
            LanguagePicker {}
            Logo {}
            h1 { "Reminote" }
            p { {t("main.notlariniz_gorevleriniz_buzdolabiniz_ve_alisveris_li")} }
            label { class: "field", {t("main.e_posta")}
                input { r#type: "email", value: "{email}", oninput: move |e| email.set(e.value()), onkeydown: on_enter }
            }
            label { class: "field", {t("main.sifre")}
                input { r#type: "password", value: "{password}", oninput: move |e| password.set(e.value()), onkeydown: on_enter }
            }
            div { class: "error", role: "alert", "{message}" }
            button { class: "btn primary wide", disabled: busy(), onclick: move |_| go(Way::Enter), {t("main.giris_yap")} }
            div { class: "row between", style: "margin-top:10px",
                button { class: "link", disabled: busy(), onclick: move |_| go(Way::Register), {t("main.hesap_olustur")} }
                button { class: "link", disabled: busy(), onclick: move |_| go(Way::Reset), {t("main.sifremi_unuttum")} }
            }
            if platform::GOOGLE {
                div { class: "divider", {t("main.veya")} }
                button { class: "btn wide", disabled: busy(), onclick: move |_| go(Way::Google), {t("main.google_ile_devam_et")} }
            }
        } }
    }
}
#[component]
pub fn KeyForm() -> Element {
    let account = use_context::<Account>();
    let mut key = use_signal(String::new);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut unlock = move || {
        if busy() {
            return;
        }
        busy.set(true);
        message.set(String::new());
        spawn_forever(async move {
            let typed = key.peek().clone();
            let fits = account.client().unlock(&typed).await;
            busy.set(false);
            match fits {
                Ok(true) => account.enter(),
                Ok(false) => message.set(t("main.anahtar_bu_hesaba_ait_degil")),
                Err(e) => message.set(reason(&e)),
            }
        });
    };
    rsx! {
        div { class: "center", div { class: "panel",
            LanguagePicker {}
            Logo {}
            h1 { {t("main.kurtarma_anahtari")} }
            p { {language::with("main.recovery_help", t("main.ayarlar_gizlilik"))} }
            label { class: "field", {t("main.anahtar")}
                input {
                    r#type: "text", value: "{key}", oninput: move |e| key.set(e.value()),
                    onkeydown: move |e| if e.key() == Key::Named(NamedKey::Enter) { e.prevent_default(); unlock() },
                }
            }
            div { class: "error", role: "alert", "{message}" }
            button { class: "btn primary wide", disabled: busy(), onclick: move |_| unlock(), {t("main.kilidi_ac")} }
            div { style: "margin-top:8px", SignOutButton {} }
        } }
    }
}
