//! Recipes from the web: found in the site's list of publishers' pages, or read from a link
//! (web/src/recipe-discovery.ts). Only what a page itself says of its recipe is taken.
use super::recipes::{guess_kind, ingredient};
use crate::{
    home::Screen,
    language::{self, t, with},
    session::Account,
    ui::{Icon, Line, Sheet, icon},
};
use dioxus::prelude::*;
use fancy_regex::{Captures, Regex};
use futures_util::{StreamExt, stream};
use reminote_client::{Client, Doc, Error, Place};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::LazyLock};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use url::{Host, Url};

/// The server fetches pages of these for browsers too, which may not read them by themselves.
const PUBLISHERS: [&str; 6] = [
    "yemek.com",
    "www.nefisyemektarifleri.com",
    "www.bbcgoodfood.com",
    "www.allrecipes.com",
    "www.lezzet.com.tr",
    "www.ardaninmutfagi.com",
];
const SHOWN: usize = 6;
const ASKED: usize = 20;

#[derive(Clone, Deserialize)]
struct Pages {
    origin: String,
    language: String,
    paths: Vec<String>,
}
fn words_of(text: &str) -> Vec<String> {
    let plain: String = text
        .to_lowercase()
        .replace('ı', "i")
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .collect();
    plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}
fn terms(query: &str) -> Vec<String> {
    const LITTLE: [&str; 13] = [
        "tarif",
        "tarifi",
        "tarifleri",
        "nasil",
        "yapilir",
        "recipe",
        "recipes",
        "how",
        "to",
        "make",
        "ve",
        "ile",
        "and",
    ];
    let mut seen = BTreeSet::new();
    words_of(query)
        .into_iter()
        .filter(|w| !LITTLE.contains(&w.as_str()) && seen.insert(w.clone()))
        .collect()
}
/// How well the name of a page fits; None when a word is missing.
fn score(path: &str, terms: &[String]) -> Option<f64> {
    let slug = path.split('/').rfind(|p| !p.is_empty())?;
    let slug = url::form_urlencoded::parse(slug.replace('+', "%2B").as_bytes())
        .next()?
        .0
        .into_owned();
    let tokens = words_of(&slug);
    if terms.is_empty()
        || !terms
            .iter()
            .all(|t| tokens.iter().any(|x| x.starts_with(t)))
    {
        return None;
    }
    let exact = terms.iter().filter(|t| tokens.contains(t)).count();
    let phrase = tokens.join(" ").contains(&terms.join(" "));
    Some(exact as f64 * 10. + if phrase { 12. } else { 0. } - tokens.len() as f64 * 0.5)
}
/// A page of the web and nothing else: no address of a home network, no password in it.
fn page(link: &str) -> Option<Url> {
    let mut url = Url::parse(link.trim()).ok().filter(|u| {
        link.len() <= 2048
            && u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
    })?;
    let Some(Host::Domain(name)) = url.host() else {
        return None;
    };
    let (_, last) = name.rsplit_once('.')?;
    if [
        "local",
        "localhost",
        "internal",
        "test",
        "example",
        "invalid",
        "onion",
    ]
    .contains(&last)
    {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}
fn pattern(body: &str) -> Regex {
    Regex::new(body).expect("a part of a page")
}
static TAGS: LazyLock<Regex> = LazyLock::new(|| pattern(r"<[^>]*>"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s+"));
static SIGNS: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"&(#[xX][0-9a-fA-F]{1,6}|#\d{1,7}|[a-zA-Z]{2,8}\d{0,2});"));
static DATA: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?is)<script[^>]*type\s*=\s*["']?application/ld\+json[^>]*>(.*?)</script>"#)
});
static SENTENCE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\r?\n|(?<=[.!?])\s+(?=\p{Lu})"));
static LENGTH: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^P(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:\d+S)?)?$"));

