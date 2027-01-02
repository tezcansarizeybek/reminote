//! Products from a photo of the fridge: the model finds them, the user says which of them to keep
//! (web/src/fridge-scan.ts). Only where the web client's model runs; the photo does not leave the device.
use super::{
    detect::{Region, suggestions, twice},
    food::{UNITS, amount, guess_aisle, key, unit_label},
    stock::{quantity, space},
};
use crate::{
    amounts::percent,
    language::{self, t},
    plan::{
        dates::{iso, local},
        items::words,
    },
    platform::{self, Photo},
    session::Account,
    ui::{Check, Choice, DayField, Icon, Line, Sheet, Who, icon, read_number},
};
use chrono::{NaiveDate, NaiveTime};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::json;

#[derive(Clone, PartialEq)]
struct Row {
    on: bool,
    name: String,
    /// What the model called it, while the name still says so
    guess: Option<(String, &'static str)>,
    picture: Option<(Photo, Region)>,
    much: String,
    unit: String,
    day: Option<NaiveDate>,
    /// Kept beside what is there already; the record it was said about
    apart: Option<String>,
}
impl Row {
    fn new(name: String, category: Option<&'static str>, picture: Option<(Photo, Region)>) -> Self {
        Self {
            on: category.is_none(),
            guess: category.map(|c| (name.clone(), c)),
            name,
            picture,
            much: "1".into(),
            unit: "pcs".into(),
            day: None,
            apart: None,
        }
    }
    fn number(&self) -> Option<f64> {
        read_number(&self.much)
            .flatten()
            .filter(|n| *n > 0. && *n < 10_000.)
    }
}
#[derive(Clone, Copy, PartialEq)]
enum At {
    Photo,
    Looking,
    List,
}
const SIDE: f64 = 46.;
/// The part of the photo it was seen in, in a small square.
#[component]
fn Part(photo: Photo, region: Region) -> Element {
    let (w, h) = (photo.width, photo.height);
    let (rw, rh) = (
        (region.xmax - region.xmin) * w,
        (region.ymax - region.ymin) * h,
    );
    let s = SIDE / rw.max(rh).max(1.);
    let (x, y) = (
        (SIDE - rw * s) / 2. - region.xmin * w * s,
        (SIDE - rh * s) / 2. - region.ymin * h * s,
    );
    rsx! { div { class: "scan-part", img { src: "{photo.address}", alt: "", style: "width:{w * s:.1}px;height:{h * s:.1}px;left:{x:.1}px;top:{y:.1}px" } } }
}
#[component]
pub fn Scan(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut at = use_signal(|| At::Photo);
    let mut photo = use_signal(|| None::<Photo>);
    let mut rows = use_signal(Vec::<Row>::new);
    let mut said = use_signal(String::new);
    let mut listed = use_signal(|| false);
    let who = use_signal(|| account.place("fridge"));
    use_drop(platform::stop_finding);
    let choose = move |camera: bool| async move {
        said.set(String::new());
        match platform::take_photo(camera).await {
            Ok(Some(p)) => photo.set(Some(p)),
            Ok(None) => {}
            Err(()) => said.set(t("attachments.gorsel_acilamadi_jpeg_png_veya_webp")),
        }
    };
    let scan = move |_| async move {
        let Some(shot) = photo() else { return };
        at.set(At::Looking);
        said.set(t("scan.loading"));
        let tell = move |share: i32| {
            said.set(if share < 0 {
                t("scan.running")
            } else {
                format!("{} {}", t("scan.loading"), percent(share.into()))
            })
        };
        let Ok(seen) = platform::find_products(&shot, tell).await else {
            at.set(At::Photo);
            return said.set(t("scan.failed"));
        };
        let before: Vec<String> = rows.peek().iter().map(|r| r.name.clone()).collect();
        let found = suggestions(&seen, language::current() == "tr", &before);
        said.set(t(if !found.is_empty() {
            "scan.review"
        } else if before.is_empty() {
            "scan.empty"
        } else {
            "scan.noNew"
        }));
        let found = found
            .into_iter()
            .map(|f| Row::new(f.name, Some(f.category), Some((shot.clone(), f.region))));
        rows.write().extend(found);
        photo.set(None);
        listed.set(true);
        at.set(At::List);
    };
    let stock: Vec<Doc> = account
        .records()
        .records("fridge")
        .into_iter()
        .filter(|d| space(d) == who())
        .collect();
    let names: Vec<(String, bool)> = rows.read().iter().map(|r| (r.name.clone(), r.on)).collect();
    let doubles = twice(&names);
    // What is there already under that name, and what tells it from another time
    let same = |name: &str| -> (Vec<String>, String) {
        let (wanted, mut much, mut which) = (key(name), vec![], String::new());
        for d in stock
            .iter()
            .filter(|d| !wanted.is_empty() && key(words(d, "name")) == wanted)
        {
            much.push(amount(quantity(d), words(d, "unit")));
            which += words(d, "id");
        }
        (much, which)
    };
    let there: Vec<(Vec<String>, String)> = names.iter().map(|n| same(&n.0)).collect();
    let chosen = names.iter().filter(|n| n.1).count();
    let fine = rows
        .read()
        .iter()
        .zip(&doubles)
        .zip(&there)
        .all(|((r, double), (_, which))| {
            !r.on
                || (!key(&r.name).is_empty()
                    && r.number().is_some()
                    && !double
                    && (which.is_empty() || r.apart.as_ref() == Some(which)))
        });
    let save = move |_| {
        for r in rows.peek().iter().filter(|r| r.on) {
            let category = match &r.guess {
                Some((name, category)) if *name == r.name => category,
                _ => guess_aisle(&r.name),
            };
            // Good until the end of that day.
            let end = NaiveTime::from_hms_opt(23, 59, 0).unwrap_or_default();
            let until = r.day.map(|d| iso(local(d.and_time(end))));
            let item = json!({"name": r.name.trim(), "quantity": r.number(), "unit": r.unit, "category": category, "expires_at": until});
            account.put_in(
                "fridge",
                item.as_object().cloned().unwrap_or_default(),
                who(),
            );
        }
        onclose(());
    };
    let units: Vec<(String, String)> = UNITS
        .iter()
        .map(|u| ((*u).to_owned(), unit_label(u)))
        .collect();
    let mut leave = move |()| {
        // Back to the list that is there already
        if listed() && at() != At::List {
            platform::stop_finding();
            photo.set(None);
            said.set(t("scan.review"));
            at.set(At::List);
        } else {
            onclose(())
        }
    };
    rsx! {
        Sheet { title: t("scan.title"), class: "scan-dialog", onclose: leave,
            if at() == At::List {
                if !said().is_empty() { p { class: "scan-status", role: "status", "{said}" } }
                Who { coll: "fridge", value: who }
                div { class: "scan-actions",
                    button { class: "btn small", r#type: "button", onclick: move |_| { said.set(String::new()); at.set(At::Photo) }, Icon { d: icon::CAMERA } {t("scan.more")} }
                    button { class: "btn small", r#type: "button", onclick: move |_| rows.write().push(Row::new(String::new(), None, None)), Icon { d: icon::PLUS } {t("fridge.urun")} }
                }
                for (i, r) in rows().into_iter().enumerate() {
                    div { key: "{i}", class: "scan-row",
                        input { r#type: "checkbox", checked: r.on, aria_label: format!("{} {}", t("bulk.sec"), r.name), oninput: move |e| rows.write()[i].on = e.checked() }
                        if let Some((photo, region)) = r.picture.clone() { Part { photo, region } }
                        div { class: if r.picture.is_some() { "scan-name beside" } else { "scan-name" },
                            Line { value: r.name.clone(), hint: t("fridge.urun"), first: r.guess.is_none(), oninput: move |v: String| { let mut all = rows.write(); all[i].name = v.chars().take(100).collect(); all[i].on = true } }
                            if doubles[i] { small { {t("scan.duplicate")} } } else if !there[i].0.is_empty() { small { {t("scan.exists")} " · " {there[i].0.join(", ")} } }
                        }
                        if r.on {
                            div { class: "scan-details",
                                if !there[i].0.is_empty() && !doubles[i] {
                                    Check { label: t("scan.separate"), on: r.apart.as_ref() == Some(&there[i].1), onchange: { let which = there[i].1.clone(); move |on: bool| rows.write()[i].apart = on.then(|| which.clone()) } }
                                }
                                label { class: if r.number().is_none() { "field bad" } else { "field" }, {t("fridge.miktar")} input { r#type: "text", inputmode: "decimal", value: "{r.much}", oninput: move |e| rows.write()[i].much = e.value() } }
                                Choice { label: t("fridge.birim"), value: r.unit.clone(), options: units.clone(), onchoose: move |u| rows.write()[i].unit = u }
                                DayField { label: t("fridge.son_kullanma"), value: r.day, onchoose: move |d| rows.write()[i].day = d }
                            }
                        }
                    }
                }
                div { class: "row foot", span { class: "spacer" }
                    button { class: "btn", r#type: "button", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                    button { class: "btn primary", r#type: "button", disabled: chosen == 0 || !fine, onclick: save, {t("ai.kaydet")} " ({chosen})" }
                }
            } else {
                div { class: "scan-source",
                    p { class: "hint", {t("scan.privacy")} }
                    if at() == At::Photo {
                        div { class: "scan-pick",
                            if platform::HAS_CAMERA_APP() { button { class: "btn", r#type: "button", onclick: move |_| choose(true), Icon { d: icon::CAMERA } {t("scan.take")} } }
                            button { class: "btn", r#type: "button", onclick: move |_| choose(false), Icon { d: icon::IMAGE } {t("scan.choose")} }
                        }
                    }
                    if let Some(p) = photo() { img { class: "scan-photo", src: "{p.address}", alt: "" } }
                }
                if !said().is_empty() { p { class: "scan-status", role: "status", "{said}" } }
                div { class: "row foot", span { class: "spacer" }
                    button { class: "btn", r#type: "button", onclick: move |_| leave(()), {t(if listed() { "scan.back" } else { "ai.vazgec" })} }
                    button { class: "btn primary", r#type: "button", disabled: at() == At::Looking || photo().is_none(), onclick: scan, {t("scan.start")} }
                }
            }
        }
    }
}
