//! Amounts, periods, budgets and repeating payments (web/src/money.ts, period.ts, budget-math.ts, recurring.ts).
use crate::{
    language::t,
    plan::{
        dates::{Repeat, add_months, iso, next_occurrence, parse},
        items::words,
    },
};
use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};
use reminote_client::Doc;
use serde_json::Value;
use std::collections::BTreeMap;

pub const SPENDING: [(&str, &str); 13] = [
    ("groceries", "food.market"),
    ("dining", "food.yeme_icme"),
    ("transport", "food.ulasim"),
    ("housing", "food.konut"),
    ("utilities", "food.faturalar"),
    ("health", "food.saglik"),
    ("entertainment", "food.eglence"),
    ("shopping", "food.alisveris"),
    ("clothing", "food.giyim"),
    ("education", "food.egitim"),
    ("subscriptions", "food.abonelikler"),
    ("travel", "food.seyahat"),
    ("other", "food.diger"),
];
pub const INCOME: [(&str, &str); 7] = [
    ("salary", "food.maas"),
    ("freelance", "food.serbest_is"),
    ("investment", "food.yatirim"),
    ("rental", "food.kira_geliri"),
    ("gift", "food.hediye"),
    ("refund", "food.iade"),
    ("otherIncome", "food.diger_gelir"),
];
/// The overall budget's category; it counts every spending category.
pub const TOTAL: &str = "total";

pub fn is_income(category: &str) -> bool {
    INCOME.iter().any(|c| c.0 == category)
}
pub fn label(category: &str) -> String {
    if category == TOTAL {
        return t("budgets.toplam");
    }
    SPENDING
        .iter()
        .chain(&INCOME)
        .find(|c| c.0 == category)
        .map_or_else(|| category.into(), |c| t(c.1))
}
const WORDS: [(&str, &str); 12] = [
    (
        "groceries",
        "migros|bim|a101|şok|carrefour|market|manav|kasap|fırın",
    ),
    (
        "dining",
        "restoran|kafe|cafe|kahve|starbucks|yemeksepeti|getir yemek|lokanta|döner|pizza|burger",
    ),
    (
        "transport",
        "shell|opet|petrol|akaryakıt|benzin|motorin|otopark|taksi|uber|otobüs|metro|istanbulkart",
    ),
    (
        "utilities",
        "elektrik|doğalgaz|su faturası|internet|turkcell|vodafone|türk telekom|fatura",
    ),
    ("housing", "kira|aidat"),
    ("health", "eczane|hastane|doktor|ilaç|diş"),
    ("entertainment", "sinema|konser|tiyatro|oyun"),
    (
        "subscriptions",
        "netflix|spotify|youtube|abonelik|disney|icloud",
    ),
    ("clothing", "zara|lcw|koton|defacto|giyim|ayakkabı"),
    ("education", "kurs|kitap|okul|eğitim"),
    ("travel", "otel|uçak|thy|pegasus|tatil"),
    ("salary", "maaş"),
];
pub fn guess_category(note: &str) -> &'static str {
    let words = super::food::key(note);
    WORDS
        .iter()
        .find(|c| c.1.split('|').any(|w| words.contains(w)))
        .map_or("other", |c| c.0)
}
/// "1.250", "1.250,50", "1,250.50", "1 250,5" and "1234.5". A lone separator before exactly three digits groups
/// thousands.
pub fn read(text: &str) -> Option<f64> {
    let s: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if !s.starts_with(|c: char| c.is_ascii_digit())
        || !s
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    {
        return None;
    }
    let grouped = |s: &str| {
        let mut parts = s.split(['.', ',']);
        let first = parts.next().unwrap_or_default();
        (1..=3).contains(&first.len()) && s.contains(['.', ',']) && parts.all(|p| p.len() == 3)
    };
    let plain = |s: &str| s.replace(['.', ','], "");
    let number = match (s.rfind(','), s.rfind('.')) {
        (Some(comma), Some(dot)) => {
            let (whole, cents) = s.split_at(comma.max(dot));
            let decimal = &cents[..1];
            if whole.contains(decimal) || !grouped(whole) {
                return None;
            }
            format!("{}.{}", plain(whole), &cents[1..])
        }
        _ if grouped(&s) && !s.starts_with('0') => plain(&s),
        _ => s.replacen(',', ".", 1),
    };
    number.parse().ok()
}
// Periods: a month that begins on a day of one's own

/// That day of the month `months` on, or its last one when the month is shorter.
pub fn boundary(month: NaiveDate, day: u32, months: i32) -> NaiveDate {
    add_months(month, months, day)
}
/// The first of the month in which the period that holds `date` begins.
pub fn period(date: NaiveDate, day: u32) -> NaiveDate {
    add_months(
        date,
        if boundary(date, day, 0) <= date {
            0
        } else {
            -1
        },
        1,
    )
}

