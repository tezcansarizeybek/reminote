//! The web client's texts. Changing the language redraws whatever shows one.
use crate::platform;
use chrono::{Locale, NaiveDate, NaiveTime, Weekday};
use dioxus::prelude::*;
use serde_json::{Map, Value};
use std::cell::OnceCell;

macro_rules! catalogs {
    ($($code:literal $name:literal),*) => {
        /// Code, its own name and the texts.
        const ALL: &[(&str, &str, &str)] = &[$(($code, $name, include_str!(concat!("../../../web/src/locales/", $code, ".json")))),*];
    };
}
catalogs!(
    "tr" "Türkçe", "en" "English", "zh-CN" "简体中文", "hi" "हिन्दी", "es" "Español", "ar" "العربية", "fr" "Français", "bn" "বাংলা",
    "pt" "Português", "ru" "Русский", "id" "Bahasa Indonesia", "ur" "اردو", "de" "Deutsch", "ja" "日本語", "mr" "मराठी"
);
thread_local! {
    /// Parsed once each, and only the ones that are used.
    static TEXTS: [OnceCell<Map<String, Value>>; ALL.len()] = const { [const { OnceCell::new() }; ALL.len()] };
}
static LANGUAGE: GlobalSignal<usize> = Signal::global(|| {
    let saved = platform::kept("language").and_then(|code| find(code.trim()));
    saved
        .or_else(|| system(&sys_locale::get_locale()?))
        .unwrap_or(0)
});

fn find(code: &str) -> Option<usize> {
    ALL.iter().position(|l| l.0 == code)
}
/// "pt-BR" is Portuguese, and any Chinese is the one there is.
fn system(locale: &str) -> Option<usize> {
    let of = |code: &str| {
        code.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_lowercase()
    };
    ALL.iter().position(|l| of(l.0) == of(locale))
}
pub fn current() -> &'static str {
    ALL[LANGUAGE()].0
}
pub fn right_to_left() -> bool {
    matches!(current(), "ar" | "ur")
}
pub fn all() -> impl Iterator<Item = (&'static str, &'static str)> {
    ALL.iter().map(|l| (l.0, l.1))
}
pub fn select(code: &str) {
    let Some(i) = find(code) else { return };
    *LANGUAGE.write() = i;
    platform::keep("language", code);
}
/// For tests: nothing is kept on the computer.
#[cfg(test)]
pub fn speak(code: &str) {
    *LANGUAGE.write() = find(code).expect("a language");
}
fn text(language: usize, key: &str) -> Option<String> {
    TEXTS.with(|all| {
        let texts =
            all[language].get_or_init(|| serde_json::from_str(ALL[language].2).unwrap_or_default());
        texts.get(key)?.as_str().map(str::to_owned)
    })
}
pub fn t(key: &str) -> String {
    text(LANGUAGE(), key)
        .or_else(|| text(0, key))
        .unwrap_or_else(|| key.into())
}
/// A text with one value in it.
pub fn with(key: &str, value: impl ToString) -> String {
    t(key).replace("{{p0}}", &value.to_string())
}

/// For the few texts the web client keeps in these two languages only.
pub fn either(turkish: &str, english: &str) -> String {
    if current() == "tr" { turkish } else { english }.into()
}
pub fn with_two(key: &str, first: impl ToString, second: impl ToString) -> String {
    with(key, first).replace("{{p1}}", &second.to_string())
}

// Dates, the way each language writes them

