//! The week's meals and what still has to be bought for them (web/src/meals.ts, meal-plan.ts).
use super::{
    food,
    recipes::{Ingredient, at_home, fold, ingredients, line_of, same_product, shop_for},
    stock::{Search, finds, quantity, sort_key, space},
};
use crate::{
    home::{Screen, Tab, use_add},
    language::{self, t, with},
    menu::{More, use_menu},
    plan::{
        dates::{add, start_of_week, today},
        items::{on, words},
    },
    session::Account,
    ui::{Choice, DayField, Field, FormFoot, Icon, Shared, Sheet, Who, icon, read_number},
};
use chrono::{NaiveDate, Weekday};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::{Value, json};

pub const SLOTS: [(&str, &str); 4] = [
    ("breakfast", "meals.kahvalti"),
    ("lunch", "meals.ogle"),
    ("dinner", "meals.aksam"),
    ("snack", "meals.ara_ogun"),
];

pub fn slot(m: &Doc) -> &'static str {
    SLOTS
        .iter()
        .find(|s| s.0 == words(m, "slot"))
        .map_or("dinner", |s| s.0)
}
pub fn day(m: &Doc) -> Option<NaiveDate> {
    words(m, "date").parse().ok()
}
fn round(n: f64) -> f64 {
    (n * 100.).round() / 100.
}
/// The first number in "4 kişilik" or "2-3 servings".
fn servings_of(text: &str) -> Option<f64> {
    let from = text.find(|c: char| c.is_ascii_digit())?;
    let number: String = text[from..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || ".,".contains(*c))
        .collect();
    number
        .trim_end_matches(['.', ','])
        .replace(',', ".")
        .parse()
        .ok()
        .filter(|n| *n > 0.)
}
/// `n` of one unit in another, when it can be said so.
fn in_unit(to: Option<&str>, n: f64, from: Option<&str>) -> Option<f64> {
    if to == from {
        return Some(n);
    }
    let base = |u: Option<&str>| {
        Some(match u? {
            "kg" => ("g", 1000.),
            "g" => ("g", 1.),
            "l" => ("ml", 1000.),
            "ml" => ("ml", 1.),
            _ => return None,
        })
    };
    let (a, b) = (base(to)?, base(from)?);
    (a.0 == b.0).then_some(n * b.1 / a.1)
}
#[derive(Clone, Debug, PartialEq)]
struct Need {
    what: Ingredient,
    recipes: Vec<String>,
}
/// The ingredients of the meals that have a recipe, for as many people as each is meant for, added up.
fn needed(meals: &[Doc], recipes: &[Doc]) -> Vec<Need> {
    let mut all: Vec<Need> = vec![];
    for m in meals {
        let Some(r) = recipes
            .iter()
            .find(|r| !words(m, "recipe_id").is_empty() && words(r, "id") == words(m, "recipe_id"))
        else {
            continue;
        };
        let people = m
            .get("servings")
            .and_then(Value::as_f64)
            .filter(|n| *n > 0.);
        let factor = servings_of(words(r, "servings"))
            .zip(people)
            .map_or(1., |(base, n)| n / base);
        let title = words(r, "title").to_owned();
        for mut i in ingredients(r) {
            i.name = if i.name.is_empty() {
                i.raw.trim().into()
            } else {
                i.name.trim().into()
            };
            if i.name.is_empty() {
                continue;
            }
            i.quantity = i.quantity.map(|q| round(q * factor));
            let same = all.iter_mut().find(|n| {
                fold(&n.what.name) == fold(&i.name)
                    && match (n.what.quantity, i.quantity) {
                        (None, None) => n.what.unit == i.unit,
                        (Some(_), Some(q)) => {
                            in_unit(n.what.unit.as_deref(), q, i.unit.as_deref()).is_some()
                        }
                        _ => false,
                    }
            });
            if let Some(same) = same {
                if let (Some(has), Some(more)) = (
                    same.what.quantity,
                    i.quantity
                        .and_then(|q| in_unit(same.what.unit.as_deref(), q, i.unit.as_deref())),
                ) {
                    same.what.quantity = Some(round(has + more));
                }
                if !same.recipes.contains(&title) {
                    same.recipes.push(title.clone());
                }
            } else {
                all.push(Need {
                    what: i,
                    recipes: vec![title.clone()],
                });
            }
        }
    }
    all
}
/// What is needed, without what the fridge holds and what is on the list already.
fn missing(needed: Vec<Need>, fridge: &[Doc], list: &[Doc]) -> Vec<Need> {
    needed
        .into_iter()
        .filter_map(|mut n| {
            let name = &n.what.name;
            let listed = list
                .iter()
                .any(|s| !on(s, "checked") && same_product(words(s, "name"), name));
            if at_home(name, &[]) || fold(name) == "pepper" || listed {
                return None;
            }
            let home: Vec<&Doc> = fridge
                .iter()
                .filter(|f| same_product(words(f, "name"), name))
                .collect();
            if home.is_empty() {
                return Some(n);
            }
            // Having it in an amount that cannot be compared counts as enough.
            let mut left = n.what.quantity?;
            for f in home {
                left -= in_unit(
                    n.what.unit.as_deref(),
                    quantity(f)?,
                    Some(words(f, "unit")).filter(|u| !u.is_empty()),
                )?;
            }
            n.what.quantity = Some(round(left));
            (left > 0.).then_some(n)
        })
        .collect()
}
#[derive(Clone, PartialEq)]
enum Over {
    Meal(Option<String>, NaiveDate, &'static str),
    Missing(Vec<Need>),
}
#[component]
pub fn Meals() -> Element {
    let account = use_context::<Account>();
    let mut monday = use_signal(|| start_of_week(today(), Weekday::Mon));
    let mut over = use_signal(|| None::<Over>);
    use_add(move || {
        let week = *monday.peek();
        let day = if (week..add(week, 7)).contains(&today()) {
            today()
        } else {
            week
        };
        over.set(Some(Over::Meal(None, day, "dinner")))
    });
    let query = use_context::<Screen>().query;
    let client = account.records();
    let (all, recipes) = (client.records("meals"), client.records("recipes"));
    let week = |start: NaiveDate| {
        all.iter()
            .filter(|m| day(m).is_some_and(|d| (start..add(start, 7)).contains(&d)))
            .cloned()
            .collect::<Vec<Doc>>()
    };
    let here = week(monday());
    let need = needed(&here, &recipes);
    let (any, lacking) = (
        !need.is_empty(),
        missing(need, &client.records("fridge"), &client.records("shopping")),
    );
    // Last week's, without those already planned the same way.
    let same = |a: &Doc, b: &Doc| {
        slot(a) == slot(b)
            && words(a, "recipe_id") == words(b, "recipe_id")
            && fold(words(a, "title")) == fold(words(b, "title"))
    };
    let copies: Vec<Doc> = week(add(monday(), -7))
        .into_iter()
        .filter_map(|m| {
            let to = add(day(&m)?, 7);
            (!here.iter().any(|h| day(h) == Some(to) && same(h, &m))).then(|| {
                let mut copy = m;
                for key in ["id", "created_at", "updated_at"] {
                    copy.remove(key);
                }
                copy.insert("date".into(), to.to_string().into());
                copy
            })
        })
        .collect();
    let (n, lack) = (here.len(), lacking.len());
    let days = (0..7).map(|n| add(monday(), n));
    rsx! {
        div { class: "meal-toolbar",
            div { class: "meal-nav",
                button { class: "icon-btn", aria_label: t("meals.onceki_hafta"), onclick: move |_| monday.set(add(monday(), -7)), "‹" }
                button { class: "btn small", onclick: move |_| monday.set(start_of_week(today(), Weekday::Mon)), {t("meals.bu_hafta")} }
                button { class: "icon-btn", aria_label: t("meals.sonraki_hafta"), onclick: move |_| monday.set(add(monday(), 7)), "›" }
                b { class: "meal-range", {language::span(monday(), add(monday(), 6))} }
            }
            span { class: "spacer" }
            if !copies.is_empty() {
                button { class: "btn", onclick: move |_| { let n = copies.iter().filter(|m| account.put("meals", (*m).clone())).count(); account.say(with("meals.ogun_kopyalandi", n)) }, Icon { d: icon::COPY } {t("meals.gecen_haftayi_kopyala")} }
            }
            if lack > 0 { button { class: "btn primary", onclick: move |_| over.set(Some(Over::Missing(lacking.clone()))), Icon { d: icon::CART } {t("meals.eksikleri_alisverise_ekle")} } }
        }
        p { class: "meal-summary", span { {with("meals.ogun_planlandi", n)} }
            if any { span { class: if lack > 0 { "lacking" } else { "ok" }, {if lack > 0 { with("meals.eksik_malzeme", lack) } else { t("meals.malzemeler_tamam") }} } }
        }
        div { class: "meal-week",
            for d in days {
                section { key: "{d}", class: if d == today() { "meal-day today" } else { "meal-day" }, aria_label: language::long_day(d),
                    header { b { {language::weekday(d)} } span { {language::short_day(d)} } if d == today() { span { class: "pill", {t("meals.bugun")} } } }
                    for (key, label) in SLOTS {
                        div { key: "{key}", class: "meal-slot",
                            span { class: "slot-label", {t(label)} }
                            div { class: "slot-meals",
                                for m in here.iter().filter(|m| finds(&query(), words(m, "title")) && day(m) == Some(d) && slot(m) == key) { Meal { key: "{words(m, \"id\")}", meal: m.clone(), known: recipes.iter().any(|r| words(r, "id") == words(m, "recipe_id")), onedit: move |id| over.set(Some(Over::Meal(Some(id), d, key))) } }
                            }
                            button { class: "slot-add", aria_label: format!("{} · {}", t(label), t("meals.ogun_ekle")), onclick: move |_| over.set(Some(Over::Meal(None, d, key))), Icon { d: icon::PLUS } }
                        }
                    }
                }
            }
        }
        match over() {
            None => rsx! {},
            Some(Over::Meal(id, day, slot)) => rsx! { MealEditor { id, day, slot, onclose: move |_| over.set(None) } },
            Some(Over::Missing(list)) => rsx! { Missing { list, onclose: move |_| over.set(None) } },
        }
    }
}
#[component]
fn Meal(meal: Doc, known: bool, onedit: EventHandler<String>) -> Element {
    let mut screen = use_context::<Screen>();
    let (id, recipe) = (
        words(&meal, "id").to_owned(),
        words(&meal, "recipe_id").to_owned(),
    );
    let edit = {
        let id = id.clone();
        use_callback(move |()| onedit(id.clone()))
    };
    let menu = use_menu("meals", id.clone(), edit, None);
    let people = meal
        .get("servings")
        .and_then(Value::as_f64)
        .filter(|n| *n > 0.);
    rsx! {
        div { class: if known { "meal has-recipe" } else { "meal" }, title: words(&meal, "note"), oncontextmenu: menu,
            if known { button { class: "icon-btn", aria_label: t("meals.tarifi_ac"), title: t("meals.tarifi_ac"), onclick: move |_| { screen.recipe.set(Some(recipe.clone())); screen.tab.set(Tab::Recipes) }, Icon { d: icon::BOOK } } }
            button { class: "link meal-title", onclick: move |_| edit(()), {words(&meal, "title")} }
            if let Some(n) = people { small { class: "meal-servings", {with("meals.kisilik", crate::amounts::number(n, 0, 1))} } }
            Shared { space: space(&meal) }
            More { coll: "meals", id, onedit: edit }
        }
    }
}
#[component]
fn MealEditor(
    id: Option<String>,
    day: NaiveDate,
    slot: &'static str,
    onclose: EventHandler<()>,
) -> Element {
    let account = use_context::<Account>();
    let old = use_hook(|| {
        id.as_ref()
            .and_then(|id| account.client().record("meals", id))
            .unwrap_or_default()
    });
    let mut recipes = use_hook(|| account.client().records("recipes"));
    recipes.sort_by_cached_key(|r| sort_key(words(r, "title")));
    let mut date = use_signal(|| day);
    let mut when = use_signal(|| slot.to_owned());
    let mut title = use_signal(|| words(&old, "title").to_owned());
    let mut picked = use_signal(|| words(&old, "recipe_id").to_owned());
    let people = use_signal(|| {
        old.get("servings")
            .and_then(Value::as_f64)
            .map(|n| n.to_string())
            .unwrap_or_default()
    });
    let note = use_signal(|| words(&old, "note").to_owned());
    let who = use_signal(|| {
        if old.is_empty() {
            account.place("meals")
        } else {
            space(&old)
        }
    });
    let query = use_signal(String::new);
    let bad = title().trim().is_empty() || read_number(&people()).is_none();
    let shown: Vec<(String, String)> = recipes
        .iter()
        .filter(|r| finds(&query(), words(r, "title")))
        .take(40)
        .map(|r| (words(r, "id").to_owned(), words(r, "title").to_owned()))
        .collect();
    let save = {
        let (id, recipes) = (id.clone(), recipes.clone());
        move |_| {
            let mut doc = id
                .as_ref()
                .and_then(|id| account.client().record("meals", id))
                .unwrap_or_default();
            // Another name is another meal.
            let recipe = recipes
                .iter()
                .find(|r| words(r, "id") == picked() && words(r, "title").trim() == title().trim())
                .map(|r| words(r, "id").to_owned());
            let people = read_number(&people())
                .flatten()
                .filter(|n| *n > 0.)
                .map(|n| (n * 10.).round() / 10.);
            for (key, value) in [
                ("date", json!(date().to_string())),
                ("slot", json!(when())),
                ("title", json!(title().trim())),
                ("recipe_id", json!(recipe)),
                ("servings", json!(people)),
                ("note", json!(note().trim())),
            ] {
                doc.insert(key.into(), value);
            }
            account.put_in("meals", doc, who());
            onclose(());
        }
    };
    rsx! {
        Sheet { title: t(if id.is_none() { "meals.ogun_ekle" } else { "meals.ogunu_duzenle" }), onclose,
            div { class: "fields",
                DayField { label: t("meals.gun"), value: date(), onchoose: move |d: Option<NaiveDate>| date.set(d.unwrap_or_else(today)) }
                Choice { label: t("meals.ogun"), value: when(), options: SLOTS.iter().map(|s| (s.0.to_owned(), t(s.1))).collect::<Vec<_>>(), onchoose: move |s| when.set(s) }
                Who { coll: "meals", value: who }
            }
            Field { label: t("meals.ya_da_yaz"), value: title, hint: t("meals.orn_disarida_yemek") }
            if recipes.is_empty() { p { class: "hint", {t("meals.tarif_yok")} } } else {
                p { class: "opts-label", {t("meals.tariflerden_sec")} }
                Search { value: query, hint: t("meals.tariflerde_ara") }
                div { class: "meal-recipes", role: "listbox",
                    for (id, name) in shown { button { key: "{id}", r#type: "button", class: if picked() == id { "meal-recipe on" } else { "meal-recipe" }, aria_selected: picked() == id, onclick: move |_| { picked.set(id.clone()); title.set(name.clone()) }, Icon { d: icon::BOOK } span { class: "grow", "{name}" } } }
                }
            }
            div { class: "fields wide",
                Field { label: t("meals.kisi_sayisi"), value: people, bad: read_number(&people()).is_none() }
                Field { label: t("meals.not"), value: note }
            }
            FormFoot { bad, onsave: save, onclose, onremove: id.map(|id| EventHandler::new(move |()| account.remove("meals", &id))) }
        }
    }
}
#[component]
fn Missing(list: Vec<Need>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut off = use_signal(Vec::<usize>::new);
    let all = list.clone();
    let add = move |_| {
        let lines: Vec<String> = all
            .iter()
            .enumerate()
            .filter(|(i, _)| !off().contains(i))
            .map(|(_, n)| line_of(&n.what))
            .collect();
        if !lines.is_empty() {
            shop_for(account, &lines, None);
        }
        onclose(());
    };
    rsx! {
        Sheet { title: t("meals.alisverise_eklenecekler"), onclose,
            p { class: "hint", {t("meals.eksik_aciklama")} }
            div { class: "meal-missing",
                for (i, n) in list.into_iter().enumerate() {
                    label { key: "{i}", class: "meal-missing-row",
                        input { r#type: "checkbox", checked: !off().contains(&i), oninput: move |_| { let mut now = off(); if now.contains(&i) { now.retain(|x| *x != i) } else { now.push(i) } off.set(now) } }
                        span { class: "grow", b { "{n.what.name}" } " " span { class: "amount", {food::amount(n.what.quantity, n.what.unit.as_deref().unwrap_or_default())} } small { {n.recipes.join(", ")} } }
                    }
                }
            }
            div { class: "row foot", span { class: "spacer" } button { class: "btn", r#type: "button", onclick: move |_| onclose(()), {t("ai.vazgec")} } button { class: "btn primary", r#type: "button", onclick: add, {t("recipes.alisverise_ekle")} } }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_as_the_web_client() {
        let cases: Value = serde_json::from_str(include_str!("../../tests/house.json")).unwrap();
        for c in cases["plan"].as_array().unwrap() {
            let docs = |key: &str| {
                c[key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|d| d.as_object().unwrap().clone())
                    .collect::<Vec<Doc>>()
            };
            let show = |list: &[Need]| {
                list.iter()
                    .map(|n| {
                        (
                            n.what.name.clone(),
                            n.what.quantity,
                            n.what.unit.clone(),
                            n.recipes.clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let wanted = |key: &str| {
                c[key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| {
                        (
                            n["name"].as_str().unwrap().to_owned(),
                            n["quantity"].as_f64(),
                            n["unit"].as_str().map(str::to_owned),
                            n["recipes"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|r| r.as_str().unwrap().to_owned())
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let need = needed(&docs("meals"), &docs("recipes"));
            assert_eq!(show(&need), wanted("needed"));
            assert_eq!(
                show(&missing(need, &docs("fridge"), &docs("list"))),
                wanted("missing"),
                "{c}"
            );
        }
    }
}
