//! Recipes, and which of their ingredients are at home (web/src/recipes.ts, ingredient-name.ts).
use super::found::FromWeb;
use super::{
    food,
    stock::{add_to_shopping, finds, quantity, sort_key, space},
};
use crate::{
    amounts,
    home::{Screen, use_add},
    language::{t, with},
    menu::{More, use_menu},
    plan::{dates::parse, items::words},
    session::Account,
    ui::{Choice, Empty, Field, FormFoot, Icon, Shared, Sheet, Who, icon},
};
use chrono::Local;
use dioxus::prelude::*;
use fancy_regex::Regex;
use reminote_client::Doc;
use serde_json::{Value, json};
use std::{collections::HashSet, sync::LazyLock};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const KINDS: [(&str, &str); 14] = [
    ("breakfast", "food.kahvalti"),
    ("soup", "food.corbalar"),
    ("main", "food.ana_yemekler"),
    ("meat", "food.et_yemekleri"),
    ("chicken", "food.tavuk"),
    ("seafood", "food.balik_ve_deniz_urunleri"),
    ("vegetable", "food.sebze_ve_zeytinyagli"),
    ("pastaRice", "food.makarna_ve_pilav"),
    ("salad", "food.salatalar"),
    ("appetizer", "food.meze_ve_aperatif"),
    ("pastry", "food.hamur_isi"),
    ("dessert", "food.tatlilar"),
    ("drinks", "food.icecekler"),
    ("other", "food.diger"),
];
const KIND_WORDS: [(&str, &str); 11] = [
    ("soup", "çorba|soup"),
    (
        "dessert",
        "tatlı|kek|kurabiye|pasta|muhallebi|sütlaç|baklava|cake|cookie|dessert",
    ),
    ("pastry", "börek|poğaça|açma|pide|ekmek|çörek|gözleme"),
    ("salad", "salata|salad"),
    ("breakfast", "kahvaltı|menemen|omlet|breakfast"),
    ("chicken", "tavuk|chicken"),
    ("seafood", "balık|somon|karides|levrek|fish|salmon"),
    ("meat", "köfte|kıyma|et |kebap|kuzu|beef|lamb"),
    ("pastaRice", "makarna|pilav|erişte|pasta|rice"),
    ("vegetable", "zeytinyağlı|sebze|dolma|sarma|fasulye|ıspanak"),
    ("drinks", "limonata|smoothie|şerbet|ayran|kokteyl"),
];
pub fn guess_kind(title: &str) -> &'static str {
    let title = format!(" {} ", food::key(title));
    KIND_WORDS
        .iter()
        .find(|k| k.1.split('|').any(|w| title.contains(w)))
        .map_or("other", |k| k.0)
}
fn kind(r: &Doc) -> &str {
    Some(words(r, "category"))
        .filter(|c| !c.is_empty())
        .unwrap_or("other")
}
fn kind_label(kind: &str) -> String {
    t(KINDS
        .iter()
        .find(|k| k.0 == kind)
        .map_or("food.diger", |k| k.1))
}
#[derive(Clone, Debug, PartialEq)]
pub struct Ingredient {
    pub raw: String,
    pub name: String,
    pub quantity: Option<f64>,
    pub unit: Option<String>,
}
pub fn ingredient(line: &str) -> Ingredient {
    let p = food::read(line);
    Ingredient {
        raw: line.trim().into(),
        name: p.name,
        quantity: p.quantity,
        unit: p.unit,
    }
}
pub fn ingredients(r: &Doc) -> Vec<Ingredient> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    r.get("ingredients")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|i| i.is_object())
        .map(|i| Ingredient {
            raw: text(&i["raw"]),
            name: text(&i["name"]),
            quantity: i["quantity"].as_f64(),
            unit: i["unit"]
                .as_str()
                .filter(|u| !u.is_empty())
                .map(str::to_owned),
        })
        .collect()
}
fn lines(r: &Doc, key: &str) -> Vec<String> {
    r.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|l| Some(l.as_str()?.to_owned()))
        .collect()
}
/// Small letters without their marks.
pub fn fold(name: &str) -> String {
    let marked = food::key(name).replace('ı', "i");
    food::key(
        &marked
            .nfd()
            .filter(|c| !is_combining_mark(*c))
            .collect::<String>(),
    )
}
/// Equal names, or the words of one appear whole in the other ("domates", "cherry domates").
pub fn same_product(a: &str, b: &str) -> bool {
    let (a, b) = (format!(" {} ", fold(a)), format!(" {} ", fold(b)));
    a.trim() != "" && b.trim() != "" && (a.contains(&b) || b.contains(&a))
}
const STAPLES: [&str; 8] = [
    "su",
    "tuz",
    "karabiber",
    "sıcak su",
    "ılık su",
    "soğuk su",
    "water",
    "salt",
];
pub fn at_home(name: &str, fridge: &[Doc]) -> bool {
    STAPLES.contains(&food::key(name).as_str())
        || fridge.iter().any(|f| same_product(words(f, "name"), name))
}
/// A line for another number of helpings.
fn scaled(i: &Ingredient, factor: f64) -> String {
    let p = food::read(&i.raw);
    let times = |n: f64| amounts::number((n * factor * 100.).round() / 100., 0, 2);
    match p.quantity {
        Some(q) if factor != 1. => {
            let low = food::range_start(&i.raw)
                .map(|n| format!("{}-", times(n)))
                .unwrap_or_default();
            let unit = p
                .unit
                .map(|u| format!("{} ", food::unit_label(&u)))
                .unwrap_or_default();
            format!("{low}{} {unit}{}", times(q), p.name)
        }
        _ if i.raw.is_empty() => i.name.clone(),
        _ => i.raw.clone(),
    }
}
fn pattern(body: &str) -> Regex {
    Regex::new(body).expect("a pattern of ours")
}
const SIZES: &str = "büyük|küçük|orta boy|orta|large|small|medium|yarım|çeyrek|half";
static MEASURE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?i)^(?:(?:{SIZES})\s+)?(?:su bardağı|çay bardağı|kahve fincanı|yemek kaşığı|tatlı kaşığı|çay kaşığı|kahve kaşığı|tutam|dal|demet|adet|yaprak|diş|baş|avuç|dilim|parça|paket|kutu|kase|bardak|kaşık|litre|lt|ml|kg|gr|g|gram|kilo|tane|kavanoz|şişe|fincan|cup|cups|tbsp|tsp|tablespoons?|teaspoons?|pinch|bunch|sprigs?|cloves?|pieces?|slices?|cans?|packs?|oz|lb|lbs|handful)\.?(?=\s|$)\s*"
    ))
});
static SIZE: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"(?i)^(?:{SIZES})(?=\s)\s*")));
static AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)^(?:[0-9.,/½¼¾⅓⅔-]+|bir|iki|üç|dört|beş|altı|yedi|sekiz|dokuz|on|one|two|three|four|five|a|an)(?=\s|$)\s*",
    )
});
/// What to buy for a line of a recipe, without how much of it or how it is cut. None for water and ice.
pub fn to_buy(line: &str) -> Option<String> {
    static BRACKETS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\([^)]*\)"));
    static END: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?<![0-9]),|,(?![0-9])|[;:]| - "));
    static OF: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:of|de)\s+"));
    static TAIL: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)\s+(?:için|for garnish|to taste|isteğe göre|isteğe bağlı|yeteri kadar|kadar)$",
        )
    });
    static WATER: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)^(su|ılık su|sıcak su|soğuk su|kaynar su|buz|water|ice|warm water|cold water|hot water)$",
        )
    });
    let text = BRACKETS.replace_all(line, " ").into_owned();
    let first = END
        .split(&text)
        .flatten()
        .next()
        .unwrap_or_default()
        .to_owned();
    let mut s = first.split_whitespace().collect::<Vec<_>>().join(" ");
    for _ in 0..4 {
        let before = s.clone();
        for p in [&AMOUNT, &MEASURE, &SIZE, &OF] {
            s = p.replace(&s, "").into_owned();
        }
        s = s.trim().to_owned();
        if s == before {
            break;
        }
    }
    s = TAIL.replace(&s, "").trim().to_owned();
    if s.is_empty() || WATER.is_match(&s).unwrap_or(false) {
        return None;
    }
    let mut rest = s.chars();
    let first = match rest.next()? {
        'i' => "İ".to_owned(),
        c => c.to_uppercase().to_string(),
    };
    Some(first + rest.as_str())
}
/// Puts the products behind these lines on the shopping list, each once.
pub fn shop_for(account: Account, lines: &[String], recipe: Option<&str>) {
    let mut seen = HashSet::new();
    let names: Vec<String> = lines
        .iter()
        .filter_map(|l| to_buy(l))
        .filter(|n| seen.insert(food::key(n)))
        .collect();
    let n = names
        .iter()
        .filter(|n| add_to_shopping(account, n, None, recipe))
        .count();
    account.say(with("recipes.malzeme_alisveris_listesine_eklendi", n));
}
pub fn line_of(i: &Ingredient) -> String {
    let parts = [
        i.quantity.map(|q| q.to_string()).unwrap_or_default(),
        if i.unit.as_deref() == Some("pcs") {
            "adet".into()
        } else {
            i.unit.clone().unwrap_or_default()
        },
        i.name.clone(),
    ];
    parts
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
#[component]
pub fn Recipes() -> Element {
    let account = use_context::<Account>();
    let screen = use_context::<Screen>();
    let query = use_context::<Screen>().query;
    let mut editing = use_signal(|| None::<String>);
    let mut chosen = use_signal(|| None::<String>);
    let mut adding = use_signal(|| false);
    use_add(move || adding.set(true));
    let mut searching = use_signal(|| false);
    let client = account.records();
    let mut all = client.records("recipes");
    if let Some(r) =
        (screen.recipe)().and_then(|id| all.iter().find(|r| words(r, "id") == id).cloned())
    {
        return rsx! { Recipe { recipe: r } };
    }
    all.sort_by_cached_key(|r| sort_key(words(r, "title")));
    let present: Vec<_> = KINDS
        .iter()
        .filter(|k| all.iter().any(|r| kind(r) == k.0))
        .copied()
        .collect();
    let text = |r: &Doc| {
        format!(
            "{} {}",
            words(r, "title"),
            ingredients(r)
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        )
    };
    let shown: Vec<Doc> = all
        .iter()
        .filter(|r| {
            chosen().is_none_or(|c| kind(r) == c)
                && query().split_whitespace().all(|w| finds(w, &text(r)))
        })
        .cloned()
        .collect();
    rsx! {
        div { class: "page-head",
            button { class: "btn", onclick: move |_| searching.set(true), Icon { d: icon::GLOBE } {t("recipes.web_de_tarif_ara")} }
            button { class: "btn", onclick: move |_| searching.set(true), Icon { d: icon::LINK } {t("recipes.baglantidan_ekle")} }
        }
        if !present.is_empty() {
            div { class: "chips note-tags",
                button { class: if chosen().is_none() { "chip on" } else { "chip" }, onclick: move |_| chosen.set(None), {t("fridge.tumu")} }
                for (key, label) in present { button { key: "{key}", class: if chosen().as_deref() == Some(key) { "chip on" } else { "chip" }, onclick: move |_| chosen.set(Some(key.into())), {t(label)} } }
            }
        }
        if shown.is_empty() { Empty { d: icon::BOOK, text: t(if all.is_empty() { "recipes.henuz_tarif_yok_baglantidan_ekleyin_ya" } else { "recipes.eslesen_tarif_yok" }) } }
        div { class: "recipe-grid",
            for r in shown {
                Tile { key: "{words(&r, \"id\")}", recipe: r, onedit: move |id| editing.set(Some(id)) }
            }
        }
        if let Some(id) = editing() { RecipeEditor { id: Some(id), onclose: move |_| editing.set(None) } }
        if searching() { FromWeb { onclose: move |_| searching.set(false) } }
        if adding() { RecipeEditor { id: None, onclose: move |_| adding.set(false) } }
    }
}
#[component]
fn Tile(recipe: Doc, onedit: EventHandler<String>) -> Element {
    let mut screen = use_context::<Screen>();
    let (id, r) = (words(&recipe, "id").to_owned(), recipe);
    let (more, open) = (id.clone(), id.clone());
    let edit = {
        let id = id.clone();
        use_callback(move |()| onedit(id.clone()))
    };
    let menu = use_menu("recipes", id.clone(), edit, None);
    // The renderer draws no picture of an address in a style.
    let picture = Some(words(&r, "image_url")).filter(|p| p.starts_with("https://"));
    let time = minutes(&r).map_or_else(String::new, |m| format!(" · {}", with("recipes.time", m)));
    let has = t("recipes.malzeme").replace("{{p4}}", &ingredients(&r).len().to_string());
    rsx! {
        article { class: "recipe-card", tabindex: "0", oncontextmenu: menu, onclick: move |_| screen.recipe.set(Some(open.clone())),
            div { class: "img", if let Some(picture) = picture { img { src: "{picture}", alt: "", loading: "lazy" } } else { Icon { d: icon::UTENSILS } } }
            div { class: "body", b { {words(&r, "title")} }
                div { class: "sub", {has.replace("{{p5}}", &time)} }
                Shared { space: space(&r) }
            }
            More { coll: "recipes", id: more, onedit: edit, floating: true }
        }
    }
}
fn minutes(r: &Doc) -> Option<i64> {
    r.get("total_time_minutes")
        .and_then(Value::as_f64)
        .map(|m| m as i64)
        .filter(|m| *m > 0)
}
#[component]
fn Recipe(recipe: Doc) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut factor = use_signal(|| 1.);
    let mut editing = use_signal(|| false);
    let r = recipe;
    let id = words(&r, "id").to_owned();
    let (fridge, list) = (account.records().records("fridge"), ingredients(&r));
    let missing: Vec<String> = list
        .iter()
        .filter(|i| !at_home(&i.name, &fridge))
        .map(line_of)
        .collect();
    let (steps, source) = (
        lines(&r, "instructions"),
        words(&r, "source_url").to_owned(),
    );
    let (all_id, n) = (id.clone(), missing.len());
    rsx! {
        div { class: "page-head",
            button { class: "btn", onclick: move |_| screen.recipe.set(None), {t("recipes.tarifler")} }
            h2 { {words(&r, "title")} }
            button { class: "btn", onclick: move |_| editing.set(true), Icon { d: icon::EDIT } {t("expense-import.duzenle")} }
        }
        div { class: "recipe-detail",
            if words(&r, "image_url").starts_with("https://") { img { class: "hero", src: words(&r, "image_url"), alt: "", referrerpolicy: "no-referrer" } }
            div { class: "meta", span { class: "pill", {kind_label(kind(&r))} }
                if let Some(m) = minutes(&r) { span { class: "pill", Icon { d: icon::TIMER } {with("recipes.time", m)} } }
                if !words(&r, "servings").is_empty() { span { class: "pill", Icon { d: icon::UTENSILS } {words(&r, "servings")} } }
                if source.starts_with("https://") { a { class: "pill", href: "{source}", target: "_blank", rel: "noopener noreferrer", {t("recipes.kaynak")} } }
            }
            div { class: "list",
                div { class: "list-title", span { {t("recipes.malzemeler")} } {t("recipes.olcek")}
                    for (f, label) in [(0.5, "½×"), (1., "1×"), (2., "2×"), (3., "3×")] { button { key: "{label}", class: if factor() == f { "chip on" } else { "chip" }, onclick: move |_| factor.set(f), "{label}" } }
                }
                for (k, i) in list.into_iter().enumerate() {
                    {
                        let home = at_home(&i.name, &fridge);
                        let (line, id) = (line_of(&i), id.clone());
                        rsx! {
                            div { key: "{k}", class: "item flat",
                                span { class: if home { "at-home yes" } else { "at-home" }, role: "img", aria_label: t(if home { "recipes.evde_var" } else { "recipes.evde_yok" }), if home { Icon { d: icon::CHECK } } }
                                div { class: "grow name", {scaled(&i, factor())} }
                                if !home { button { class: "icon-btn", aria_label: t("recipes.alisverise_ekle"), title: t("recipes.alisverise_ekle"), onclick: move |_| shop_for(account, std::slice::from_ref(&line), Some(&id)), Icon { d: icon::CART } } }
                            }
                        }
                    }
                }
                if n > 0 { div { class: "item flat", span { class: "grow sub", {with("recipes.malzeme_evde_yok", n)} } button { class: "btn primary", onclick: move |_| shop_for(account, &missing, Some(&all_id)), {t("recipes.eksikleri_alisverise_ekle")} } } }
            }
            if !steps.is_empty() { h3 { {t("recipes.yapilisi")} } ol { class: "steps plain", for (k, s) in steps.into_iter().enumerate() { li { key: "{k}", b { class: "step", "{k + 1}" } span { "{s}" } } } } }
            if !words(&r, "notes").is_empty() { h3 { {t("recipes.notlar")} } p { {words(&r, "notes")} } }
        }
        if editing() { RecipeEditor { id: Some(id), onclose: move |_| editing.set(false) } }
    }
}
#[component]
fn RecipeEditor(id: Option<String>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let old = use_hook(|| {
        id.as_ref()
            .and_then(|id| account.client().record("recipes", id))
            .unwrap_or_default()
    });
    let title = use_signal(|| words(&old, "title").to_owned());
    let mut category = use_signal(|| words(&old, "category").to_owned());
    let servings = use_signal(|| words(&old, "servings").to_owned());
    let time = use_signal(|| minutes(&old).map(|m| m.to_string()).unwrap_or_default());
    let image = use_signal(|| words(&old, "image_url").to_owned());
    let mut needs = use_signal(|| {
        ingredients(&old)
            .into_iter()
            .map(|i| if i.raw.is_empty() { line_of(&i) } else { i.raw })
            .collect::<Vec<_>>()
            .join("\n")
    });
    let mut steps = use_signal(|| lines(&old, "instructions").join("\n"));
    let mut notes = use_signal(|| words(&old, "notes").to_owned());
    let who = use_signal(|| {
        if old.is_empty() {
            account.place("recipes")
        } else {
            space(&old)
        }
    });
    let bad_time = !time().trim().is_empty() && time().trim().parse::<u32>().is_err();
    let now = move || {
        if category().is_empty() {
            guess_kind(&title()).to_owned()
        } else {
            category()
        }
    };
    let save = {
        let (id, old) = (id.clone(), old.clone());
        move |_| {
            let mut doc = id
                .as_ref()
                .and_then(|id| account.client().record("recipes", id))
                .unwrap_or_else(|| old.clone());
            let split = |text: String| {
                text.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            };
            let list: Vec<Value> = split(needs())
                .iter()
                .map(|l| {
                    let i = ingredient(l);
                    json!({"raw": i.raw, "name": i.name, "quantity": i.quantity, "unit": i.unit})
                })
                .collect();
            let some = |text: String| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
            for (key, value) in [
                ("title", json!(title().trim())),
                ("category", json!(now())),
                ("servings", json!(some(servings()))),
                (
                    "total_time_minutes",
                    json!(time().trim().parse::<u32>().ok().filter(|t| *t > 0)),
                ),
                ("image_url", json!(some(image()))),
                ("ingredient_count", json!(list.len())),
                ("ingredients", json!(list)),
                ("instructions", json!(split(steps()))),
                ("notes", json!(notes().trim())),
                ("customized", json!(true)),
            ] {
                doc.insert(key.into(), value);
            }
            if id.is_none() {
                doc.insert("source_url".into(), Value::Null);
            }
            let place = reminote_client::Place::from(who());
            if let Some(saved) = account.save_as("recipes", doc, &place) {
                screen.recipe.set(Some(saved));
            }
            onclose(());
        }
    };
    rsx! {
        Sheet { title: t(if id.is_none() { "recipes.yeni_tarif" } else { "recipes.tarifi_duzenle" }), onclose,
            Field { label: t("recipes.ad"), value: title }
            div { class: "fields",
                Choice { label: t("expense-import.kategori"), value: now(), options: KINDS.iter().map(|k| (k.0.to_owned(), t(k.1))).collect::<Vec<_>>(), onchoose: move |c| category.set(c) }
                Who { coll: "recipes", value: who }
            }
            div { class: "fields wide",
                Field { label: t("recipes.porsiyon"), value: servings, hint: t("recipes.or_4_kisilik") }
                Field { label: t("recipes.sure_dk"), value: time, bad: bad_time }
            }
            Field { label: t("recipes.gorsel_baglantisi"), value: image, hint: "https://…" }
            label { class: "field", {t("recipes.malzemeler_her_satira_bir_tane")} textarea { rows: "6", value: "{needs}", oninput: move |e| needs.set(e.value()) } }
            label { class: "field", {t("recipes.yapilisi_her_satira_bir_adim")} textarea { rows: "6", value: "{steps}", oninput: move |e| steps.set(e.value()) } }
            label { class: "field", {t("recipes.notlar")} textarea { rows: "2", value: "{notes}", oninput: move |e| notes.set(e.value()) } }
            FormFoot { bad: title().trim().is_empty() || bad_time, onsave: save, onclose, onremove: id.map(|id| EventHandler::new(move |()| { account.remove("recipes", &id); screen.recipe.set(None) })) }
        }
    }
}
/// Saved recipes by how little is missing for them, and what has to be used soon.
#[component]
pub fn Kitchen() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let (client, now) = (account.records(), Local::now());
    let stock: Vec<Doc> = client
        .records("fridge")
        .into_iter()
        .filter(|f| {
            quantity(f).unwrap_or(1.) > 0. && parse(words(f, "expires_at")).is_none_or(|e| e >= now)
        })
        .collect();
    let soon: Vec<Doc> = stock
        .iter()
        .filter(|f| {
            parse(words(f, "expires_at")).is_some_and(|e| e <= now + chrono::TimeDelta::days(3))
        })
        .cloned()
        .collect();
    let mut rows: Vec<(usize, usize, String, String)> = client
        .records("recipes")
        .iter()
        .filter_map(|r| {
            let list = ingredients(r);
            let missing = list.iter().filter(|i| !at_home(&i.name, &stock)).count();
            let urgent = soon
                .iter()
                .filter(|f| list.iter().any(|i| same_product(words(f, "name"), &i.name)))
                .count();
            (!list.is_empty()).then(|| {
                (
                    missing,
                    urgent,
                    words(r, "id").to_owned(),
                    words(r, "title").to_owned(),
                )
            })
        })
        .collect();
    rows.sort_by_key(|r| (r.0, std::cmp::Reverse(r.1)));
    let names = soon
        .iter()
        .map(|f| words(f, "name"))
        .collect::<Vec<_>>()
        .join(", ");
    let say = crate::language::either;
    rsx! {
        p { b { {say("3 gün içinde tüket", "Use within 3 days")} } " · " if names.is_empty() { "—" } else { "{names}" } }
        p { {say("Kayıtlı tariflerin eksik malzeme sayısına göre sıralandı. Miktarları ayrıca kontrol et.", "Saved recipes ranked by missing ingredients. Check quantities separately.")} }
        for (missing, urgent, id, title) in rows {
            button { key: "{id}", class: "tool-row", onclick: { let id = id.clone(); move |_| { screen.recipe.set(Some(id.clone())); screen.tab.set(crate::home::Tab::Recipes) } },
                b { "{title}" } small { "{missing} " {say("eksik", "missing")} " · {urgent} " {say("öncelikli", "expiring")} }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_as_the_web_client() {
        let cases: Value = serde_json::from_str(include_str!("../../tests/house.json")).unwrap();
        for c in cases["buy"].as_array().unwrap() {
            assert_eq!(json!(to_buy(c["line"].as_str().unwrap())), c["name"], "{c}");
        }
        for c in cases["same"].as_array().unwrap() {
            assert_eq!(
                json!(same_product(
                    c["a"].as_str().unwrap(),
                    c["b"].as_str().unwrap()
                )),
                c["same"],
                "{c}"
            );
        }
    }
    #[test]
    fn other_helpings() {
        VirtualDom::new(|| rsx! {}).in_scope(dioxus::core::ScopeId::ROOT, || {
            crate::language::speak("tr");
            assert_eq!(
                scaled(&ingredient("2-3 adet domates"), 2.),
                "4-6 adet domates"
            );
            assert_eq!(
                scaled(&ingredient("1 1/2 su bardağı süt"), 0.5),
                "0,75 su bardağı süt"
            );
            assert_eq!(scaled(&ingredient("tuz"), 3.), "tuz");
        });
        assert_eq!(
            [
                guess_kind("Mercimek Çorbası"),
                guess_kind("Kuzu et sote"),
                guess_kind("x")
            ],
            ["soup", "meat", "other"]
        );
    }
}