fn names() -> Locale {
    match current() {
        "en" => Locale::en_US,
        "zh-CN" => Locale::zh_CN,
        "hi" => Locale::hi_IN,
        "es" => Locale::es_ES,
        "ar" => Locale::ar_EG,
        "fr" => Locale::fr_FR,
        "bn" => Locale::bn_BD,
        "pt" => Locale::pt_BR,
        "ru" => Locale::ru_RU,
        "id" => Locale::id_ID,
        "ur" => Locale::ur_PK,
        "de" => Locale::de_DE,
        "ja" => Locale::ja_JP,
        "mr" => Locale::mr_IN,
        _ => Locale::tr_TR,
    }
}
fn write(day: NaiveDate, english: &str, eastern: &str, others: &str) -> String {
    let pattern = match current() {
        "en" => english,
        "zh-CN" | "ja" => eastern,
        _ => others,
    };
    day.format_localized(pattern, names()).to_string()
}
/// 1 Oca
pub fn short_day(d: NaiveDate) -> String {
    write(d, "%b %-d", "%-m月%-d日", "%-d %b")
}
/// 1 Ocak 2027 Cuma
pub fn long_day(d: NaiveDate) -> String {
    let others = if current() == "tr" {
        "%-d %B %Y %A"
    } else {
        "%A, %-d %B %Y"
    };
    write(d, "%A, %B %-d, %Y", "%Y年%-m月%-d日 %A", others)
}
/// 1 Ocak 2027
pub fn plain_day(d: NaiveDate) -> String {
    write(d, "%b %-d, %Y", "%Y年%-m月%-d日", "%-d %b %Y")
}
pub fn month_name(d: NaiveDate) -> String {
    d.format_localized("%B", names()).to_string()
}
pub fn month(d: NaiveDate) -> String {
    write(d, "%B %Y", "%Y年%-m月", "%B %Y")
}
/// Cum
pub fn weekday(d: NaiveDate) -> String {
    d.format_localized("%a", names()).to_string()
}
pub fn time(at: NaiveTime) -> String {
    at.format(if current() == "en" {
        "%-I:%M %p"
    } else {
        "%H:%M"
    })
    .to_string()
}
pub fn week_start() -> Weekday {
    match current() {
        "en" | "hi" | "pt" | "id" | "ja" | "bn" | "ur" | "mr" => Weekday::Sun,
        "ar" => Weekday::Sat,
        _ => Weekday::Mon,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn texts() {
        assert_eq!(text(0, "main.sifre").as_deref(), Some("Şifre"));
        assert!(
            (0..ALL.len())
                .all(|l| text(l, "main.veriler_tasiniyor").is_some_and(|s| s.contains("{{p0}}")))
        );
        assert_eq!(
            (system("pt-BR"), system("zh_TW"), system("nl-NL")),
            (find("pt"), find("zh-CN"), None)
        );
    }
    /// A key that is not in the catalogue would show as itself.
    #[test]
    fn every_used_key_exists() {
        let sources = [
            include_str!("comments.rs"),
            include_str!("focus.rs"),
            include_str!("home.rs"),
            include_str!("notes.rs"),
            include_str!("tools.rs"),
            include_str!("trash.rs"),
            include_str!("house/recipes.rs"),
            include_str!("house/meals.rs"),
            include_str!("house/counters.rs"),
            include_str!("house/expenses.rs"),
            include_str!("house/food.rs"),
            include_str!("house/habits.rs"),
            include_str!("house/money.rs"),
            include_str!("house/recurring.rs"),
            include_str!("house/stock.rs"),
            include_str!("lib.rs"),
            include_str!("plan/agenda.rs"),
            include_str!("plan/board.rs"),
            include_str!("plan/boards.rs"),
            include_str!("plan/calendar.rs"),
            include_str!("plan/card.rs"),
            include_str!("plan/editor.rs"),
            include_str!("plan/items.rs"),
            include_str!("plan/occasion.rs"),
            include_str!("plan/tasks.rs"),
            include_str!("reminders.rs"),
            include_str!("session.rs"),
            include_str!("sign_in.rs"),
            include_str!("ui.rs"),
        ];
        let quoted = sources.iter().flat_map(|s| s.split('"').skip(1).step_by(2));
        // Every text belongs to a part that has some: "main.", "notes."
        let parts: HashSet<&str> = TEXTS
            .with(|_| ALL[0].2)
            .split("\n  \"")
            .skip(1)
            .filter_map(|l| l.split('.').next())
            .collect();
        let keys: Vec<_> = quoted
            .filter(|s| {
                s.split_once('.').is_some_and(|(part, name)| {
                    parts.contains(part)
                        && !name.is_empty()
                        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                })
            })
            .filter(|s| !s.ends_with(".rs"))
            .collect();
        assert!(keys.len() > 200);
        for key in keys {
            assert!(text(0, key).is_some(), "{key}");
        }
    }
}
