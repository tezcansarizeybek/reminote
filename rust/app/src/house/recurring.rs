//! Repeating payments: rent, bills, subscriptions, salary (web/src/recurring.ts).
use super::{
    expenses::{categories, cents, is_currency, signed, typed, warn},
    money::{
        EVERY, INCOME, SPENDING, day_of, due, every, following, guess_category, is_income, label,
        paused, payment_id, per_month, price, rules,
    },
    stock::space,
};
use crate::{
    amounts::money,
    language::{self, t, with},
    plan::{
        dates::{Repeat, iso, local, parse, today},
        editor::repeat_label,
        items::words,
    },
    platform,
    session::Account,
    ui::{Choice, DayField, Field, FormFoot, Icon, Shared, Sheet, Who, icon},
};
use chrono::{DateTime, Local, NaiveDate, NaiveTime, TimeDelta};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};

pub fn name(rule: &Doc) -> String {
    let note = words(rule, "note");
    if note.is_empty() {
        label(words(rule, "category"))
    } else {
        note.into()
    }
}
pub fn price_text(rule: &Doc) -> String {
    signed(
        price(rule),
        words(rule, "currency"),
        words(rule, "category"),
    )
}
pub fn next(rule: &Doc) -> Option<DateTime<Local>> {
    parse(words(rule, "next"))
}
/// Noon, so that the day stays the same in the time zones around.
pub fn noon(day: NaiveDate) -> DateTime<Local> {
    local(day.and_time(NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default()))
}
/// Turns a new expense into a rule whose first payment is the one just entered.
pub fn repeat_entry(
    account: Account,
    e: &Doc,
    every: Repeat,
    at: DateTime<Local>,
    to: Option<String>,
) {
    let first = noon(at.date_naive());
    let day = day_of(first);
    let rule = json!({
        "type": "recurring", "remind": 1, "paused": false, "price": e["amount"], "currency": e["currency"], "category": e["category"],
        "note": e["note"], "every": every.name(), "day": day, "next": iso(following(first, every, Some(day))),
    });
    account.put_in(
        "expenses",
        rule.as_object().cloned().unwrap_or_default(),
        to,
    );
}
/// The next few payments; nothing when none is close.
#[component]
pub fn Coming(docs: Vec<Doc>, onopen: EventHandler<Option<String>>) -> Element {
    let until = Local::now() + TimeDelta::days(31);
    let soon: Vec<Doc> = rules(&docs)
        .into_iter()
        .filter(|r| !paused(r) && next(r).is_some_and(|n| n < until))
        .take(4)
        .collect();
    rsx! {
        if !soon.is_empty() {
            div { class: "list upcoming",
                div { class: "list-title", span { {t("recurring.yaklasan")} } button { class: "btn small", onclick: move |_| onopen(None), {t("recurring.tumu")} } }
                for r in soon {
                    button { key: "{words(&r, \"id\")}", class: "item link", onclick: { let id = words(&r, "id").to_owned(); move |_| onopen(Some(id.clone())) },
                        div { class: "grow", div { class: "name", {name(&r)} } div { class: "sub", {next(&r).map(|n| language::plain_day(n.date_naive())).unwrap_or_default()} " · " {repeat_label(every(&r))} Shared { space: space(&r) } } }
                        b { class: if is_income(words(&r, "category")) { "plus" }, {price_text(&r)} }
                    }
                }
            }
        }
    }
}
/// Everything that repeats and what it comes to in a month; `first` is open from the beginning.
#[component]
pub fn Recurring(first: Option<String>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    // Nothing open, a new one, or one of them.
    let mut open = use_signal(|| first.clone().map(Some));
    let list = rules(&account.records().records("expenses"));
    let mut monthly: BTreeMap<String, f64> = BTreeMap::new();
    for r in list
        .iter()
        .filter(|r| !paused(r) && !is_income(words(r, "category")))
    {
        *monthly.entry(words(r, "currency").into()).or_default() += per_month(price(r), every(r));
    }
    let monthly: Vec<String> = monthly.iter().map(|(c, v)| money(*v, c)).collect();
    if let Some(id) = open() {
        let back = first.is_some();
        return rsx! { RuleEditor { id, onclose: move |_| if back { onclose(()) } else { open.set(None) } } };
    }
    rsx! {
        Sheet { title: t("recurring.tekrarlayanlar"), onclose,
            if list.is_empty() { p { class: "hint", {t("recurring.bos")} } }
            if !monthly.is_empty() { p { class: "hint", {with("recurring.aylik_ortalama", monthly.join(" + "))} } }
            div { class: "recurring-list",
                for r in list {
                    button { key: "{words(&r, \"id\")}", class: if paused(&r) { "recurring-row paused" } else { "recurring-row" }, onclick: { let id = words(&r, "id").to_owned(); move |_| open.set(Some(Some(id.clone()))) },
                        span { class: "grow", b { {name(&r)} }
                            small { {repeat_label(every(&r))} " · " {if paused(&r) { t("recurring.duraklatildi") } else { next(&r).map(|n| language::plain_day(n.date_naive())).unwrap_or_default() }} Shared { space: space(&r) } }
                        }
                        b { {price_text(&r)} }
                    }
                }
            }
            div { class: "row foot", span { class: "spacer" } button { class: "btn primary", onclick: move |_| open.set(Some(None)), Icon { d: icon::PLUS } {t("recurring.ekle")} } }
        }
    }
}
const REMIND_DAYS: [Option<i64>; 5] = [None, Some(0), Some(1), Some(3), Some(7)];
fn remind_label(days: Option<i64>) -> String {
    match days {
        None => t("tasks.hatirlatma_yok"),
        Some(0) => t("occasions.o_gun"),
        Some(d) => with("tasks.gun_once", d),
    }
}
#[component]
fn RuleEditor(id: Option<String>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let old = use_hook(|| {
        id.as_ref()
            .and_then(|id| account.client().record("expenses", id))
    });
    let (is_new, rule) = (old.is_none(), old.clone().unwrap_or_default());
    let word = |key: &str, otherwise: &str| {
        old.as_ref()
            .map_or_else(|| otherwise.to_owned(), |o| words(o, key).to_owned())
    };
    let amount = use_signal(|| old.as_ref().map(|o| typed(price(o))).unwrap_or_default());
    let currency = use_signal(|| word("currency", "TRY"));
    let note = use_signal(|| word("note", ""));
    let mut category = use_signal(|| word("category", "utilities"));
    let mut again = use_signal(|| every(&rule));
    let before = next(&rule).map(|n| n.date_naive());
    let mut day = use_signal(|| before.unwrap_or_else(today));
    let mut remind = use_signal(|| {
        if is_new {
            Some(1)
        } else {
            rule.get("remind").and_then(Value::as_i64)
        }
    });
    let mut stopped = use_signal(|| paused(&rule));
    let who = use_signal(|| {
        if is_new {
            account.place("expenses")
        } else {
            space(&rule)
        }
    });
    let bad = cents(&amount()).is_none() || !is_currency(currency().trim());
    let save = {
        let (id, rule) = (id.clone(), rule.clone());
        move |_| {
            let Some(sum) = cents(&amount()) else { return };
            let mut doc = id
                .as_ref()
                .and_then(|id| account.client().record("expenses", id))
                .unwrap_or_else(|| rule.clone());
            let note = note().trim().to_owned();
            let chosen = if is_new && category() == "other" && !note.is_empty() {
                guess_category(&note).to_owned()
            } else {
                category()
            };
            for (key, value) in [
                ("type", json!("recurring")),
                ("price", json!(sum)),
                ("currency", json!(currency().trim().to_uppercase())),
                ("note", json!(note)),
                ("category", json!(chosen)),
                ("every", json!(again().name())),
                ("remind", json!(remind())),
                ("paused", json!(stopped())),
            ] {
                doc.insert(key.into(), value);
            }
            if before != Some(day()) {
                // A payment more than a year ago was not meant.
                let first = noon(day().max(today() - TimeDelta::days(366)));
                doc.insert("next".into(), iso(first).into());
                doc.insert("day".into(), day_of(first).into());
            }
            account.put_in("expenses", doc, who());
            onclose(());
        }
    };
    let every_category: Vec<_> = SPENDING.iter().chain(&INCOME).copied().collect();
    rsx! {
        Sheet { title: t(if is_new { "recurring.ekle" } else { "recurring.duzenle" }), onclose,
            div { class: "fields wide",
                Field { label: t("expense-import.tutar"), value: amount, hint: "0,00", bad: !amount().is_empty() && cents(&amount()).is_none() }
                Field { label: t("expenses.para_birimi"), value: currency, bad: !is_currency(currency().trim()) }
            }
            Field { label: t("expense-import.aciklama"), value: note, hint: t("expenses.or_migros_kira") }
            div { class: "fields",
                Choice { label: t("expense-import.kategori"), value: category(), options: categories(&every_category, &category()), onchoose: move |c| category.set(c) }
                Choice { label: t("tasks.tekrar"), value: again().name(), options: EVERY.iter().map(|r| (r.name().to_owned(), repeat_label(*r))).collect::<Vec<_>>(), onchoose: move |r: String| again.set(Repeat::read(&r)) }
                DayField { label: t("recurring.siradaki_tarih"), value: day(), onchoose: move |d: Option<NaiveDate>| day.set(d.unwrap_or_else(today)) }
                Choice { label: t("tasks.hatirlatici"), value: json!(remind()).to_string(), options: REMIND_DAYS.iter().map(|d| (json!(d).to_string(), remind_label(*d))).collect::<Vec<_>>(), onchoose: move |d: String| remind.set(d.parse().ok()) }
                Who { coll: "expenses", value: who }
            }
            if !is_new { label { class: "check-row", input { r#type: "checkbox", checked: stopped(), oninput: move |_| stopped.toggle() } {t("recurring.duraklat")} } }
            p { class: "hint", {t("recurring.aciklama")} }
            FormFoot { bad, onsave: save, onclose, onremove: id.map(|id| EventHandler::new(move |()| account.remove("expenses", &id))) }
        }
    }
}
/// Adds the payments that have come, while the app is open.
#[component]
pub fn Payments() -> Element {
    let account = use_context::<Account>();
    use_future(move || async move {
        loop {
            platform::sleep(Duration::from_secs(5)).await;
            add_due(account).await;
            platform::sleep(Duration::from_secs(25)).await;
        }
    });
    rsx! {}
}
async fn add_due(account: Account) {
    let client = account.client();
    let waiting = || -> Vec<Doc> {
        let now = Local::now();
        rules(&client.records("expenses"))
            .into_iter()
            .filter(|r| !paused(r) && next(r).is_some_and(|n| n <= now))
            .collect()
    };
    // Only with everything from the server here: another device may have added, changed or deleted a payment.
    if !client.is_ready() || waiting().is_empty() || client.pull().await.is_err() {
        return;
    }
    let mut added: Vec<String> = vec![];
    for mut rule in waiting() {
        let to = space(&rule);
        if to.as_ref().is_some_and(|to| {
            !client
                .spaces()
                .iter()
                .any(|s| s.id == *to && s.takes("expenses"))
        }) {
            continue;
        }
        let (dates, after) = due(&rule, Local::now());
        let mut kept = true;
        for at in dates {
            let id = payment_id(&rule, &at);
            if client.record("expenses", &id).is_some()
                || client.record("trash", &format!("expenses-{id}")).is_some()
            {
                continue;
            }
            let payment = json!({
                "id": id, "amount": price(&rule), "currency": rule["currency"], "category": rule["category"], "note": words(&rule, "note"),
                "spent_at": at, "recurring": rule["id"],
            });
            let payment = payment.as_object().cloned().unwrap_or_default();
            if !account.put_in("expenses", payment.clone(), to.clone()) {
                kept = false;
                break;
            }
            added.push(name(&rule));
            warn(account, &payment);
        }
        // Last, so that a rule cut short here goes on from the same payment.
        if kept {
            rule.insert("next".into(), after.into());
            account.put("expenses", rule);
        }
    }
    added.dedup();
    if !added.is_empty() {
        let more = if added.len() > 3 { "…" } else { "" };
        account.say(with(
            "recurring.eklendi",
            added.iter().take(3).cloned().collect::<Vec<_>>().join(", ") + more,
        ));
    }
}
/// When to remind of a payment: at nine, that many days before.
pub fn remind_time(rule: &Doc) -> Option<DateTime<Local>> {
    let days = rule.get("remind")?.as_i64()?;
    Some(local(
        (next(rule)?.date_naive() - TimeDelta::days(days)).and_hms_opt(9, 0, 0)?,
    ))
}
