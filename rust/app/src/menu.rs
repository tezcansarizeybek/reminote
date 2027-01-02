//! What can be done with a record, behind its three dots or a press of the other mouse button (web/src/record-menu.ts),
//! whose records a list shows, and what is done with several at once.
use crate::{
    house::stock::space,
    language::{t, with, with_two},
    notes::title_of,
    plan::items::{folder, is_todo, on, words},
    platform,
    session::Account,
    ui::{Ask, Choice, Field, Icon, Sheet, Swatches, icon},
};
use dioxus::prelude::*;
use reminote_client::Doc;
use std::collections::BTreeSet;

pub type Picked = Signal<Option<BTreeSet<String>>>;

#[derive(Clone, PartialEq)]
struct Asked {
    at: (f64, f64),
    coll: &'static str,
    id: String,
    onedit: EventHandler<()>,
    /// Where it joins those that are chosen together
    picked: Option<Picked>,
}
/// The menu that is open. One for the whole window.
#[derive(Clone, Copy)]
pub struct Menu(Signal<Option<Asked>>);
impl Menu {
    pub fn new() -> Self {
        Self(Signal::new(None))
    }
}
/// Opens it where the mouse is: for the `oncontextmenu` of a record.
pub fn use_menu(
    coll: &'static str,
    id: String,
    onedit: EventHandler<()>,
    picked: Option<Picked>,
) -> impl FnMut(Event<MouseData>) + Clone + 'static {
    let mut menu = use_context::<Menu>();
    move |e: Event<MouseData>| {
        e.prevent_default();
        e.stop_propagation();
        let at = e.client_coordinates();
        menu.0.set(Some(Asked {
            at: (at.x, at.y),
            coll,
            id: id.clone(),
            onedit,
            picked,
        }));
    }
}
/// The three dots.
#[component]
pub fn More(
    coll: &'static str,
    id: String,
    onedit: EventHandler<()>,
    #[props(default)] picked: Option<Picked>,
    #[props(default)] floating: bool,
) -> Element {
    let open = use_menu(coll, id, onedit, picked);
    rsx! {
        button { class: if floating { "record-menu-button floating" } else { "record-menu-button" }, r#type: "button", "data-record-menu": "true", aria_haspopup: "menu", title: t("recordMenu.actions"), aria_label: t("recordMenu.actions"), onmousedown: move |e| e.stop_propagation(), onclick: open, Icon { d: icon::MORE } }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Then {
    Folder,
    Color,
    Remove,
}
#[derive(Clone, PartialEq)]
enum Do {
    Edit,
    Pin,
    Folder,
    Pick,
    Color,
    Tick,
    Archive,
    Turn,
    Double,
    Copy,
    Move(Option<String>),
    Remove,
}
/// Drawn once, over everything.
#[component]
pub fn MenuLayer() -> Element {
    let account = use_context::<Account>();
    let mut menu = use_context::<Menu>();
    let mut then = use_signal(|| None::<(Then, Asked)>);
    let record = |a: &Asked| account.client().record(a.coll, &a.id);
    if let Some((what, asked)) = then() {
        let Some(doc) = record(&asked) else {
            return rsx! {};
        };
        let close = move |_| then.set(None);
        return match what {
            Then::Folder => rsx! { ToFolder { records: vec![doc], onclose: close } },
            Then::Color => rsx! { Colour { doc, onclose: close } },
            Then::Remove => {
                rsx! { Ask { text: t("ui.silinsin_mi"), yes: t("notes.sil"), onanswer: move |yes| { then.set(None); if yes { account.remove(asked.coll, &asked.id) } } } }
            }
        };
    }
    let Some(asked) = menu.0() else {
        return rsx! {};
    };
    let Some(doc) = record(&asked) else {
        return rsx! {};
    };
    let note = asked.coll == "notes";
    let mut all: Vec<(Do, &'static str, String)> =
        vec![(Do::Edit, icon::EDIT, t("expense-import.duzenle"))];
    if note {
        let (pinned, done, todo) = (on(&doc, "is_pinned"), on(&doc, "is_done"), is_todo(&doc));
        let pin = if pinned {
            "notes.sabitlemeyi_kaldir"
        } else {
            "notes.sabitle"
        };
        all.push((Do::Pin, icon::PIN, t(pin)));
        if todo {
            let tick = if done {
                "notes.tamamlanmadi_olarak_isaretle"
            } else {
                "notes.tamamlandi_olarak_isaretle"
            };
            all.push((
                Do::Tick,
                if done { icon::UNDO } else { icon::CHECK },
                t(tick),
            ));
        }
        all.push((Do::Folder, icon::FOLDER, t("folders.klasore_tasi")));
        if asked.picked.is_some() {
            all.push((Do::Pick, icon::LIST_CHECKS, t("bulk.sec")));
        }
        all.push((Do::Color, icon::PALETTE, t("colors.renk")));
        let turn = if todo {
            "notes.nota_cevir"
        } else {
            "notes.goreve_cevir"
        };
        all.push((
            Do::Turn,
            if todo { icon::NOTE } else { icon::TODO },
            t(turn),
        ));
        all.push((Do::Double, icon::COPY, t("notes.cogalt")));
        all.push((Do::Copy, icon::COPY, t("notes.metni_kopyala")));
    }
    if asked.coll == "counters" {
        let pin = if on(&doc, "pinned") {
            "notes.sabitlemeyi_kaldir"
        } else {
            "notes.sabitle"
        };
        all.push((Do::Pin, icon::PIN, t(pin)));
    }
    if asked.coll == "habits" {
        let to = if on(&doc, "archived") {
            "habits.arsivden_cikar"
        } else {
            "habits.arsivle"
        };
        all.push((Do::Archive, icon::SAVE, t(to)));
    }
    if asked.coll == "plans" {
        // A card goes where its board goes.
        let (tick, d) = if on(&doc, "done") {
            ("notes.tamamlanmadi_olarak_isaretle", icon::UNDO)
        } else {
            ("notes.tamamlandi_olarak_isaretle", icon::CHECK)
        };
        all.push((Do::Tick, d, t(tick)));
        all.push((Do::Remove, icon::TRASH, t("notes.sil")));
    } else {
        let here = space(&doc);
        if here.is_some() {
            all.push((Do::Move(None), icon::LOCK, t("sharing.yalnizca_bana_tasi")));
        }
        for s in account.client().spaces() {
            if s.takes(asked.coll) && Some(&s.id) != here.as_ref() {
                let label = with("sharing.alanina_tasi", &s.name);
                all.push((Do::Move(Some(s.id)), icon::USERS, label));
            }
        }
        all.push((Do::Remove, icon::TRASH, t("notes.sil")));
    }
    let act = use_callback(move |what: Do| {
        let Some(asked) = menu.0.take() else {
            return;
        };
        let Some(mut doc) = account.client().record(asked.coll, &asked.id) else {
            return;
        };
        match what {
            Do::Edit => asked.onedit.call(()),
            Do::Folder => then.set(Some((Then::Folder, asked))),
            Do::Color => then.set(Some((Then::Color, asked))),
            Do::Remove => then.set(Some((Then::Remove, asked))),
            Do::Pick => {
                if let Some(mut picked) = asked.picked {
                    picked.write().get_or_insert_default().insert(asked.id);
                }
            }
            Do::Pin => {
                let key = if asked.coll == "notes" {
                    "is_pinned"
                } else {
                    "pinned"
                };
                let pinned = on(&doc, key);
                doc.insert(key.into(), (!pinned).into());
                account.put(asked.coll, doc);
            }
            Do::Archive => {
                let away = on(&doc, "archived");
                doc.insert("archived".into(), (!away).into());
                account.put(asked.coll, doc);
            }
            Do::Tick => {
                let key = if asked.coll == "plans" {
                    "done"
                } else {
                    "is_done"
                };
                account.tick(asked.coll, &doc, !on(&doc, key));
            }
            Do::Turn => {
                let kind = if is_todo(&doc) { "note" } else { "todo" };
                doc.insert("kind".into(), kind.into());
                doc.insert("is_done".into(), false.into());
                account.put(asked.coll, doc);
            }
            Do::Double => {
                for key in ["id", "created_at", "updated_at", "position"] {
                    doc.remove(key);
                }
                doc.insert("is_pinned".into(), false.into());
                if account.put(asked.coll, doc) {
                    account.say(t("notes.kopya_olusturuldu"));
                }
            }
            Do::Copy => {
                let text = crate::markdown::plain(words(&doc, "content"));
                let text = [words(&doc, "title").to_owned(), text].join("\n\n");
                if platform::copy(text.trim()) {
                    account.say(t("notes.panoya_kopyalandi"));
                }
            }
            Do::Move(to) => drop(account.put_in(asked.coll, doc, to)),
        }
    });
    let (x, y) = asked.at;
    let high = all.len() * 50 + 24;
    rsx! {
        div { class: "menu-catch", onclick: move |_| menu.0.set(None), oncontextmenu: move |e| { e.prevent_default(); menu.0.set(None) },
            // To the left of the mouse when there is no room, and never below the edge
            div { class: "record-menu", role: "menu", aria_label: t("recordMenu.actions"), style: "left:clamp(8px, {x - 200.}px, calc(100vw - 260px));top:clamp(8px, {y + 10.}px, calc(100vh - {high}px))", onclick: move |e| e.stop_propagation(),
                for (i, (what, d, label)) in all.into_iter().enumerate() {
                    button { key: "{i}", r#type: "button", role: "menuitem", class: if what == Do::Remove { "danger" }, onclick: move |_| act(what.clone()), Icon { d } span { "{label}" } }
                }
            }
        }
    }
}
#[component]
fn Colour(doc: Doc, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let was = Some(words(&doc, "color")).filter(|c| !c.is_empty());
    let was = was.unwrap_or("default").to_owned();
    let color = use_signal(|| was.clone());
    use_effect(move || {
        let now = color();
        if now != was {
            let mut doc = doc.clone();
            doc.insert("color".into(), now.into());
            account.put("notes", doc);
            onclose(());
        }
    });
    rsx! { Sheet { title: t("colors.renk"), onclose, Swatches { value: color } } }
}
/// The folders there are, or a new one.
#[component]
fn ToFolder(records: Vec<Doc>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut folders: Vec<String> = account
        .client()
        .records("notes")
        .iter()
        .filter_map(folder)
        .collect();
    folders.sort();
    folders.dedup();
    let name = use_signal(String::new);
    let put = use_callback(move |to: String| {
        for record in &records {
            let mut doc = record.clone();
            doc.insert("folder".into(), to.trim().into());
            account.put("notes", doc);
        }
        onclose(());
    });
    rsx! {
        Sheet { title: t("folders.klasore_tasi"), onclose,
            div { class: "folder-choices",
                button { class: "folder-choice", r#type: "button", onclick: move |_| put(String::new()), Icon { d: icon::NOTE } {t("folders.klasorsuz")} }
                for f in folders { button { key: "{f}", class: "folder-choice", r#type: "button", onclick: { let f = f.clone(); move |_| put(f.clone()) }, Icon { d: icon::FOLDER } "{f}" } }
            }
            Field { label: t("folders.yeni_ad"), value: name, hint: t("folders.ornek_is") }
            div { class: "row foot", span { class: "spacer" } button { class: "btn primary", r#type: "button", disabled: name().trim().is_empty(), onclick: move |_| put(name()), {t("ai.kaydet")} } }
        }
    }
}

/// Whose records are shown: "personal", "all", or the id of a space.
pub fn shows(scope: &str, space: Option<&str>) -> bool {
    match scope {
        "all" => true,
        "personal" => space.is_none(),
        s => space == Some(s),
    }
}
/// The scope that is chosen, as long as there is such a space.
pub fn use_scope() -> Memo<String> {
    let account = use_context::<Account>();
    let scope = use_context::<crate::home::Screen>().scope;
    let shown = use_memo(move || {
        let chosen = scope();
        let spaces = account.records().spaces();
        let mut spaces = spaces.iter().filter(|s| s.takes("notes")).peekable();
        // Without spaces there is nothing to choose from.
        let all = chosen == "all" || spaces.peek().is_none();
        if all {
            "all".into()
        } else if spaces.any(|s| s.id == chosen) {
            chosen
        } else {
            "personal".into()
        }
    });
    let mut viewing = account.viewing;
    use_effect(move || {
        viewing.set(match shown().as_str() {
            "all" => None,
            "personal" => Some(None),
            space => Some(Some(space.to_owned())),
        });
    });
    use_drop(move || viewing.set(None));
    shown
}
#[component]
pub fn Scopes(scope: String, records: Vec<Doc>) -> Element {
    let account = use_context::<Account>();
    let mut chosen = use_context::<crate::home::Screen>().scope;
    let spaces: Vec<_> = account
        .client()
        .spaces()
        .into_iter()
        .filter(|s| s.takes("notes"))
        .collect();
    if spaces.is_empty() {
        return rsx! {};
    }
    let many = |id: &str| {
        records
            .iter()
            .filter(|n| shows(id, space(n).as_deref()))
            .count()
    };
    let mut tabs = vec![(
        "personal".to_owned(),
        icon::LOCK,
        t("places.kisisel"),
        many("personal"),
    )];
    tabs.extend(spaces.into_iter().map(|s| {
        let n = many(&s.id);
        (s.id, icon::USERS, s.name, n)
    }));
    tabs.push(("all".into(), icon::GRID, t("fridge.tumu"), 0));
    rsx! {
        div { class: "scope-tabs", role: "tablist",
            for (id, d, label, n) in tabs {
                button { key: "{id}", class: if id == scope { "scope-tab on" } else { "scope-tab" }, r#type: "button", role: "tab", aria_selected: id == scope,
                    onclick: move |_| { platform::keep("scope", &id); chosen.set(id.clone()) },
                    Icon { d } span { "{label}" } if n > 0 { span { class: "n", "{n}" } }
                }
            }
        }
    }
}
/// What is done with the chosen ones.
#[component]
pub fn Bulk(picked: Picked, shown: Vec<Doc>) -> Element {
    let account = use_context::<Account>();
    let (mut asked, mut moving) = (use_signal(|| false), use_signal(|| false));
    let Some(ids) = picked() else {
        return rsx! {};
    };
    let list: Vec<Doc> = ids
        .iter()
        .filter_map(|id| account.client().record("notes", id))
        .collect();
    let n = list.len();
    let every = !shown.is_empty() && shown.iter().all(|d| ids.contains(words(d, "id")));
    let all: BTreeSet<String> = shown.iter().map(|d| words(d, "id").to_owned()).collect();
    let open: Vec<Doc> = list
        .iter()
        .filter(|d| is_todo(d) && !on(d, "is_done"))
        .cloned()
        .collect();
    let pinned = n > 0 && list.iter().all(|d| on(d, "is_pinned"));
    let mut places = vec![
        (String::new(), t("bulk.alana_tasi")),
        ("@me".into(), t("sharing.yalnizca_ben")),
    ];
    places.extend(
        account
            .client()
            .spaces()
            .into_iter()
            .filter(|s| s.takes("notes"))
            .map(|s| (s.id, s.name)),
    );
    let (to_pin, to_move, to_space) = (list.clone(), list.clone(), list.clone());
    rsx! {
        div { class: "bulk-bar",
            span { class: "bulk-count", {with("bulk.secildi", n)} }
            button { class: "btn small", r#type: "button", onclick: move |_| picked.set(Some(if every { BTreeSet::new() } else { all.clone() })), {t(if every { "bulk.secimi_temizle" } else { "bulk.tumunu_sec" })} }
            span { class: "spacer" }
            if !open.is_empty() { button { class: "btn small", r#type: "button", onclick: move |_| { for d in &open { account.tick("notes", d, true) } picked.set(None) }, Icon { d: icon::CHECK } span { {t("bulk.tamamla")} } } }
            button { class: "btn small", r#type: "button", disabled: n == 0, onclick: move |_| {
                for d in &to_pin { let mut d = d.clone(); d.insert("is_pinned".into(), (!pinned).into()); account.put("notes", d); }
                picked.set(None);
            }, Icon { d: icon::PIN } span { {t(if pinned { "notes.sabitlemeyi_kaldir" } else { "notes.sabitle" })} } }
            button { class: "btn small", r#type: "button", disabled: n == 0, onclick: move |_| moving.set(true), Icon { d: icon::FOLDER } span { {t("folders.klasore_tasi")} } }
            if places.len() > 2 && n > 0 {
                Choice { label: String::new(), value: String::new(), options: places, onchoose: move |to: String| {
                    if to.is_empty() { return }
                    let to = Some(to).filter(|t| t != "@me");
                    for d in to_space.iter().filter(|d| space(d) != to) { account.put_in("notes", d.clone(), to.clone()); }
                    picked.set(None);
                } }
            }
            button { class: "btn small danger", r#type: "button", disabled: n == 0, onclick: move |_| asked.set(true), Icon { d: icon::TRASH } span { {t("notes.sil")} } }
            button { class: "icon-btn", r#type: "button", title: t("bulk.secimden_cik"), aria_label: t("bulk.secimden_cik"), onclick: move |_| picked.set(None), Icon { d: icon::CLOSE } }
        }
        if moving() { ToFolder { records: to_move, onclose: move |_| { moving.set(false); picked.set(None) } } }
        if asked() {
            Ask { text: if n == 1 { with_two("bulk.silinsin_mi", n, title_of(&list[0])) } else { with("bulk.silinsin_mi", n) }, yes: t("notes.sil"), onanswer: move |yes| {
                asked.set(false);
                if yes {
                    for id in &ids { account.remove("notes", id) }
                    picked.set(None);
                    account.say(with("bulk.silindi", n));
                }
            } }
        }
    }
}
/// A press on a record while several are being chosen.
pub fn pick(mut picked: Picked, id: &str) {
    if let Some(ids) = picked.write().as_mut()
        && !ids.remove(id)
    {
        ids.insert(id.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whose_records() {
        let seen = |scope| [None, Some("home"), Some("work")].map(|s| shows(scope, s));
        assert_eq!(seen("all"), [true; 3]);
        assert_eq!(seen("personal"), [true, false, false]);
        assert_eq!(seen("home"), [false, true, false]);
    }
}
