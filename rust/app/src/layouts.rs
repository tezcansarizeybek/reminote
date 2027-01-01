//! Named arrangements of the home screen, kept with the account; each device picks the one it wants
//! (web/src/layouts.ts). What one says of the desktop's widgets belongs to the web client and stays as it is.
use crate::{
    language::{t, with, with_two},
    plan::items::words,
    platform,
    session::Account,
    start::{AddLine, Placed, clean},
    ui::{Ask, Field, FormFoot, Icon, Sheet, icon},
};
use dioxus::prelude::*;
use reminote_client::{Doc, Place};
use serde_json::{Value, json};

#[derive(Clone, PartialEq)]
enum Asked {
    Update(Doc),
    Delete(Doc),
}
#[component]
pub fn Layouts(
    now: Vec<Placed>,
    onshow: EventHandler<Vec<Placed>>,
    onclose: EventHandler<()>,
) -> Element {
    let account = use_context::<Account>();
    let mut chosen = use_signal(|| platform::kept("layout").unwrap_or_default());
    let mut asked = use_signal(|| None::<Asked>);
    let mut renamed = use_signal(|| None::<Doc>);
    let mut list: Vec<Doc> = account
        .records()
        .records("layouts")
        .into_iter()
        .filter(|l| !words(l, "name").is_empty() && l.get("home").is_some_and(Value::is_array))
        .collect();
    list.sort_by_key(|l| words(l, "name").to_lowercase());
    let mut choose = move |id: &str| {
        platform::keep("layout", id);
        chosen.set(id.into());
    };
    let size = |l: &Doc| {
        with_two(
            "layouts.ozet",
            l["home"].as_array().map_or(0, Vec::len),
            l.get("desktop")
                .and_then(|d| d["widgets"].as_array())
                .map_or(0, Vec::len),
        )
    };
    let (added, updated) = (now.clone(), now);
    rsx! {
        Sheet { title: t("layouts.duzenler"), class: "layouts", onclose,
            p { class: "hint", {t("layouts.ipucu")} }
            ul { class: "plain",
                for l in list {
                    li { key: "{words(&l, \"id\")}", class: if words(&l, "id") == chosen() { "on" },
                        div { b { {words(&l, "name")} } small { {size(&l)} if words(&l, "id") == chosen() { " · " {t("layouts.bu_cihazda")} } } }
                        button { class: "btn", onclick: { let l = l.clone(); move |_| { onshow(clean(&l["home"])); choose(words(&l, "id")); account.say(with("layouts.uygulandi", words(&l, "name"))) } }, {t("layouts.uygula")} }
                        span {
                            button { class: "icon-btn", title: t("layouts.guncelle"), aria_label: t("layouts.guncelle"), onclick: { let l = l.clone(); move |_| asked.set(Some(Asked::Update(l.clone()))) }, Icon { d: icon::SAVE } }
                            button { class: "icon-btn", title: t("folders.yeniden_adlandir"), aria_label: t("folders.yeniden_adlandir"), onclick: { let l = l.clone(); move |_| renamed.set(Some(l.clone())) }, Icon { d: icon::EDIT } }
                            button { class: "icon-btn", title: t("home.kaldir"), aria_label: t("home.kaldir"), onclick: move |_| asked.set(Some(Asked::Delete(l.clone()))), Icon { d: icon::TRASH } }
                        }
                    }
                }
            }
            AddLine { hint: t("layouts.ad"), onadd: move |name: String| {
                let doc = json!({"name": name.chars().take(60).collect::<String>(), "home": added, "desktop": null});
                if let Some(id) = account.save_as("layouts", doc.as_object().cloned().unwrap_or_default(), &Place::Private) { choose(&id) }
            } }
            match asked() {
                Some(Asked::Update(l)) => rsx! { Ask { text: with("layouts.guncelle_soru", words(&l, "name")), yes: t("layouts.guncelle"), onanswer: move |yes| { asked.set(None); if yes { let mut l = l.clone(); l.insert("home".into(), json!(updated)); choose(words(&l, "id")); account.put("layouts", l); } } } },
                Some(Asked::Delete(l)) => rsx! { Ask { text: with("layouts.sil_soru", words(&l, "name")), yes: t("home.kaldir"), onanswer: move |yes| { asked.set(None); if yes { account.remove("layouts", words(&l, "id")) } } } },
                None => rsx! {},
            }
            if let Some(l) = renamed() { Rename { layout: l, onclose: move |_| renamed.set(None) } }
        }
    }
}
#[component]
fn Rename(layout: Doc, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let name = use_signal(|| words(&layout, "name").to_owned());
    let save = move |()| {
        let mut l = layout.clone();
        l.insert("name".into(), name().trim().into());
        account.put("layouts", l);
        onclose(());
    };
    rsx! { Sheet { title: t("folders.yeniden_adlandir"), onclose, Field { label: t("layouts.ad"), value: name } FormFoot { bad: name().trim().is_empty(), onsave: save, onclose } } }
}