// Entries and budgets

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub amount: f64,
    pub currency: String,
    pub category: String,
    pub note: String,
    pub at: DateTime<Local>,
    pub space: Option<String>,
}
/// Amounts were once kept as text.
fn number(v: Option<&Value>) -> Option<f64> {
    v.and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()))
}
fn currency(d: &Doc) -> String {
    let c = words(d, "currency");
    if c.len() == 3 && c.chars().all(|c| c.is_ascii_alphabetic()) {
        c.to_uppercase()
    } else {
        "TRY".into()
    }
}
/// Records with a usable amount and date, the newest first.
pub fn entries(docs: &[Doc]) -> Vec<Entry> {
    let entry = |d: &Doc| {
        Some(Entry {
            id: words(d, "id").into(),
            amount: number(d.get("amount"))?,
            currency: currency(d),
            category: Some(words(d, "category"))
                .filter(|c| !c.is_empty())
                .unwrap_or("other")
                .into(),
            note: words(d, "note").into(),
            at: parse(words(d, "spent_at"))?,
            space: d.get("_space").and_then(Value::as_str).map(str::to_owned),
        })
    };
    let mut all: Vec<Entry> = docs.iter().filter_map(entry).collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.at));
    all
}
pub fn within(e: &Entry, start: NaiveDate, end: NaiveDate) -> bool {
    (start..end).contains(&e.at.date_naive())
}
/// The currency most entries use.
pub fn main_currency(entries: &[Entry]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for e in entries {
        *counts.entry(&e.currency).or_default() += 1;
    }
    counts
        .into_iter()
        .rev()
        .max_by_key(|c| c.1)
        .map_or_else(|| "TRY".into(), |c| c.0.into())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Fine,
    Near,
    Over,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub category: String,
    pub limit: f64,
    pub currency: String,
    pub spent: f64,
    pub level: Level,
}
impl Progress {
    pub fn percent(&self) -> i64 {
        (self.spent / self.limit * 100.).round() as i64
    }
}
/// One budget per category: the one in `space` wins, then the one edited last. Zero means there is none.
pub fn active_budgets<'a>(budgets: &'a [Doc], space: Option<&str>) -> BTreeMap<String, &'a Doc> {
    let rank = |b: &Doc| {
        (
            b.get("_space").and_then(Value::as_str) == space,
            words(b, "updated_at").to_owned(),
        )
    };
    let mut picked: BTreeMap<String, &Doc> = BTreeMap::new();
    for b in budgets.iter().filter(|b| {
        !words(b, "category").is_empty() && number(b.get("amount")).is_some_and(|a| a > 0.)
    }) {
        let now = picked.entry(words(b, "category").into()).or_insert(b);
        if rank(b) > rank(now) {
            *now = b;
        }
    }
    picked
}
/// Spent against each budget in a period: the overall one first, then the fullest.
pub fn budget_progress(
    budgets: &[Doc],
    space: Option<&str>,
    entries: &[Entry],
    start: NaiveDate,
    end: NaiveDate,
) -> Vec<Progress> {
    let row = |(category, b): (String, &Doc)| {
        let (limit, currency) = (number(b.get("amount")).unwrap_or_default(), currency(b));
        let counts = |e: &&Entry| {
            !is_income(&e.category)
                && e.currency == currency
                && within(e, start, end)
                && (category == TOTAL || e.category == category)
        };
        let spent =
            (entries.iter().filter(counts).map(|e| e.amount).sum::<f64>() * 100.).round() / 100.;
        let level = if spent / limit > 1. {
            Level::Over
        } else if spent / limit >= 0.8 {
            Level::Near
        } else {
            Level::Fine
        };
        Progress {
            category,
            limit,
            currency,
            spent,
            level,
        }
    };
    let mut rows: Vec<Progress> = active_budgets(budgets, space)
        .into_iter()
        .map(row)
        .collect();
    rows.sort_by(|a, b| {
        (b.category == TOTAL)
            .cmp(&(a.category == TOTAL))
            .then((b.spent / b.limit).total_cmp(&(a.spent / a.limit)))
    });
    rows
}

// Repeating payments: a rule sits among the expenses it makes, under names an expense does not use

pub const EVERY: [Repeat; 3] = [Repeat::Weekly, Repeat::Monthly, Repeat::Yearly];

