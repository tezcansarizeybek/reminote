//! The shopping list and the fridge (web/src/shopping.ts, fridge.ts).
use super::barcode::Barcode;
pub use super::food::split;
use super::food::{
    self, AISLES, UNITS, aisle, aisle_order, amount, days_left, guess_aisle, unit_label,
};
use crate::{
    home::{Screen, use_add},
    language::{self, t, with},
    menu::{More, use_menu},
    plan::{
        dates::{iso, local, parse},
        items::{on, words},
    },
    session::Account,
    ui::{
        Ask, Choice, DayField, Empty, Field, FormFoot, Icon, Line, Shared, Sheet, Who, icon,
        read_number,
    },
};
use chrono::NaiveTime;
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub fn quantity(d: &Doc) -> Option<f64> {
    d.get("quantity").and_then(Value::as_f64)
}
pub fn space(d: &Doc) -> Option<String> {
    Some(words(d, "_space"))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
fn record(fields: Value) -> Doc {
    fields.as_object().cloned().unwrap_or_default()
}
/// Puts a product on the list, or adds it to the same one that is still to be bought.
pub fn add_to_shopping(
    account: Account,
    text: &str,
    category: Option<&str>,
    recipe: Option<&str>,
) -> bool {
    let product = food::read(text);
    let (key, to) = (food::key(&product.name), account.place("shopping"));
    let here = |d: &&Doc| !on(d, "checked") && food::key(words(d, "name")) == key && space(d) == to;
    for same in account.client().records("shopping").iter().filter(here) {
        let has = (
            quantity(same),
            Some(words(same, "unit"))
                .filter(|u| !u.is_empty())
                .map(str::to_owned),
        );
        let more = (product.quantity, product.unit.clone());
        let sum = food::add(&has, &more).or(match (has.0, more.0) {
            // An amount on one side only is the one to keep.
            (_, None) => Some(has),
            (None, _) => Some(more),
            _ => None,
        });
        // "2 kg" and "3 pcs" cannot be added up: they stay two items.
        if let Some((quantity, unit)) = sum {
            let mut same = same.clone();
            same.insert("quantity".into(), json!(quantity));
            same.insert("unit".into(), json!(unit));
            return account.put("shopping", same);
        }
    }
    let category = category
        .filter(|c| !c.is_empty() && *c != "other")
        .unwrap_or_else(|| guess_aisle(&product.name));
    let item = json!({"name": product.name, "quantity": product.quantity, "unit": product.unit, "category": category, "checked": false, "source_recipe_id": recipe, "_space": to});
    account.put("shopping", record(item))
}
/// By aisle, in the order of a shop.
fn by_aisle(items: Vec<Doc>) -> Vec<(String, Vec<Doc>)> {
    let mut groups: BTreeMap<(usize, String), Vec<Doc>> = BTreeMap::new();
    for i in items {
        let c = Some(words(&i, "category"))
            .filter(|c| !c.is_empty())
            .unwrap_or("other")
            .to_owned();
        groups.entry((aisle_order(&c), c)).or_default().push(i);
    }
    groups.into_iter().map(|(k, v)| (k.1, v)).collect()
}
/// Turkish letters in their own place ("çilek" after "ceviz").
pub fn sort_key(name: &str) -> Vec<(u32, bool)> {
    let letter = |c: char| match c {
        'ç' => (u32::from('c'), true),
        'ğ' => (u32::from('g'), true),
        'ı' => (u32::from('h'), true),
        'ö' => (u32::from('o'), true),
        'ş' => (u32::from('s'), true),
        'ü' => (u32::from('u'), true),
        c => (u32::from(c), false),
    };
    food::key(name).chars().map(letter).collect()
}
#[component]
fn Adding(hint: String, onadd: EventHandler<String>, children: Element) -> Element {
    let mut line = use_signal(String::new);
    let mut add = move || {
        let text = line().trim().to_owned();
        if !text.is_empty() {
            line.set(String::new());
            onadd(text);
        }
    };
    rsx! {
        div { class: "line-add",
            Line { value: line(), hint, oninput: move |v| line.set(v), onenter: move |_| add() }
            {children}
            button { class: "btn primary", onclick: move |_| add(), Icon { d: icon::PLUS } span { class: "hide-narrow", {t("admin.ekle")} } }
        }
    }
}
/// Finds among what is listed.
#[component]
pub fn Search(value: Signal<String>, hint: String) -> Element {
    rsx! { div { class: "search", Line { value: value(), hint, oninput: move |v| value.set(v) } } }
}
pub fn finds(query: &str, text: &str) -> bool {
    food::key(text).contains(&food::key(query))
}
#[component]
pub fn Shopping() -> Element {
    let account = use_context::<Account>();
    let query = use_context::<Screen>().query;
    let mut editing = use_signal(|| None::<String>);
    use_add(move || editing.set(Some(String::new())));
    let mut asked = use_signal(|| false);
    let mut scanning = use_signal(|| false);
    let mut items = account.records().records("shopping");
    let nothing = items.is_empty();
    items.retain(|i| finds(&query(), words(i, "name")));
    items.sort_by_cached_key(|i| sort_key(words(i, "name")));
    let (bought, open): (Vec<Doc>, Vec<Doc>) = items.into_iter().partition(|i| on(i, "checked"));
    let n = bought.len();
    let move_bought = {
        let bought = bought.clone();
        move |_| {
            for i in &bought {
                let item = json!({"name": words(i, "name"), "quantity": quantity(i).unwrap_or(1.), "unit": Some(words(i, "unit")).filter(|u| !u.is_empty()).unwrap_or("pcs"), "category": words(i, "category"), "expires_at": null, "_space": account.place("fridge")});
                if account.put("fridge", record(item)) {
                    account.remove("shopping", words(i, "id"));
                }
            }
            account.say(with("shopping.urun_buzdolabina_tasindi", n));
        }
    };
    let gone: Vec<String> = bought.iter().map(|i| words(i, "id").to_owned()).collect();
    rsx! {
        Adding { hint: t("shopping.orn_sut_1_kg_domates"), onadd: move |text: String| for product in split(&text) { add_to_shopping(account, &product, None, None); },
            button { class: "icon-btn", r#type: "button", title: t("barcode.okut"), aria_label: t("barcode.okut"), onclick: move |_| scanning.set(true), Icon { d: icon::BARCODE } }
        }
        if scanning() { Barcode { onclose: move |_| scanning.set(false), onfound: move |(name, aisle): (String, String)| { add_to_shopping(account, &name, Some(&aisle), None); } } }
        if nothing { Empty { d: icon::CART, text: t("shopping.liste_bos_ekle_ile_urun_ekleyin") } }
        else if open.is_empty() && bought.is_empty() { Empty { d: icon::CART, text: t("fridge.eslesen_urun_yok") } }
        div { class: "aisles",
            for (category, items) in by_aisle(open) {
                div { key: "{category}", class: "list",
                    div { class: "list-title", {aisle(&category)} " " span { "{items.len()}" } }
                    for item in items { ToBuy { key: "{words(&item, \"id\")}", item, onopen: move |id| editing.set(Some(id)) } }
                }
            }
        }
        // What is done with the bought ones sits with them, so ticking a product off does not move the list.
        if n > 0 {
            div { class: "list bought",
                div { class: "list-title", {t("shopping.alindi")} " " span { "{n}" } span { class: "spacer" }
                    button { class: "btn small", onclick: move |_| asked.set(true), Icon { d: icon::TRASH } {t("shopping.alinanlari_sil")} }
                    button { class: "btn small", onclick: move_bought, Icon { d: icon::FRIDGE } {t("shopping.alinanlari_buzdolabina_tasi")} }
                }
                for item in bought { ToBuy { key: "{words(&item, \"id\")}", item, onopen: move |id| editing.set(Some(id)) } }
            }
        }
        if asked() {
            Ask { text: with("shopping.alinmis_urun_listeden_silinsin_mi", n), yes: t("notes.sil"), onanswer: move |yes| {
                asked.set(false);
                if yes { for id in &gone { account.remove("shopping", id) } }
            } }
        }
        if let Some(id) = editing() { ProductEditor { key: "{id}", coll: "shopping", id, onclose: move |_| editing.set(None) } }
    }
}
#[component]
fn ToBuy(item: Doc, onopen: EventHandler<String>) -> Element {
    let account = use_context::<Account>();
    let (id, bought) = (words(&item, "id").to_owned(), on(&item, "checked"));
    let much = amount(quantity(&item), words(&item, "unit"));
    let (name, shared) = (words(&item, "name").to_owned(), space(&item));
    let edit = {
        let id = id.clone();
        use_callback(move |()| onopen(id.clone()))
    };
    let menu = use_menu("shopping", id.clone(), edit, None);
    let more = id.clone();
    rsx! {
        div { class: if bought { "item checked" } else { "item" }, oncontextmenu: menu,
            input { r#type: "checkbox", checked: bought, aria_label: format!("{}: {name}", t("shopping.alindi")), onclick: move |e| e.stop_propagation(),
                oninput: move |_| { let mut item = item.clone(); item.insert("checked".into(), (!bought).into()); account.put("shopping", item); } }
            button { class: "link grow", onclick: move |_| onopen(id.clone()),
                div { class: "name", "{name}" }
                if !much.is_empty() { div { class: "sub", "{much}" } }
                Shared { space: shared }
            }
            More { coll: "shopping", id: more, onedit: edit }
        }
    }
}
/// The model that finds products runs in a browser only, for now.
#[component]
fn ScanButton() -> Element {
    #[cfg(target_arch = "wasm32")]
    {
        let mut open = use_signal(|| false);
        rsx! {
            button { class: "btn small", r#type: "button", onclick: move |_| open.set(true), Icon { d: icon::CAMERA } {t("scan.title")} }
            if open() { super::scan::Scan { onclose: move |()| open.set(false) } }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    rsx! {}
}
#[component]
pub fn Fridge() -> Element {
    let account = use_context::<Account>();
    let query = use_context::<Screen>().query;
    let mut soon = use_signal(|| false);
    let mut scanning = use_signal(|| false);
    let mut editing = use_signal(|| None::<String>);
    use_add(move || editing.set(Some(String::new())));
    let left = |i: &Doc| days_left(words(i, "expires_at")).unwrap_or(i64::MAX);
    let mut items = account.records().records("fridge");
    let nothing = items.is_empty();
    items.retain(|i| {
        (!soon() || left(i) <= 3)
            && finds(
                &query(),
                &format!("{} {}", words(i, "name"), aisle(words(i, "category"))),
            )
    });
    items.sort_by_cached_key(|i| (left(i), sort_key(words(i, "name"))));
    let add = move |text: String| {
        let p = food::read(&text);
        let item = json!({"quantity": p.quantity.unwrap_or(1.), "unit": p.unit.as_deref().unwrap_or("pcs"), "category": guess_aisle(&p.name), "name": p.name, "expires_at": null, "_space": account.place("fridge")});
        account.put("fridge", record(item));
    };
    rsx! {
        Adding { hint: t("fridge.or_1_kg_domates"), onadd: add, if nothing { button { class: "btn", r#type: "button", title: t("barcode.okut"), aria_label: t("barcode.okut"), onclick: move |_| scanning.set(true), Icon { d: icon::BARCODE } } } }
        if scanning() { Barcode { onclose: move |_| scanning.set(false), onfound: move |(name, aisle): (String, String)| {
            let item = json!({"quantity": 1., "unit": "pcs", "category": aisle, "name": name, "expires_at": null, "_space": account.place("fridge")});
            account.put("fridge", record(item));
        } } }
        if !nothing {
            div { class: "page-head",
                div { class: "seg",
                    for (only, label) in [(false, "fridge.tumu"), (true, "fridge.tarihi_yakin")] {
                        button { class: if soon() == only { "on" }, aria_pressed: soon() == only, onclick: move |_| soon.set(only), {t(label)} }
                    }
                }
                span { class: "spacer" }
                ScanButton {}
                button { class: "btn small", onclick: move |_| scanning.set(true), Icon { d: icon::BARCODE } {t("barcode.okut")} }
            }
        }
        else { ScanButton {} }
        if items.is_empty() { Empty { d: icon::FRIDGE, text: t(if nothing { "fridge.buzdolabi_bos_ekle_ile_urun_ekleyin" } else { "fridge.eslesen_urun_yok" }) } }
        div { class: "aisles",
            for (category, items) in by_aisle(items) {
                div { key: "{category}", class: "list",
                    div { class: "list-title", {aisle(&category)} " " span { "{items.len()}" } }
                    for item in items { AtHome { key: "{words(&item, \"id\")}", item, onopen: move |id| editing.set(Some(id)) } }
                }
            }
        }
        if let Some(id) = editing() { ProductEditor { key: "{id}", coll: "fridge", id, onclose: move |_| editing.set(None) } }
    }
}
/// What is left after using some of it: 100 g or ml of what is weighed, otherwise one.
fn after_use(has: f64, unit: &str) -> f64 {
    let step = if matches!(unit, "g" | "ml") {
        has.min(100.)
    } else {
        1.
    };
    ((has - step) * 1000.).round() / 1000.
}
#[component]
fn AtHome(item: Doc, onopen: EventHandler<String>) -> Element {
    let account = use_context::<Account>();
    let (id, name, unit) = (
        words(&item, "id").to_owned(),
        words(&item, "name").to_owned(),
        words(&item, "unit").to_owned(),
    );
    let much = amount(quantity(&item), &unit);
    let expires = words(&item, "expires_at").to_owned();
    let pill = days_left(&expires).map(|d| match d {
        ..0 => ("pill bad", t("fridge.tarihi_gecti")),
        0 => ("pill bad", t("fridge.bugun_son")),
        1..=3 => ("pill bad", with("fridge.gun_kaldi", d)),
        _ => ("pill", t("fridge.gun").replace("{{p1}}", &d.to_string())),
    });
    let day = parse(&expires)
        .map(|d| language::plain_day(d.date_naive()))
        .unwrap_or_default();
    let use_label = t("fridge.1_kullan").replace("{{p4}}", &unit_label(&unit));
    let (shared, category) = (space(&item), words(&item, "category").to_owned());
    let to_list = {
        let name = name.clone();
        move |_| {
            if add_to_shopping(account, &name, Some(&category), None) {
                account.say(with("fridge.alisveris_listesine_eklendi", &name));
            }
        }
    };
    let (gone, product) = (id.clone(), name.clone());
    let consume = move |_| {
        // From the newest copy: two quick presses use two.
        let Some(mut item) = account.client().record("fridge", &gone) else {
            return;
        };
        let left = after_use(quantity(&item).unwrap_or(1.), &unit);
        if left > 0. {
            item.insert("quantity".into(), json!(left));
            account.put("fridge", item);
        } else {
            account.remove("fridge", &gone);
            account.say(with("fridge.bitti", &product));
        }
    };
    let edit = {
        let id = id.clone();
        use_callback(move |()| onopen(id.clone()))
    };
    let menu = use_menu("fridge", id.clone(), edit, None);
    let more = id.clone();
    rsx! {
        div { class: "item", oncontextmenu: menu,
            button { class: "link grow", onclick: move |_| onopen(id.clone()),
                div { class: "name", "{name}" }
                div { class: "sub", "{much}" }
                Shared { space: shared }
            }
            if let Some((class, text)) = pill { span { class, title: "{day}", "{text}" } }
            button { class: "icon-btn", title: "{use_label}", aria_label: "{use_label}", onclick: consume, Icon { d: icon::MINUS } }
            button { class: "icon-btn", title: t("fridge.alisveris_listesine_ekle"), aria_label: t("fridge.alisveris_listesine_ekle"), onclick: to_list, Icon { d: icon::CART } }
            More { coll: "fridge", id: more, onedit: edit }
        }
    }
}
/// Changes a product on the list or in the fridge; only the latter has a date.
#[component]
fn ProductEditor(coll: &'static str, id: String, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let start = use_hook(|| account.client().record(coll, &id).unwrap_or_default());
    let fridge = coll == "fridge";
    let name = use_signal(|| words(&start, "name").to_owned());
    let much = use_signal(|| quantity(&start).map(|q| q.to_string()).unwrap_or_default());
    let mut unit = use_signal(|| words(&start, "unit").to_owned());
    let mut category = use_signal(|| words(&start, "category").to_owned());
    let who = use_signal(|| {
        if id.is_empty() {
            account.place(coll)
        } else {
            space(&start)
        }
    });
    let before = parse(words(&start, "expires_at")).map(|d| d.date_naive());
    let mut day = use_signal(|| before);
    let bad = name().trim().is_empty() || read_number(&much()).is_none();
    let mut units: Vec<_> = UNITS
        .iter()
        .map(|u| ((*u).to_owned(), unit_label(u)))
        .collect();
    if !fridge {
        units.insert(0, (String::new(), "—".into()));
    }
    let own = |list: &mut Vec<(String, String)>, now: String, label: String| {
        if !now.is_empty() && !list.iter().any(|o| o.0 == now) {
            list.push((now, label));
        }
    };
    own(&mut units, unit(), unit_label(&unit()));
    let mut aisles: Vec<_> = AISLES.iter().map(|a| (a.0.to_owned(), t(a.1))).collect();
    own(&mut aisles, category(), category());
    let gone = id.clone();
    let new = id.is_empty();
    let save = move |_| {
        let Some(number) = read_number(&much()).filter(|_| !name().trim().is_empty()) else {
            return;
        };
        let mut item = account
            .client()
            .record(coll, &id)
            .unwrap_or_else(|| start.clone());
        item.insert("name".into(), name().trim().into());
        item.insert(
            "quantity".into(),
            if fridge {
                json!(number.unwrap_or(1.))
            } else {
                json!(number)
            },
        );
        item.insert("unit".into(), json!(Some(unit()).filter(|u| !u.is_empty())));
        item.insert("category".into(), category().into());
        if fridge && day() != before {
            // Good until the end of that day.
            let end = NaiveTime::from_hms_opt(23, 59, 0).unwrap_or_default();
            item.insert(
                "expires_at".into(),
                json!(day().map(|d| iso(local(d.and_time(end))))),
            );
        }
        account.put_in(coll, item, who());
        onclose(());
    };
    rsx! {
        Sheet { title: t(if !new { "fridge.urunu_duzenle" } else if fridge { "create.buzdolabina_urun_ekle" } else { "create.alisverise_urun_ekle" }), onclose,
            Field { label: t("fridge.urun"), value: name }
            Field { label: t("fridge.miktar"), value: much, bad: read_number(&much()).is_none() }
            div { class: "fields",
                Choice { label: t("fridge.birim"), value: unit(), options: units, onchoose: move |u| unit.set(u) }
                Choice { label: t("expense-import.kategori"), value: category(), options: aisles, onchoose: move |c| category.set(c) }
                if fridge { DayField { label: t("fridge.son_kullanma"), value: day(), onchoose: move |d| day.set(d) } }
                Who { coll, value: who }
            }
            FormFoot { bad, onsave: save, onclose, onremove: (!new).then(|| EventHandler::new(move |_| account.remove(coll, &gone))) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn using_some() {
        assert_eq!(
            [
                after_use(2., "pcs"),
                after_use(0.5, "kg"),
                after_use(250., "g"),
                after_use(80., "ml")
            ],
            [1., -0.5, 150., 0.]
        );
    }
    #[test]
    fn letters_in_their_place() {
        let mut names = [
            "çilek", "Zeytin", "ıspanak", "incir", "cips", "hıyar", "Çay", "dut",
        ];
        names.sort_by_key(|n| sort_key(n));
        assert_eq!(
            names,
            [
                "cips", "Çay", "çilek", "dut", "hıyar", "ıspanak", "incir", "Zeytin"
            ]
        );
    }
}
