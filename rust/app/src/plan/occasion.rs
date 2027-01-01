//! Adding a birthday, an anniversary or another day of every year (web/src/occasions.ts).
use super::{dates::today, editor::new_task, items::place_occasion};
use crate::{
    language::{t, with},
    session::Account,
    ui::{Choice, DayField, Field, FormFoot, Sheet},
};
use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;
use serde_json::json;

const KINDS: [(&str, &str, &str); 3] = [
    ("birthday", "🎂", "occasions.dogum_gunu"),
    ("anniversary", "💍", "occasions.yil_donumu"),
    ("other", "⭐", "occasions.diger"),
];
const REMINDS: [(i64, &str); 3] = [
    (0, "occasions.o_gun"),
    (1440, "occasions.bir_gun_once"),
    (10080, "occasions.bir_hafta_once"),
];
#[component]
pub fn OccasionEditor(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut kind = use_signal(|| "birthday".to_owned());
    let name = use_signal(String::new);
    let mut day = use_signal(|| None::<NaiveDate>);
    let mut no_year = use_signal(|| false);
    let mut remind = use_signal(|| 1440);
    let save = move |_| {
        let Some(day) = day() else { return };
        let name = name().trim().to_owned();
        let mut note = new_task("");
        let tag = t(if kind() == "birthday" {
            "occasions.etiket_dogum_gunu"
        } else {
            "occasions.etiket_ozel_gun"
        });
        let year = (!no_year()).then_some(day.year());
        for (key, value) in [
            ("repeat", json!("yearly")),
            ("remind", json!(remind())),
            ("tags", json!([tag])),
            (
                "occasion",
                json!({"type": kind(), "name": name, "month": day.month(), "day": day.day(), "year": year}),
            ),
        ] {
            note.insert(key.into(), value);
        }
        if place_occasion(&mut note, today()).is_some() && account.put("notes", note) {
            account.say(with("occasions.eklendi", name));
        }
        onclose(());
    };
    rsx! {
        Sheet { title: t("occasions.ozel_gun_ekle"), onclose,
            div { class: "fields",
                Choice { label: t("occasions.ne"), value: kind(), options: KINDS.iter().map(|k| (k.0.to_owned(), format!("{} {}", k.1, t(k.2)))).collect::<Vec<_>>(), onchoose: move |k| kind.set(k) }
                DayField { label: t("occasions.tarih"), value: day(), onchoose: move |d| day.set(d) }
                Choice { label: t("tasks.hatirlatici"), value: remind().to_string(), options: REMINDS.iter().map(|r| (r.0.to_string(), t(r.1))).collect::<Vec<_>>(), onchoose: move |r: String| remind.set(r.parse().unwrap_or(1440)) }
            }
            Field { label: t("occasions.kimin_ne"), value: name, hint: t("occasions.ornek_annem") }
            label { class: "check-row", input { r#type: "checkbox", checked: no_year(), oninput: move |_| no_year.toggle() } {t("occasions.yili_bilmiyorum")} }
            FormFoot { bad: day().is_none() || name().trim().is_empty(), onsave: save, onclose }
        }
    }
}
