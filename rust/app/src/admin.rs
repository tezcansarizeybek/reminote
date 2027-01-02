//! Who may use the language model, kept by who runs the place (web/src/admin.ts). The server asks who it is as well.
use crate::{
    language::{t, with},
    session::Account,
    ui::{Ask, Icon, Line, icon},
};
use dioxus::prelude::*;

#[component]
pub fn Admin() -> Element {
    let account = use_context::<Account>();
    let mut emails = use_signal(|| None::<Vec<String>>);
    let mut failed = use_signal(|| false);
    let mut line = use_signal(String::new);
    let mut asked = use_signal(|| None::<String>);
    let admin = (account.me)().is_some_and(|me| me.admin);
    use_future(move || async move {
        match account.client().ai_access(None).await {
            Ok(list) => emails.set(Some(list)),
            Err(_) => failed.set(true),
        }
    });
    let store = move |next: Vec<String>, said: Option<String>| async move {
        match account.client().ai_access(Some(next)).await {
            Ok(list) => {
                emails.set(Some(list));
                if let Some(said) = said {
                    line.set(String::new());
                    account.say(said);
                }
            }
            Err(_) => account.say(t("admin.kaydedilemedi")),
        }
    };
    let add = move || {
        let email = line.peek().trim().to_lowercase();
        // Without the list that is there, this one would take its place.
        let Some(mut list) = emails.peek().clone() else {
            return;
        };
        if email.contains('@') && !list.contains(&email) {
            list.push(email.clone());
            spawn(store(list, Some(with("admin.eklendi", email))));
        }
    };
    if !admin {
        return rsx! { div { class: "empty", p { {t("admin.bu_sayfa_yalnizca_yoneticiye_acik")} } } };
    }
    rsx! {
        div { class: "column-page",
            h1 { class: "page-title", {t("admin.yonetim")} }
            p { class: "hint", {t("admin.nim")} }
            div { class: "line-add",
                Line { value: line(), hint: t("admin.ornek_gmail_com"), oninput: move |v| line.set(v), onenter: move |()| add() }
                button { class: "btn primary", r#type: "button", disabled: emails().is_none(), onclick: move |_| add(), Icon { d: icon::PLUS } {t("admin.ekle")} }
            }
            div { class: "list",
                match emails() {
                    None => rsx! { div { class: "item flat", {t(if failed() { "admin.liste_okunamadi_baglantinizi_kontrol_edin" } else { "admin.yukleniyor" })} } },
                    Some(list) if list.is_empty() => rsx! { div { class: "item flat", {t("admin.henuz_kimse_eklenmedi")} } },
                    Some(list) => rsx! {
                        div { class: "list-title", {t("admin.nvidia_kullanabilen_hesaplar")} " " span { "{list.len()}" } }
                        for email in list {
                            div { key: "{email}", class: "item flat", div { class: "grow name", "{email}" } button { class: "btn small", r#type: "button", onclick: { let email = email.clone(); move |_| asked.set(Some(email.clone())) }, {t("admin.kaldir")} } }
                        }
                    },
                }
            }
        }
        if let Some(email) = asked() {
            Ask { text: with("admin.listeden_cikarilsin_mi", &email), yes: t("admin.kaldir"), onanswer: move |yes| {
                asked.set(None);
                if yes && let Some(mut list) = emails.peek().clone() {
                    list.retain(|e| *e != email);
                    spawn(store(list, None));
                }
            } }
        }
    }
}
