//! Expenses: a period at a time, totals, budgets and spending by category (web/src/expenses.ts, budgets.ts).
use super::{documents::Import, recurring::noon, statement::Receipt};
use super::{
    money::{
        self, Entry, INCOME, Level, Progress, SPENDING, TOTAL, active_budgets, boundary,
        budget_progress, entries, guess_category, is_income, label, main_currency, period, within,
    },
    recurring::{Coming, Recurring, repeat_entry},
    stock::finds,
};
use crate::{
    amounts::{self, money},
    home::{Screen, use_add},
    language::{self, t, with, with_two},
    menu::{More, use_menu},
    plan::{
        dates::{Repeat, add, add_months, iso, local, today},
        editor::repeat_label,
        items::words,
    },
    platform,
    session::Account,
    ui::{Choice, DayField, Empty, Field, FormFoot, Icon, Shared, Sheet, Who, icon, read_time},
};
use chrono::{Local, NaiveDate, Timelike};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde_json::json;
use std::collections::BTreeMap;

fn period_name(account: Account) -> String {
    format!("period-{}", account.client().uid().unwrap_or_default())
}
/// The day on which a period begins; kept on this device, as the web client does.
pub fn period_day(account: Account) -> u32 {
    platform::kept(&period_name(account))
        .and_then(|d| d.trim().parse().ok())
        .filter(|d| (1..=31).contains(d))
        .unwrap_or(1)
}
/// New budgets go where new expenses go, when that space also shares budgets.
pub fn budget_space(account: Account) -> Option<String> {
    let client = account.client();
    let to = account.place("expenses");
    let both = to.as_ref().is_none_or(|to| {
        client
            .spaces()
            .iter()
            .any(|s| s.id == *to && s.takes("budgets"))
    });
    if both { to } else { account.place("budgets") }
}
/// What is on top of the expenses.
#[derive(Clone, PartialEq)]
enum Over {
    Entry(Option<String>, bool),
    Budgets,
    Recurring(Option<String>),
    Day,
    Import,
}
#[component]
pub fn Expenses() -> Element {
    let account = use_context::<Account>();
    let mut day = use_signal(|| period_day(account));
    let mut month = use_signal(|| period(today(), day()));
    let mut over = use_signal(|| None::<Over>);
    use_add(move || over.set(Some(Over::Entry(None, false))));
    let query = use_context::<Screen>().query;
    let client = account.records();
    let docs = client.records("expenses");
    let all = entries(&docs);
    let (start, end) = (boundary(month(), day(), 0), boundary(month(), day(), 1));
    let latest = month() >= period(today(), day());
    let rows: Vec<Entry> = all
        .iter()
        .filter(|e| {
            within(e, start, end) && finds(&query(), &format!("{} {}", e.note, label(&e.category)))
        })
        .cloned()
        .collect();
    let main = main_currency(&rows);
    let sum = |income: bool, currency: &str| {
        rows.iter()
            .filter(|e| is_income(&e.category) == income && e.currency == currency)
            .map(|e| e.amount)
            .sum::<f64>()
    };
    let (spent, earned) = (sum(false, &main), sum(true, &main));
    let mut others: Vec<&str> = rows
        .iter()
        .map(|e| e.currency.as_str())
        .filter(|c| *c != main)
        .collect();
    others.sort_unstable();
    others.dedup();
    let others: Vec<String> = others.iter().map(|c| money(sum(false, c), c)).collect();
    let mut categories: BTreeMap<&str, f64> = BTreeMap::new();
    for e in rows
        .iter()
        .filter(|e| !is_income(&e.category) && e.currency == main)
    {
        *categories.entry(&e.category).or_default() += e.amount;
    }
    let mut categories: Vec<_> = categories
        .into_iter()
        .map(|(c, v)| (c.to_owned(), v))
        .collect();
    categories.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut days: Vec<(NaiveDate, Vec<Entry>)> = vec![];
    for e in &rows {
        let day = e.at.date_naive();
        match days.last_mut() {
            Some((d, list)) if *d == day => list.push(e.clone()),
            _ => days.push((day, vec![e.clone()])),
        }
    }
    let progress = budget_progress(
        &client.records("budgets"),
        budget_space(account).as_deref(),
        &all,
        start,
        end,
    );
    let currency = main.clone();
    rsx! {
        div { class: "page-head",
            h2 { class: "module-heading", Icon { d: icon::WALLET } {t("home.harcamalar")} }
            button { class: "btn", onclick: move |_| over.set(Some(Over::Entry(None, true))), Icon { d: icon::COINS } {t("expenses.gelir_ekle")} }
            button { class: "btn", onclick: move |_| over.set(Some(Over::Budgets)), Icon { d: icon::CHART } {t("budgets.butceler")} }
            button { class: "btn", onclick: move |_| over.set(Some(Over::Recurring(None))), Icon { d: icon::REPEAT } {t("recurring.tekrarlayanlar")} }
            button { class: "btn", onclick: move |_| over.set(Some(Over::Import)), Icon { d: icon::UPLOAD } {t("expense-import.belge_aktar")} }
        }
        div { class: "period-panel",
            div { class: "period-nav", role: "group", aria_label: t("expenses.harcama_donemi"),
                button { class: "icon-btn", aria_label: t("expenses.onceki_donem"), onclick: move |_| month.set(add_months(month(), -1, 1)), "‹" }
                b { {language::span(start, add(end, -1))} }
                button { class: "icon-btn", aria_label: t("expenses.sonraki_donem"), disabled: latest, onclick: move |_| month.set(add_months(month(), 1, 1)), "›" }
            }
            button { class: "btn", onclick: move |_| over.set(Some(Over::Day)), {t("expenses.donem_gunu")} }
        }
        div { class: "stats money-stats",
            div { class: "stat lead", div { class: "k", {t("expenses.harcanan")} } div { class: "v", {money(spent, &main)} } if !others.is_empty() { div { class: "sub", "+ " {others.join(" · ")} } } }
            div { class: "stat", div { class: "k", {t("expenses.gelir_2")} } div { class: "v", {money(earned, &main)} } }
            div { class: "stat", div { class: "k", {t("expenses.net")} } div { class: if earned < spent { "v minus" } else { "v plus" }, {money(earned - spent, &main)} } }
        }
        section { class: "budget-panel", aria_label: t("budgets.butceler"),
            if progress.is_empty() {
                div { class: "budget-empty", span { {t("budgets.henuz_butce_yok")} } button { class: "btn", onclick: move |_| over.set(Some(Over::Budgets)), {t("budgets.butce_belirle")} } }
            } else {
                div { class: "list-title", span { {t("budgets.butce_durumu")} } button { class: "btn", onclick: move |_| over.set(Some(Over::Budgets)), {t("budgets.duzenle")} } }
                div { class: "budget-list", for row in progress { Budget { key: "{row.category}", row } } }
            }
        }
        Coming { docs: docs.clone(), onopen: move |id: Option<String>| over.set(Some(Over::Recurring(id))) }
        if !categories.is_empty() {
            div { class: "list",
                div { class: "list-title", {t("expenses.kategoriler")} }
                for (category, amount) in categories {
                    div { key: "{category}", class: "item flat",
                        div { class: "grow", div { class: "name", {label(&category)} } div { class: "bar", span { style: "width:{(amount / spent * 100.).max(2.):.1}%" } } }
                        b { {money(amount, &main)} } span { class: "pill", {amounts::percent((amount / spent * 100.).round() as i64)} }
                    }
                }
            }
        }
        if days.is_empty() { Empty { d: icon::WALLET, text: t("expenses.bu_donemde_kayit_yok") } }
        for (day, list) in days {
            div { key: "{day}", class: "list",
                div { class: "list-title", {language::long_day(day)} }
                for e in list { Row { key: "{e.id}", entry: e, onopen: move |id| over.set(Some(Over::Entry(Some(id), false))) } }
            }
        }
        match over() {
            None => rsx! {},
            Some(Over::Entry(id, income)) => rsx! { EntryEditor { id, income, onclose: move |_| over.set(None) } },
            Some(Over::Budgets) => rsx! { BudgetEditor { currency, onclose: move |_| over.set(None) } },
            Some(Over::Recurring(id)) => rsx! { Recurring { first: id, onclose: move |_| over.set(None) } },
            Some(Over::Import) => rsx! { Import { onclose: move |_| over.set(None) } },
            Some(Over::Day) => rsx! { DayEditor { day: day(), onclose: move |_| over.set(None), onchoose: move |d: u32| {
                day.set(d);
                platform::keep(&period_name(account), &d.to_string());
                month.set(period(today(), d));
            } } },
        }
    }
}
pub fn signed(amount: f64, currency: &str, category: &str) -> String {
    format!(
        "{}{}",
        if is_income(category) { "+" } else { "−" },
        money(amount, currency)
    )
}
#[component]
fn Row(entry: Entry, onopen: EventHandler<String>) -> Element {
    let name = if entry.note.is_empty() {
        label(&entry.category)
    } else {
        entry.note.clone()
    };
    let id = entry.id.clone();
    let edit = {
        let id = id.clone();
        use_callback(move |()| onopen(id.clone()))
    };
    let menu = use_menu("expenses", id.clone(), edit, None);
    rsx! {
        div { class: "item", oncontextmenu: menu,
            button { class: "link grow", onclick: move |_| edit(()), div { class: "name", "{name}" } div { class: "sub", {label(&entry.category)} Shared { space: entry.space.clone() } } }
            b { class: if is_income(&entry.category) { "plus" }, {signed(entry.amount, &entry.currency, &entry.category)} }
            More { coll: "expenses", id, onedit: edit }
        }
    }
}
/// Colour and words both say how far it is.
#[component]
pub fn Budget(row: Progress) -> Element {
    let (class, says) = match row.level {
        Level::Fine => ("ok", "budgets.yolunda"),
        Level::Near => ("warn", "budgets.sinira_yakin"),
        Level::Over => ("over", "budgets.asildi"),
    };
    let (percent, rest) = (row.percent(), row.limit - row.spent);
    let least = if row.spent > 0. { 2 } else { 0 };
    let total = if row.category == TOTAL {
        " is-total"
    } else {
        ""
    };
    rsx! {
        div { class: "budget-row is-{class}{total}",
            div { class: "budget-top", span { class: "budget-name", {label(&row.category)} } span { class: "budget-amount", b { {money(row.spent, &row.currency)} } " / " {money(row.limit, &row.currency)} } }
            div { class: "bar budget-bar", role: "progressbar", aria_label: label(&row.category), aria_valuenow: "{percent.min(100)}", span { style: "width:{percent.clamp(least, 100)}%" } }
            div { class: "budget-note",
                span { class: "budget-level", {with("budgets.yuzde", percent)} " · " {t(says)} }
                span { {if rest >= 0. { with("budgets.kaldi", money(rest, &row.currency)) } else { with("budgets.fazla", money(-rest, &row.currency)) }} }
            }
        }
    }
}
#[component]
fn DayEditor(day: u32, onchoose: EventHandler<u32>, onclose: EventHandler<()>) -> Element {
    let text = use_signal(|| day.to_string());
    let chosen = move || {
        text()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|d| (1..=31).contains(d))
    };
    rsx! {
        Sheet { title: t("expenses.harcama_donemi"), onclose,
            Field { label: t("expenses.her_ayin_baslangic_gunu"), value: text, bad: chosen().is_none() }
            p { class: "hint", {t("expenses.secilen_gun_yeni_doneme_sayilir_daha")} }
            FormFoot { bad: chosen().is_none(), onclose, onsave: move |_| if let Some(d) = chosen() { onchoose(d); onclose(()) } }
        }
    }
}
/// An amount that can be saved, in whole cents.
pub fn cents(text: &str) -> Option<f64> {
    money::read(text)
        .map(|a| (a * 100.).round() / 100.)
        .filter(|a| *a >= 0.01)
}
pub fn is_currency(text: &str) -> bool {
    text.len() == 3 && text.chars().all(|c| c.is_ascii_alphabetic())
}
/// A stored amount as it is typed.
pub fn typed(amount: f64) -> String {
    let text = ((amount * 100.).round() / 100.).to_string();
    // "1.250" would be read as 1250.
    if language::current() == "tr" {
        text.replace('.', ",")
    } else {
        text
    }
}
pub fn categories(list: &[(&str, &str)], now: &str) -> Vec<(String, String)> {
    let mut all: Vec<_> = list.iter().map(|c| (c.0.to_owned(), t(c.1))).collect();
    if !now.is_empty() && !all.iter().any(|c| c.0 == now) {
        all.push((now.into(), label(now)));
    }
    all
}
#[component]
pub fn EntryEditor(
    id: Option<String>,
    income: bool,
    /* What a receipt says. */ #[props(default)] bill: Receipt,
    onclose: EventHandler<()>,
) -> Element {
    let account = use_context::<Account>();
    let old = use_hook(|| {
        id.as_ref().and_then(|id| {
            entries(
                &account
                    .client()
                    .record("expenses", id)
                    .into_iter()
                    .collect::<Vec<_>>(),
            )
            .pop()
        })
    });
    let income = old.as_ref().map_or(income, |e| is_income(&e.category));
    let amount = use_signal(|| {
        old.as_ref()
            .map(|e| e.amount)
            .or(bill.amount)
            .map(typed)
            .unwrap_or_default()
    });
    let currency = use_signal(|| {
        old.as_ref().map_or_else(
            || {
                if bill.currency.is_empty() {
                    main_currency(&entries(&account.client().records("expenses")))
                } else {
                    bill.currency.clone()
                }
            },
            |e| e.currency.clone(),
        )
    });
    let note = use_signal(|| {
        old.as_ref()
            .map_or_else(|| bill.note.clone(), |e| e.note.clone())
    });
    let mut category = use_signal(|| {
        old.as_ref().map_or_else(
            || if income { "salary" } else { "other" }.to_owned(),
            |e| e.category.clone(),
        )
    });
    let at = use_hook(|| {
        let read = bill.day.map(noon);
        old.as_ref()
            .map(|e| e.at)
            .or(read)
            .unwrap_or_else(Local::now)
    });
    let mut day = use_signal(|| at.date_naive());
    let time = use_signal(|| at.format("%H:%M").to_string());
    let who = use_signal(|| {
        old.as_ref()
            .map_or_else(|| account.place("expenses"), |e| e.space.clone())
    });
    let mut every = use_signal(|| Repeat::None);
    let bad_time = read_time(&time()).is_none();
    let bad = cents(&amount()).is_none() || !is_currency(currency().trim()) || bad_time;
    let is_new = old.is_none();
    let save = {
        let id = id.clone();
        move |_| {
            let (Some(sum), Some(clock)) = (cents(&amount()), read_time(&time())) else {
                return;
            };
            let mut doc = id
                .as_ref()
                .and_then(|id| account.client().record("expenses", id))
                .unwrap_or_default();
            let note = note().trim().to_owned();
            let chosen = if is_new && category() == "other" && !note.is_empty() {
                guess_category(&note).to_owned()
            } else {
                category()
            };
            for (key, value) in [
                ("amount", json!(sum)),
                ("currency", json!(currency().trim().to_uppercase())),
                ("note", json!(note)),
                ("category", json!(chosen)),
            ] {
                doc.insert(key.into(), value);
            }
            let same =
                (at.date_naive(), at.hour(), at.minute()) == (day(), clock.hour(), clock.minute());
            let when = if same {
                at
            } else {
                local(day().and_time(clock))
            };
            if is_new || !same {
                doc.insert("spent_at".into(), iso(when).into());
            }
            if account.put_in("expenses", doc.clone(), who()) {
                warn(account, &doc);
                if every() != Repeat::None {
                    repeat_entry(account, &doc, every(), when, who());
                }
            }
            onclose(());
        }
    };
    let list = if income {
        categories(&INCOME, &category())
    } else {
        categories(&SPENDING, &category())
    };
    let title = if !is_new {
        "expenses.kaydi_duzenle"
    } else if income {
        "expenses.gelir_ekle"
    } else {
        "create.harcama_ekle"
    };
    let gone = id.clone();
    rsx! {
        Sheet { title: t(title), onclose,
            div { class: "fields wide",
                Field { label: t("expense-import.tutar"), value: amount, hint: "0,00", bad: !amount().is_empty() && cents(&amount()).is_none() }
                Field { label: t("expenses.para_birimi"), value: currency, bad: !is_currency(currency().trim()) }
            }
            Field { label: t("expense-import.aciklama"), value: note, hint: t("expenses.or_migros_kira") }
            div { class: "fields",
                Choice { label: t("expense-import.kategori"), value: category(), options: list, onchoose: move |c| category.set(c) }
                DayField { label: t("expenses.tarih"), value: day(), onchoose: move |d: Option<NaiveDate>| day.set(d.unwrap_or_else(today)) }
                Clock { label: t("habits.saat"), value: time }
                if is_new {
                    Choice { label: t("tasks.tekrar"), value: every().name(), onchoose: move |r: String| every.set(Repeat::read(&r)),
                        options: std::iter::once(Repeat::None).chain(money::EVERY).map(|r| (r.name().to_owned(), repeat_label(r))).collect::<Vec<_>>() }
                }
                Who { coll: "expenses", value: who }
            }
            FormFoot { bad, onsave: save, onclose, onremove: gone.map(|id| EventHandler::new(move |()| account.remove("expenses", &id))) }
        }
    }
}
/// A time of the day, typed.
#[component]
pub fn Clock(label: String, value: Signal<String>) -> Element {
    rsx! {
        label { class: if read_time(&value()).is_none() { "choice bad" } else { "choice" }, span { "{label}" }
            input { r#type: "text", class: "time", value: "{value}", oninput: move |e| value.set(e.value()) }
        }
    }
}
/// An amount for each category, one currency for all. An empty one takes the budget away.
#[component]
fn BudgetEditor(currency: String, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let to = use_hook(|| budget_space(account));
    let active = use_hook(|| {
        let budgets = account.client().records("budgets");
        active_budgets(&budgets, to.as_deref())
            .into_iter()
            .map(|(c, b)| (c, b.clone()))
            .collect::<BTreeMap<String, Doc>>()
    });
    let code = use_signal(|| {
        active
            .get(TOTAL)
            .or_else(|| active.values().next())
            .map(|b| words(b, "currency").to_owned())
            .filter(|c| is_currency(c))
            .unwrap_or(currency)
    });
    let limit = |d: &Doc| {
        d.get("amount")
            .and_then(|a| a.as_f64().or_else(|| a.as_str()?.parse().ok()))
            .unwrap_or_default()
    };
    let mut limits = use_signal(|| {
        active
            .iter()
            .map(|(c, b)| (c.clone(), typed(limit(b))))
            .collect::<BTreeMap<String, String>>()
    });
    let wrong = |text: &str| !text.trim().is_empty() && money::read(text).is_none();
    let bad = limits().values().any(|l| wrong(l)) || !is_currency(code().trim());
    let save = move |_| {
        for (category, text) in limits() {
            let amount = money::read(&text)
                .map(|a| (a * 100.).round() / 100.)
                .filter(|a| *a > 0.);
            let code = code().trim().to_uppercase();
            match (active.get(&category), amount) {
                (None, Some(amount)) => {
                    let fields = json!({"category": category, "amount": amount, "currency": code});
                    account.put_in(
                        "budgets",
                        fields.as_object().cloned().unwrap_or_default(),
                        to.clone(),
                    );
                }
                (Some(b), Some(amount)) if limit(b) != amount || words(b, "currency") != code => {
                    let mut b = b.clone();
                    b.insert("amount".into(), json!(amount));
                    b.insert("currency".into(), code.into());
                    account.put("budgets", b);
                }
                (Some(b), None) => account.remove("budgets", words(b, "id")),
                _ => {}
            }
        }
        onclose(());
    };
    rsx! {
        Sheet { title: t("budgets.butceler"), onclose,
            p { class: "hint", {t("budgets.aciklama")} }
            Field { label: t("expenses.para_birimi"), value: code, bad: !is_currency(code().trim()) }
            div { class: "budget-editor",
                for category in std::iter::once(TOTAL).chain(SPENDING.iter().map(|c| c.0)) {
                    label { key: "{category}", class: if category == TOTAL { "budget-input is-total" } else { "budget-input" }, span { {label(category)} }
                        input { r#type: "text", class: if wrong(limits().get(category).map_or("", |l| l)) { "bad" }, value: "{limits().get(category).cloned().unwrap_or_default()}", aria_label: label(category),
                            oninput: move |e| { limits.write().insert(category.into(), e.value()); } }
                    }
                }
            }
            if limits().values().any(|l| wrong(l)) { p { class: "error", role: "alert", {t("budgets.gecerli_tutar")} } }
            FormFoot { bad, onsave: save, onclose }
        }
    }
}
/// After an expense is saved: says so when its budget, or the overall one, has come close to its limit or over it
/// for the first time in this period.
pub fn warn(account: Account, expense: &Doc) {
    let day = period_day(account);
    let month = period(today(), day);
    let (start, end) = (boundary(month, day, 0), boundary(month, day, 1));
    let client = account.client();
    let Some(saved) = entries(std::slice::from_ref(expense))
        .pop()
        .filter(|e| !is_income(&e.category) && within(e, start, end))
    else {
        return;
    };
    let rows = budget_progress(
        &client.records("budgets"),
        budget_space(account).as_deref(),
        &entries(&client.records("expenses")),
        start,
        end,
    );
    let name = format!("budgets-{}", client.uid().unwrap_or_default());
    // Those of an earlier period are forgotten.
    let mut told: BTreeMap<String, Level> = platform::kept(&name)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (key, level) = l.split_once(' ')?;
            key.starts_with(&start.to_string()).then(|| {
                (
                    key.to_owned(),
                    if level == "over" {
                        Level::Over
                    } else {
                        Level::Near
                    },
                )
            })
        })
        .collect();
    let mut worst: Option<Progress> = None;
    for row in rows.into_iter().filter(|r| {
        r.level != Level::Fine
            && r.currency == saved.currency
            && (r.category == saved.category || r.category == TOTAL)
    }) {
        let key = format!(
            "{start}|{}|{}",
            row.category.replace(' ', "_"),
            row.currency
        );
        if told.get(&key).is_none_or(|before| *before < row.level) {
            told.insert(key, row.level);
            if worst.as_ref().is_none_or(|w| w.level < row.level) {
                worst = Some(row);
            }
        }
    }
    let lines: Vec<String> = told
        .iter()
        .map(|(k, l)| format!("{k} {}", if *l == Level::Over { "over" } else { "near" }))
        .collect();
    platform::keep(&name, &lines.join("\n"));
    if let Some(row) = worst {
        let name = label(&row.category);
        account.say(if row.level == Level::Over {
            with_two(
                "budgets.asildi_uyari",
                name,
                money(row.spent - row.limit, &row.currency),
            )
        } else {
            with_two("budgets.yaklasti_uyari", name, row.percent())
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn amounts_to_save() {
        assert_eq!(
            ["12,345", "0,001", "1.250", "x"].map(cents),
            [Some(12345.), None, Some(1250.), None]
        );
        assert!(is_currency("try") && !is_currency("TL") && !is_currency("₺₺₺"));
    }
}
