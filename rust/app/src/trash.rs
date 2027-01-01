//! The trash: what was deleted waits here for thirty days and can be put back or deleted for good (web/src/trash.ts).
use crate::{
    house::stock::{Search, finds},
    language::{self, t, with},
    plan::{dates::parse, items::words},
    session::Account,
    ui::{Ask, Empty, Icon, Sheet, icon},
};
use chrono::{Local, TimeDelta};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::Value;

const DAYS: i64 = 30;
const PARTS: [(&str, &str); 14] = [
    ("notes", "trash.notlar"),
    ("plans", "trash.planlama"),
    ("shopping", "trash.alisveris"),
    ("fridge", "trash.buzdolabi"),
    ("recipes", "trash.tarifler"),
    ("meals", "trash.yemek_plani"),
    ("expenses", "trash.harcamalar"),
    ("budgets", "trash.butceler"),
    ("habits", "trash.aliskanliklar"),
    ("counters", "trash.gun_sayaclari"),
    ("focus", "trash.odak"),
    ("templates", "trash.sablonlar"),
    ("docs", "trash.belgeler"),
    ("captures", "trash.hizli_kayitlar"),
];
/// Whole days until it is gone; None when that time has come.
fn left(entry: &Doc) -> Option<i64> {
    let until = parse(words(entry, "deleted_at"))? + TimeDelta::days(DAYS) - Local::now();
    (until > TimeDelta::zero()).then(|| (until.num_seconds() as f64 / 86_400.).ceil() as i64 - 1)
}
/// Deletes what has waited long enough.
pub fn clear_old(account: Account) {
    for e in account
        .client()
        .records("trash")
        .iter()
        .filter(|e| left(e).is_none())
    {
        account.remove("trash", words(e, "id"));
    }
}
/// A file's own contents may be gone: those are put back where files are.
fn can_return(entry: &Doc) -> bool {
    entry.get("document").is_some_and(Value::is_object)
        && (words(entry, "coll") != "docs" || entry["document"]["attachment"].is_null())
}
/// False when its space is gone and it came back as mine.
fn put_back(account: Account, entry: &Doc) -> bool {
    let (coll, mut doc) = (
        words(entry, "coll").to_owned(),
        entry["document"].as_object().cloned().unwrap_or_default(),
    );
    let was = entry
        .get("space")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let space = was.clone().filter(|s| {
        account
            .client()
            .spaces()
            .iter()
            .any(|x| x.id == *s && x.takes(&coll))
    });
    doc.insert("id".into(), words(entry, "record_id").into());
    doc.insert(
        "_space".into(),
        space.clone().map_or(Value::Null, Value::from),
    );
    // Saving it again also takes its copy out of the trash.
    account.put_in(&coll, doc, space.clone());
    space == was
}
#[component]
pub fn Trash(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let query = use_signal(String::new);
    // One of them, or all.
    let mut asked = use_signal(|| None::<Option<String>>);
    let mut all = account.records().records("trash");
    all.sort_by(|a, b| words(b, "deleted_at").cmp(words(a, "deleted_at")));
    let n = all.len();
    let shown: Vec<Doc> = all
        .iter()
        .filter(|e| finds(&query(), words(e, "title")))
        .cloned()
        .collect();
    let ids: Vec<String> = all.iter().map(|e| words(e, "id").to_owned()).collect();
    let answer = move |yes: bool| {
        if let (true, Some(which)) = (yes, asked()) {
            for id in ids
                .iter()
                .filter(|id| which.as_ref().is_none_or(|w| w == *id))
            {
                account.remove("trash", id);
            }
        }
        asked.set(None);
    };
    let of = |coll: &str| {
        shown
            .iter()
            .filter(|e| words(e, "coll") == coll)
            .cloned()
            .collect::<Vec<Doc>>()
    };
    let parts: Vec<_> = PARTS
        .iter()
        .map(|(coll, label)| (*coll, *label, of(coll)))
        .filter(|p| !p.2.is_empty())
        .collect();
    rsx! {
        Sheet { title: t("nav.cop_kutusu"), class: "wide-sheet", onclose,
            p { class: "hint", {with("trash.aciklama", DAYS)} }
            if n > 0 {
                div { class: "page-head", Search { value: query, hint: t("trash.copte_ara") } button { class: "btn danger", onclick: move |_| asked.set(Some(None)), Icon { d: icon::TRASH } {t("trash.bosalt")} } }
            }
            if shown.is_empty() { Empty { d: icon::TRASH, text: t(if n == 0 { "trash.bos" } else { "trash.eslesen_yok" }) } }
            for (coll, label, list) in parts { Part { key: "{coll}", label, list, ondelete: move |id| asked.set(Some(Some(id))) } }
            if let Some(which) = asked() {
                Ask { text: if which.is_none() { with("trash.bosaltilsin_mi", n) } else { t("trash.kalici_silinsin_mi") }, yes: t("trash.kalici_sil"), onanswer: answer }
            }
        }
    }
}
#[component]
fn Part(label: &'static str, list: Vec<Doc>, ondelete: EventHandler<String>) -> Element {
    let account = use_context::<Account>();
    rsx! {
        section { class: "trash-group",
                            h3 { class: "trash-group-head", span { {t(label)} } span { class: "trash-count", "{list.len()}" } }
                            ul { class: "trash-list",
                                for e in list {
                                    li { key: "{words(&e, \"id\")}", class: "trash-item",
                                        div { class: "trash-main",
                                            div { class: "trash-title", {Some(words(&e, "title")).filter(|t| !t.is_empty()).map_or_else(|| t("trash.basliksiz"), str::to_owned)} }
                                            div { class: "trash-meta",
                                                span { {with("trash.silinme", parse(words(&e, "deleted_at")).map(|d| format!("{} {}", language::short_day(d.date_naive()), language::time(d.time()))).unwrap_or_default())} }
                                                span { class: "trash-left", {match left(&e) { Some(d) if d > 0 => with("trash.gun_sonra_silinecek", d), _ => t("trash.bugun_silinecek") }} }
                                            }
                                        }
                                        div { class: "trash-actions",
                                            if can_return(&e) { button { class: "btn small", onclick: { let e = e.clone(); move |_| { let same = put_back(account, &e); account.say(if same { t("trash.geri_yuklendi") } else { with("trash.ozel_olarak_geri_yuklendi", 1) }) } }, Icon { d: icon::UNDO } span { {t("trash.geri_yukle")} } } }
                                            button { class: "icon-btn danger", aria_label: t("trash.kalici_sil"), title: t("trash.kalici_sil"), onclick: { let id = words(&e, "id").to_owned(); move |_| ondelete(id.clone()) }, Icon { d: icon::TRASH } }
                                        }
                                    }
                                }
                            }
                        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::dates::iso;
    use serde_json::json;
    #[test]
    fn time_left() {
        let gone = |hours: i64| {
            left(
                json!({"deleted_at": iso(Local::now() - TimeDelta::hours(hours))})
                    .as_object()
                    .unwrap(),
            )
        };
        assert_eq!(
            [gone(1), gone(24 * 29 + 1), gone(24 * 30 + 1)],
            [Some(29), Some(0), None]
        );
        assert!(!can_return(
            json!({"coll": "docs", "document": {"attachment": "a"}})
                .as_object()
                .unwrap()
        ));
    }
}