fn sign(found: &Captures) -> String {
    let whole = found.get(0).map_or("", |m| m.as_str());
    let name = found.get(1).map_or("", |m| m.as_str());
    let code = match name.strip_prefix('#') {
        Some(n) => n
            .strip_prefix(['x', 'X'])
            .map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok()),
        None => None,
    };
    if let Some(c) = code.and_then(char::from_u32) {
        return c.into();
    }
    match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" | "rsquo" | "lsquo" => "'",
        "ldquo" | "rdquo" => "\"",
        "nbsp" => " ",
        "deg" => "°",
        "frac12" => "½",
        "frac14" => "¼",
        "frac34" => "¾",
        "ndash" => "–",
        "mdash" => "—",
        "hellip" => "…",
        "ccedil" => "ç",
        "Ccedil" => "Ç",
        "ouml" => "ö",
        "Ouml" => "Ö",
        "uuml" => "ü",
        "Uuml" => "Ü",
        "eacute" => "é",
        "egrave" => "è",
        "acirc" => "â",
        "icirc" => "î",
        _ => whole,
    }
    .into()
}
fn unescape(text: &str) -> String {
    SIGNS.replace_all(text, sign).into_owned()
}
fn plain(v: &Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        // Some pages escape their marks as well.
        Value::String(s) if s.contains(['<', '&']) => {
            let text = unescape(s);
            SPACES
                .replace_all(&unescape(&TAGS.replace_all(&text, " ")), " ")
                .trim()
                .to_owned()
        }
        Value::String(s) => s.trim().to_owned(),
        _ => String::new(),
    }
}
fn directions(v: &Value) -> Vec<String> {
    match v {
        Value::String(_) => SENTENCE
            .split(&plain(v))
            .filter_map(Result::ok)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        Value::Array(list) => list.iter().flat_map(directions).collect(),
        Value::Object(o) => ["itemListElement", "text", "name"]
            .iter()
            .find_map(|k| o.get(*k))
            .map(directions)
            .unwrap_or_default(),
        _ => vec![],
    }
}
fn minutes(v: &Value) -> Option<u32> {
    let text = v.as_str()?;
    let found = LENGTH.captures(text).ok()??;
    let part = |i: usize| {
        found
            .get(i)
            .and_then(|m| m.as_str().parse::<u32>().ok())
            .unwrap_or(0)
    };
    Some(part(1).checked_mul(1440)? + part(2).checked_mul(60)? + part(3))
        .filter(|m| (1..=10_080).contains(m))
}
fn picture(v: &Value, source: &Url) -> Option<String> {
    match v {
        Value::Array(list) => picture(list.first()?, source),
        Value::Object(o) => picture(o.get("url")?, source),
        _ => page(
            source
                .join(&plain(v))
                .ok()
                .filter(|_| !plain(v).is_empty())?
                .as_str(),
        )
        .map(Into::into),
    }
}
/// Publishers have the recipe alone, in a list, or inside a description of the page.
fn recipes_in(v: &Value, out: &mut Vec<Value>) {
    if let Value::Object(o) = v {
        let is = |k: &Value| {
            k.as_str().is_some_and(|k| {
                k.rsplit('/')
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case("recipe"))
            })
        };
        if o.get("@type")
            .is_some_and(|k| is(k) || k.as_array().is_some_and(|l| l.iter().any(is)))
        {
            out.push(v.clone());
        }
    }
    match v {
        Value::Array(list) => list.iter().for_each(|x| recipes_in(x, out)),
        Value::Object(o) => o.values().for_each(|x| recipes_in(x, out)),
        _ => {}
    }
}
fn record(r: &Value, source: &Url) -> Option<Doc> {
    let short = |v: &Value, n: usize| plain(v).chars().take(n).collect::<String>();
    let first = |v: &Value| {
        v.as_array()
            .and_then(|l| l.first().cloned())
            .unwrap_or_else(|| v.clone())
    };
    let title = [&r["name"], &r["headline"]]
        .into_iter()
        .map(|v| short(v, 180))
        .find(|s| !s.is_empty())?;
    let needs = match [&r["recipeIngredient"], &r["ingredients"]]
        .into_iter()
        .find(|v| !v.is_null())?
    {
        Value::String(s) => s.lines().map(|l| plain(&l.into())).collect(),
        v => v.as_array()?.iter().map(plain).collect::<Vec<_>>(),
    };
    let needs: Vec<Value> = needs
        .iter()
        .filter(|l| !l.is_empty())
        .take(80)
        .map(|l| {
            let i = ingredient(l);
            json!({"raw": i.raw, "name": i.name, "quantity": i.quantity, "unit": i.unit})
        })
        .collect();
    let steps: Vec<String> = directions(&r["recipeInstructions"])
        .into_iter()
        .take(80)
        .collect();
    if needs.is_empty() || steps.is_empty() {
        return None;
    }
    let servings = short(&first(&r["recipeYield"]), 80);
    let made = json!({
        "category": guess_kind(&title), "title": title, "ingredient_count": needs.len(), "ingredients": needs, "instructions": steps,
        "servings": Some(servings).filter(|s| !s.is_empty()), "total_time_minutes": minutes(&r["totalTime"]).or_else(|| minutes(&r["cookTime"])),
        "image_url": picture(&r["image"], source), "source_url": source.as_str(), "notes": "", "customized": false,
    });
    made.as_object().cloned()
}
fn read_page(html: &str, source: &Url) -> Option<Doc> {
    DATA.captures_iter(html).flatten().find_map(|found| {
        let text = found.get(1)?.as_str().trim().trim_end_matches(';');
        let data: Value = serde_json::from_str(text).ok()?;
        let mut all = vec![];
        recipes_in(&data, &mut all);
        all.iter().find_map(|r| record(r, source))
    })
}
fn is_publisher(url: &Url) -> bool {
    url.host_str().is_some_and(|h| PUBLISHERS.contains(&h))
}
async fn fetch(client: &Client, url: &Url) -> Result<Option<Doc>, Error> {
    let html = if is_publisher(url) {
        let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
        client
            .site_text(&format!(
                "/api/fetch/{}{}{query}",
                url.host_str().unwrap_or_default(),
                url.path()
            ))
            .await?
    } else {
        client.page(url.as_str()).await?
    };
    Ok(read_page(&html, url))
}
/// The pages whose names fit best, in this language first.
fn ranked(all: &[Pages], query: &str, language: &str) -> Vec<Url> {
    let terms = terms(query);
    let mut hits: Vec<(f64, Url)> = all
        .iter()
        .flat_map(|g| {
            let own = if language.starts_with(&g.language) {
                6.
            } else {
                0.
            };
            let terms = &terms;
            g.paths.iter().filter_map(move |p| {
                Some((
                    own + score(p, terms)?,
                    page(&format!("{}{p}", g.origin)).filter(is_publisher)?,
                ))
            })
        })
        .collect();
    hits.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut seen = BTreeSet::new();
    hits.into_iter()
        .map(|h| h.1)
        .filter(|u| seen.insert(u.clone()))
        .take(ASKED)
        .collect()
}
#[component]
pub fn FromWeb(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut text = use_signal(String::new);
    let mut found = use_signal(Vec::<Doc>::new);
    let mut busy = use_signal(|| false);
    let mut said = use_signal(String::new);
    let mut look = use_signal(|| None::<dioxus::core::Task>);
    let mut search = move |()| {
        let asked = text().trim().to_owned();
        if asked.is_empty() {
            return;
        }
        if let Some(old) = look.take() {
            old.cancel();
        }
        found.write().clear();
        said.set(String::new());
        let is_link = asked.contains("://") || asked.starts_with("www.");
        if is_link && page(&asked).is_none() {
            return said.set(t("recipes.gecerli_bir_https_baglantisi_girin"));
        }
        look.set(Some(spawn(async move {
            busy.set(true);
            let client = account.client();
            let pages = match page(&asked) {
                Some(url) => Ok(vec![url]),
                None => match client.site_text("/recipe-index.json").await {
                    Ok(list) => serde_json::from_str::<Vec<Pages>>(&list)
                        .map(|all| ranked(&all, &asked, language::current()))
                        .map_err(Error::from),
                    Err(e) => Err(e),
                },
            };
            let mut failed = pages.is_err();
            let client = &client;
            let mut coming = stream::iter(pages.unwrap_or_default())
                .map(|url| async move { fetch(client, &url).await })
                .buffered(4);
            while let Some(one) = coming.next().await {
                match one {
                    Ok(Some(recipe)) => found.write().push(recipe),
                    Ok(None) => {}
                    Err(_) => failed = true,
                }
                if found.peek().len() == SHOWN {
                    break;
                }
            }
            if found.peek().is_empty() {
                said.set(t(if failed {
                    "recipes.web_aramasi_su_anda_kullanilamiyor_biraz"
                } else {
                    "recipes.okunup_dogrulanabilen_bir_tarif_bulunamadi"
                }));
            }
            busy.set(false);
        })));
    };
    let mut keep = move |r: Doc| {
        if let Some(id) = account.save_as("recipes", r, &Place::from(account.place("recipes"))) {
            screen.recipe.set(Some(id));
            onclose(());
        }
    };
    let text_of = |r: &Doc, key: &str| {
        r.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    rsx! {
        Sheet { title: t("recipes.web_de_tarif_ara"), class: "wide-sheet", onclose,
            div { class: "invite-row",
                Line { value: text(), hint: format!("{} / {}", t("recipes.ad"), t("recipes.tarif_baglantisi")), first: true, oninput: move |v| text.set(v), onenter: search }
                button { class: "btn primary", disabled: text().trim().is_empty(), onclick: move |_| search(()), {t("main.ara")} }
            }
            div { class: "found",
                for r in found() {
                    button { key: "{text_of(&r, \"source_url\")}", class: "found-row", onclick: { let r = r.clone(); move |_| keep(r.clone()) },
                        Icon { d: icon::BOOK }
                        span { class: "grow", b { {text_of(&r, "title")} } small { {page(&text_of(&r, "source_url")).and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()} } }
                        span { class: "muted",
                            if let Some(m) = r.get("total_time_minutes").and_then(Value::as_u64) { {with("recipes.time", m)} " · " }
                            {t("recipes.malzeme").replace("{{p4}}", &r["ingredient_count"].to_string()).replace("{{p5}}", "")}
                        }
                        Icon { d: icon::PLUS }
                    }
                }
            }
            if busy() { p { class: "hint", role: "status", {t("recipes.web_de_tarif_araniyor")} } }
            if !said().is_empty() { p { class: "hint", role: "alert", "{said}" } }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn all() -> Vec<Pages> {
        serde_json::from_value(json!([
            {"origin": "https://yemek.com", "language": "tr", "paths": ["/tarif/mercimek-corbasi/", "/tarif/ezogelin-corbasi/", "/tarif/s%C3%BCzme-mercimek-corbasi-nasil/"]},
            {"origin": "https://www.allrecipes.com", "language": "en", "paths": ["/recipe/1/mercimek-corbasi/"]},
            {"origin": "https://elsewhere.test", "language": "tr", "paths": ["/mercimek-corbasi"]}
        ])).unwrap()
    }
    #[test]
    fn pages() {
        let found = ranked(&all(), "Mercimek Çorbası tarifi", "tr");
        assert_eq!(
            found.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://yemek.com/tarif/mercimek-corbasi/",
                "https://yemek.com/tarif/s%C3%BCzme-mercimek-corbasi-nasil/",
                "https://www.allrecipes.com/recipe/1/mercimek-corbasi/"
            ]
        );
        assert!(ranked(&all(), "tarif", "tr").is_empty());
        for bad in [
            "http://a.com",
            "https://a@b.com",
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://evde.local/",
            "https://a.com:8080/",
            "çorba",
        ] {
            assert!(page(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn a_recipe() {
        let html = r##"<html><script type="application/ld+json">{bozuk</script>
            <script type="application/ld+json">{"@graph":[{"@type":"WebPage","mainEntity":{"@type":["Thing","Recipe"],"name":"Mercimek &Ccedil;orbası","image":["/a.jpg"],"totalTime":"PT1H5M","recipeYield":["4 kişilik","4"],
            "recipeIngredient":["1 su barda&#287;ı mercimek","","2 &frac12; <b>adet</b> havuç"],"recipeInstructions":[{"@type":"HowToSection","itemListElement":[{"@type":"HowToStep","text":"Yıkayın. Haşlayın."}]}]}}]};</script>"##;
        let r = read_page(html, &page("https://yemek.com/tarif/x/").unwrap()).unwrap();
        assert_eq!(
            (
                r["title"].as_str(),
                r["total_time_minutes"].as_u64(),
                r["servings"].as_str()
            ),
            (Some("Mercimek Çorbası"), Some(65), Some("4 kişilik"))
        );
        assert_eq!(r["instructions"], json!(["Yıkayın.", "Haşlayın."]));
        assert_eq!(r["ingredients"][0]["raw"], "1 su bardağı mercimek");
        assert_eq!(r["ingredients"][1]["raw"], "2 ½ adet havuç");
        assert_eq!(r["image_url"], "https://yemek.com/a.jpg");
        assert!(read_page("<p>yok</p>", &page("https://yemek.com/").unwrap()).is_none());
    }
}
