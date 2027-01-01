//! Shared spaces: who is in them and what they share (web/src/sharing.ts).
use crate::{
    files::space_name,
    language::{self, either, t, with},
    platform,
    session::Account,
    ui::{Ask, Check, Choice, Icon, Line, icon},
};
use dioxus::prelude::*;
use reminote_client::{
    spaces::{Listed, MODULES},
    sync::Role,
};
use serde_json::{Map, Value};

fn module(coll: &str) -> String {
    t(match coll {
        "notes" => "sharing.notlar_ve_gorevler",
        "fridge" => "ai.buzdolabi",
        "shopping" => "food.alisveris",
        "expenses" => "home.harcamalar",
        "plans" => "shortcuts.planlama",
        "budgets" => "nav.butceler",
        "meals" => "nav.yemek_plani",
        _ => "nav.dosyalar",
    })
}
/// What goes to spaces without being asked: what a household has together.
pub fn is_household(coll: &str) -> bool {
    matches!(
        coll,
        "shopping" | "fridge" | "expenses" | "recipes" | "budgets" | "meals"
    )
}
/// Where new records of each kind go on this device, as far as it was chosen: "personal" or a space.
pub fn places() -> Map<String, Value> {
    platform::kept("places")
        .and_then(|p| serde_json::from_str(&p).ok())
        .unwrap_or_default()
}
fn role_name(role: Role) -> String {
    t(match role {
        Role::View => "files.erisim_gor",
        Role::Comment => "files.erisim_yorum",
        Role::Edit => "files.erisim_duzenle",
    })
}
/// What someone may do with files shared with them.
pub fn roles() -> Vec<(String, String)> {
    [
        ("view", Role::View),
        ("comment", Role::Comment),
        ("edit", Role::Edit),
    ]
    .map(|(id, role)| (id.to_owned(), role_name(role)))
    .into()
}
#[derive(Clone, PartialEq)]
enum Asked {
    Delete,
    Leave,
    Remove(String, String),
}
#[component]
pub fn Sharing() -> Element {
    let account = use_context::<Account>();
    let mut name = use_signal(String::new);
    let mut on = use_signal(|| vec!["notes", "fridge", "shopping", "expenses"]);
    let (spaces, invitations) = account.records().listed();
    let create = move |()| {
        let called = name().trim().to_owned();
        if !called.is_empty() {
            account.attempt(async move {
                account.client().create_space(&called, &on()).await?;
                name.set(String::new());
                account.say(t("sharing.alan_olusturuldu"));
                Ok(())
            });
        }
    };
    rsx! {
        div { class: "column-page",
            h2 { class: "module-heading", Icon { d: icon::USERS } {t("sharing.ortak_alanlar")} }
            p { class: "muted sharing-intro", {t("sharing.aciklama")} }
            Verify {}
            if !invitations.is_empty() {
                section { class: "card invitations",
                    h3 { {t("sharing.davetler")} }
                    for s in invitations {
                        div { key: "{s.id}", class: "item",
                            div { class: "grow", div { class: "name", "{s.name}" } div { class: "sub", {s.member_emails.join(", ")} } }
                            button { class: "btn", onclick: { let id = s.id.clone(); move |_| { let id = id.clone(); account.attempt(async move { account.client().answer_invitation(&id, false).await }) } }, {t("sharing.reddet")} }
                            button { class: "btn primary", onclick: { let s = s.clone(); move |_| { let s = s.clone(); account.attempt(async move { account.client().answer_invitation(&s.id, true).await?; account.say(with("sharing.katildiniz", &s.name)); Ok(()) }) } }, {t("sharing.katil")} }
                        }
                    }
                }
            }
            for s in spaces.clone() { Card { key: "{s.id}", space: s } }
            if !spaces.is_empty() { Places {} }
            section { class: "card new-space",
                h3 { {t("sharing.yeni_ortak_alan")} }
                label { class: "field", {t("sharing.alan_adi")} Line { value: name(), hint: t("sharing.or_aile"), oninput: move |v| name.set(v), onenter: create } }
                Modules { on: on(), onchange: move |now| on.set(now) }
                button { class: "btn primary", disabled: name().trim().is_empty(), onclick: move |_| create(()), {t("sharing.olustur")} }
            }
        }
    }
}
/// Says that files shared with this account wait for its address to be verified.
#[component]
fn Verify() -> Element {
    let account = use_context::<Account>();
    let mut verified = use_signal(|| true);
    let mut sent = use_signal(|| false);
    use_future(move || async move {
        if let Ok(now) = account.client().is_verified().await {
            verified.set(now);
        }
    });
    if verified() {
        return rsx! {};
    }
    let send = move |_| {
        account.attempt(async move {
            account.client().send_verification().await?;
            sent.set(true);
            Ok(())
        })
    };
    let look = move |_| {
        account.attempt(async move {
            if account.client().verified_now().await? {
                verified.set(true);
            } else {
                account.say(either(
                    "Adresin henüz doğrulanmamış. E-postandaki bağlantıyı aç.",
                    "Your address is not verified yet. Open the link in your email.",
                ));
            }
            Ok(())
        })
    };
    rsx! {
        section { class: "card verify",
            p { {either("Seninle paylaşılan dosyaları görmek için e-posta adresini doğrula.", "Verify your email address to see files shared with you.")} }
            div { class: "row",
                button { class: "btn", onclick: send, {either("Bağlantı gönder", "Send a link")} }
                if sent() { button { class: "btn primary", onclick: look, {either("Bağlantıyı açtım", "I opened the link")} } }
            }
        }
    }
}
#[component]
fn Modules(
    on: Vec<&'static str>,
    #[props(default)] disabled: bool,
    onchange: EventHandler<Vec<&'static str>>,
) -> Element {
    rsx! {
        div { class: "module-checks",
            for m in MODULES {
                Check { key: "{m}", label: module(m), on: on.contains(&m), disabled, onchange: { let on = on.clone(); move |now: bool| onchange(MODULES.into_iter().filter(|x| if *x == m { now } else { on.contains(x) }).collect()) } }
            }
        }
    }
}
#[component]
fn Card(space: Listed) -> Element {
    let account = use_context::<Account>();
    let mut asked = use_signal(|| None::<Asked>);
    let mut email = use_signal(String::new);
    let mut role = use_signal(|| "view".to_owned());
    let mut renamed = use_signal(|| None::<String>);
    let me = account.client().uid().unwrap_or_default();
    let owner = space.owner == me;
    let shown = if space.roles.is_some() {
        space_name(account, &space.id, &space.name)
    } else {
        space.name.clone()
    };
    let on: Vec<&str> = MODULES
        .into_iter()
        .filter(|m| space.modules[m] == true)
        .collect();
    let id = use_memo(use_reactive!(|space| space.id));
    let invite = move |()| {
        let to = email().trim().to_owned();
        if !to.contains('@') {
            return account.say(t("sharing.gecersiz_e_posta"));
        }
        account.attempt(async move {
            account.client().invite(&id(), &to, &role()).await?;
            email.set(String::new());
            account.say(with("sharing.davet_gonderildi", to));
            Ok(())
        });
    };
    let mut rename = move |()| {
        if let Some(name) = renamed.take().filter(|n| !n.trim().is_empty()) {
            account.attempt(async move { account.client().rename_space(&id(), &name).await });
        }
    };
    let answer = move |yes: bool| {
        if let (Some(what), true) = (asked.take(), yes) {
            account.attempt(async move {
                let client = account.client();
                match what {
                    Asked::Delete => client.delete_space(&id()).await,
                    Asked::Leave => client.leave_space(&id()).await,
                    Asked::Remove(uid, _) => client.remove_member(&id(), &uid).await,
                }
            });
        }
    };
    let people: Vec<(String, String)> = space
        .people()
        .map(|(u, e)| (u.to_owned(), e.to_owned()))
        .collect();
    rsx! {
        section { class: "card space-card",
            div { class: "space-head",
                h3 { Icon { d: if space.roles.is_some() { icon::FILE } else { icon::USERS } } "{shown}" }
                if !space.ready { span { class: "pill", {t("sharing.anahtar_bekleniyor")} } }
                span { class: "spacer" }
                if owner {
                    if space.roles.is_none() { button { class: "btn small", onclick: { let name = space.name.clone(); move |_| renamed.set(Some(name.clone())) }, {t("expense-import.duzenle")} } }
                    button { class: "btn small danger", onclick: move |_| asked.set(Some(Asked::Delete)), {t("notes.sil")} }
                } else {
                    button { class: "btn small danger", onclick: move |_| asked.set(Some(Asked::Leave)), {t("sharing.ayril")} }
                }
            }
            if let Some(name) = renamed() {
                div { class: "invite-row",
                    Line { value: name, hint: t("sharing.alan_adi"), oninput: move |v| renamed.set(Some(v)), onenter: rename }
                    button { class: "btn", onclick: move |_| renamed.set(None), {t("ai.vazgec")} }
                    button { class: "btn primary", onclick: move |_| rename(()), {t("ai.kaydet")} }
                }
            }
            if space.roles.is_none() {
            h4 { {t("sharing.paylasilan_moduller")} }
            Modules { on, disabled: !owner, onchange: move |now: Vec<&'static str>| account.attempt(async move { account.client().share_modules(&id(), &now).await }) }
            }
            h4 { {t("sharing.uyeler")} }
            ul { class: "member-list",
                for (uid, email) in people {
                    li { key: "{uid}",
                        span { class: "grow", "{email} "
                            if uid == space.owner || uid == me { span { class: "muted", {format!("({})", [(uid == space.owner).then(|| t("sharing.sahip")), (uid == me).then(|| t("sharing.sen"))].into_iter().flatten().collect::<Vec<_>>().join(" · "))} } }
                        }
                        if let Some(role) = space.roles.as_ref().filter(|_| uid != space.owner).and_then(|r| r.get(&email)) { span { class: "pill", {role_name(*role)} } }
                        if owner && uid != me { button { class: "btn small danger", onclick: move |_| asked.set(Some(Asked::Remove(uid.clone(), email.clone()))), {t("sharing.cikar")} } }
                    }
                }
                for who in space.invited.clone() {
                    li { key: "{who}",
                        span { class: "grow", "{who} " span { class: "muted", {format!("({})", t("sharing.davet_bekliyor"))} } }
                        button { class: "btn small", onclick: move |_| { let who = who.clone(); account.attempt(async move { account.client().withdraw(&id(), &who).await }) }, {t("sharing.geri_al")} }
                    }
                }
            }
            if owner || space.roles.is_none() { div { class: "invite-row",
                Line { value: email(), hint: t("sharing.e_posta_ile_davet_et"), oninput: move |v| email.set(v), onenter: invite }
                if space.roles.is_some() { Choice { label: t("files.erisim"), value: role(), options: roles(), onchoose: move |r| role.set(r) } }
                button { class: "btn primary", onclick: move |_| invite(()), {t("sharing.davet_et")} }
            } }
            if let Some(what) = asked() {
                Ask {
                    text: match &what { Asked::Delete => with("sharing.silinsin_mi", &shown), Asked::Leave => with("sharing.ayrilinsin_mi", &shown), Asked::Remove(_, email) => with("sharing.cikarilsin_mi", email) },
                    yes: t(match what { Asked::Delete => "notes.sil", Asked::Leave => "sharing.ayril", Asked::Remove(..) => "sharing.cikar" }),
                    onanswer: answer,
                }
            }
        }
    }
}
/// For each kind of record: where a new one goes unless its form says otherwise.
#[component]
fn Places() -> Element {
    let account = use_context::<Account>();
    let mut chosen = use_signal(places);
    let spaces = account.records().spaces();
    let rows = MODULES.map(|m| {
        let open: Vec<(String, String)> = spaces
            .iter()
            .filter(|s| s.takes(m))
            .map(|s| (s.id.clone(), s.name.clone()))
            .collect();
        let auto = open
            .first()
            .filter(|_| is_household(m))
            .map_or_else(|| t("places.kisisel"), |s| s.1.clone());
        let now = chosen()
            .get(m)
            .and_then(Value::as_str)
            .filter(|c| *c == "personal" || open.iter().any(|s| s.0 == *c))
            .unwrap_or("auto")
            .to_owned();
        let options: Vec<_> = [
            ("auto".to_owned(), with("places.otomatik", auto)),
            ("personal".to_owned(), t("places.kisisel")),
        ]
        .into_iter()
        .chain(open)
        .collect();
        (m, options, now)
    });
    rsx! {
        section { class: "card places",
            h3 { {t("places.yeni_kayitlar_nereye")} }
            p { class: "muted", {t("places.aciklama")} }
            for (m, options, value) in rows {
                div { key: "{m}", class: "place-row", lang: language::current(),
                    span { {module(m)} }
                    Choice { label: String::new(), options, value, onchoose: move |to: String| {
                        if to == "auto" { chosen.write().remove(m); } else { chosen.write().insert(m.into(), to.into()); }
                        platform::keep("places", &Value::Object(chosen()).to_string());
                        account.say(t("places.kaydedildi"));
                    } }
                }
            }
        }
    }
}