pub fn every(d: &Doc) -> Repeat {
    Some(Repeat::read(words(d, "every")))
        .filter(|r| EVERY.contains(r))
        .unwrap_or(Repeat::Monthly)
}
pub fn price(d: &Doc) -> f64 {
    number(d.get("price")).unwrap_or_default()
}
/// Those that are not paused first, by when they are due.
pub fn rules(docs: &[Doc]) -> Vec<Doc> {
    let is_rule = |d: &&Doc| {
        words(d, "type") == "recurring"
            && number(d.get("price")).is_some()
            && parse(words(d, "next")).is_some()
    };
    let mut all: Vec<Doc> = docs.iter().filter(is_rule).cloned().collect();
    all.sort_by_key(|d| (paused(d), parse(words(d, "next"))));
    all
}
pub fn paused(d: &Doc) -> bool {
    d.get("paused") == Some(&Value::Bool(true))
}
/// The payment after this one; `day` keeps the 31st through shorter months.
pub fn following(at: DateTime<Local>, every: Repeat, day: Option<u32>) -> DateTime<Local> {
    next_occurrence(
        at,
        every,
        Local.timestamp_opt(0, 0).earliest().unwrap_or(at),
        day,
    )
    .unwrap_or(at)
}
/// The payments due by now, and the first one that is not. Longer gaps are caught up in several goes.
pub fn due(rule: &Doc, now: DateTime<Local>) -> (Vec<String>, String) {
    let (repeat, day) = (
        every(rule),
        rule.get("day")
            .and_then(Value::as_u64)
            .map(|d| d as u32)
            .filter(|d| *d > 0),
    );
    let mut dates = vec![];
    let mut next = parse(words(rule, "next")).unwrap_or(now);
    while next <= now && dates.len() < 60 {
        dates.push(iso(next));
        next = following(next, repeat, day);
    }
    (dates, iso(next))
}
/// What it comes to in an average month.
pub fn per_month(price: f64, every: Repeat) -> f64 {
    match every {
        Repeat::Weekly => price * 52. / 12.,
        Repeat::Yearly => price / 12.,
        _ => price,
    }
}
/// The day a payment was made, in the words of its record's id: two devices adding the same one make one record.
pub fn payment_id(rule: &Doc, at: &str) -> String {
    format!("{}-{}", words(rule, "id"), &at[..10])
}
/// The day of the month a new rule keeps to.
pub fn day_of(at: DateTime<Local>) -> u32 {
    at.date_naive().day()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn doc(v: Value) -> Doc {
        v.as_object().unwrap().clone()
    }
    #[test]
    fn same_as_the_web_client() {
        let cases: Value = serde_json::from_str(include_str!("../../tests/house.json")).unwrap();
        for c in cases["money"].as_array().unwrap() {
            assert_eq!(
                json!(read(c["text"].as_str().unwrap())),
                json!(c["read"].as_f64()),
                "{c}"
            );
        }
        for c in cases["spent"].as_array().unwrap() {
            assert_eq!(
                guess_category(c["text"].as_str().unwrap()),
                c["category"],
                "{c}"
            );
        }
        for c in cases["periods"].as_array().unwrap() {
            let (date, day) = (
                c["date"].as_str().unwrap().parse().unwrap(),
                c["day"].as_u64().unwrap() as u32,
            );
            let month = period(date, day);
            assert_eq!(
                json!([boundary(month, day, 0), boundary(month, day, 1)].map(|d| d.to_string())),
                c["bounds"],
                "{c}"
            );
        }
    }
    #[test]
    fn budgets() {
        let day = |d: u32| NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
        let spent = |amount: Value, category: &str, d: &str| {
            doc(
                json!({"id": d, "amount": amount, "category": category, "spent_at": format!("2027-01-{d}T12:00:00.000Z")}),
            )
        };
        let list = entries(&[
            spent(json!(90), "dining", "05"),
            spent(json!("15.5"), "dining", "06"),
            spent(json!(500), "salary", "07"),
            spent(json!(1), "dining", "31"),
            doc(json!({"amount": 5})),
        ]);
        assert_eq!(list.len(), 4);
        let limit = |category: &str, amount: i32, space: Value, at: &str| {
            doc(
                json!({"category": category, "amount": amount, "currency": "try", "_space": space, "updated_at": at}),
            )
        };
        let budgets = [
            limit("dining", 100, Value::Null, "1"),
            limit("dining", 5, json!("s"), "9"),
            limit(TOTAL, 130, Value::Null, "1"),
            limit("pet", 0, Value::Null, "1"),
        ];
        let rows = budget_progress(&budgets, None, &list, day(1), day(20));
        assert_eq!(
            rows.iter()
                .map(|r| (r.category.as_str(), r.spent, r.level, r.percent()))
                .collect::<Vec<_>>(),
            [
                (TOTAL, 105.5, Level::Near, 81),
                ("dining", 105.5, Level::Over, 106)
            ]
        );
    }
    #[test]
    fn payments() {
        let at = |s: &str| parse(s).unwrap();
        let rule = doc(
            json!({"id": "r", "type": "recurring", "price": 10, "every": "monthly", "day": 31, "next": "2027-01-31T09:00:00.000Z"}),
        );
        let (dates, next) = due(&rule, at("2027-04-01T00:00:00.000Z"));
        assert_eq!(
            dates
                .iter()
                .map(|d| payment_id(&rule, d))
                .collect::<Vec<_>>(),
            ["r-2027-01-31", "r-2027-02-28", "r-2027-03-31"]
        );
        assert!(next.starts_with("2027-04-30"));
        assert!(due(&rule, at("2027-01-01T00:00:00.000Z")).0.is_empty());
        assert_eq!(per_month(120., Repeat::Yearly), 10.);
    }
}
