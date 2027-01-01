//! Numbers, money and lengths of time, the way each language writes them (assets/amounts.mjs).
use crate::language::current;
use serde_json::Value;
use std::sync::LazyLock;

static RULES: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/amounts.json")).unwrap_or_default()
});

fn rules() -> &'static Value {
    &RULES[current()]
}
/// Which of a language's words a whole number takes.
fn kind(language: &str, n: i64) -> &'static str {
    let (ten, hundred) = (n % 10, n % 100);
    match language {
        "id" | "ja" | "zh-CN" => "other",
        "hi" | "bn" | "fr" | "pt" if n == 0 => "one",
        "ru" => match (ten, hundred) {
            (_, 11..=14) => "many",
            (1, _) => "one",
            (2..=4, _) => "few",
            _ => "many",
        },
        "ar" => match (n, hundred) {
            (0, _) => "zero",
            (1, _) => "one",
            (2, _) => "two",
            (_, 3..=10) => "few",
            (_, 11..) => "many",
            _ => "other",
        },
        _ if n == 1 => "one",
        _ => "other",
    }
}
/// With between `least` and `most` digits behind the comma.
pub fn number(n: f64, least: usize, most: usize) -> String {
    let rules = rules();
    // Half a cent goes up, as in the web client.
    let scale = 10f64.powi(most as i32);
    let text = format!(
        "{:.most$}",
        ((n.abs() * scale) * (1. + f64::EPSILON)).round() / scale
    );
    let (whole, cents) = text.split_once('.').unwrap_or((&text, ""));
    let mut cents = cents;
    while cents.len() > least && cents.ends_with('0') {
        cents = &cents[..cents.len() - 1];
    }
    let mut written = String::new();
    if whole.len() as u64 >= rules["least"].as_u64().unwrap_or(4) {
        let size = |i: usize| rules["sizes"][i].as_u64().unwrap_or(3) as usize;
        let (mut left, mut group) = (whole.len(), size(0));
        let mut parts = vec![];
        while left > 0 {
            let from = left.saturating_sub(group);
            parts.push(&whole[from..left]);
            (left, group) = (from, size(1));
        }
        parts.reverse();
        written = parts.join(rules["group"].as_str().unwrap_or_default());
    }
    if written.is_empty() {
        written = whole.into();
    }
    if !cents.is_empty() {
        written += rules["point"].as_str().unwrap_or(".");
        written += cents;
    }
    if n < 0. && text.chars().any(|c| ('1'..='9').contains(&c)) {
        format!("-{written}")
    } else {
        written
    }
}
fn fill(pattern: &Value, n: &str) -> String {
    pattern.as_str().unwrap_or("#").replacen('#', n, 1)
}
/// "₺1.234,50"
pub fn money(amount: f64, currency: &str) -> String {
    let (patterns, n) = (&rules()["money"], number(amount.abs(), 2, 2));
    let text = match &patterns[currency] {
        Value::Null => fill(&patterns["XXZ"], &n).replace("XXZ", currency),
        pattern => fill(pattern, &n),
    };
    if amount < 0. {
        format!("-{text}")
    } else {
        text
    }
}
/// "%50"
pub fn percent(n: i64) -> String {
    fill(&rules()["percent"], &n.to_string())
}
/// Thousands are written apart, as in French or Russian: "1 250,50".
pub fn groups_apart() -> bool {
    rules()["group"]
        .as_str()
        .is_some_and(|g| g.trim().is_empty())
}
/// "3 days", of a unit in assets/amounts.mjs ("day long").
pub fn length(n: i64, unit: &str) -> String {
    let words = &rules()["units"][unit];
    let pattern = words.get(kind(current(), n)).unwrap_or(&words["other"]);
    // Some languages have a word for two days that holds no number.
    fill(pattern, &number(n as f64, 0, 0))
}
/// "yesterday", "in 3 days"
pub fn days_away(n: i64) -> String {
    let rules = rules();
    if let Some(word) = usize::try_from(n + 2)
        .ok()
        .and_then(|i| rules["near"][i].as_str())
    {
        return word.into();
    }
    let words = &rules[if n < 0 { "past" } else { "ahead" }];
    fill(
        words
            .get(kind(current(), n.abs()))
            .unwrap_or(&words["other"]),
        &number(n.abs() as f64, 0, 0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use dioxus::{core::ScopeId, prelude::*};
    #[test]
    fn same_as_a_browser() {
        let examples: Value = serde_json::from_str(include_str!("../tests/amounts.json")).unwrap();
        VirtualDom::new(|| rsx! {}).in_scope(ScopeId::ROOT, || {
            for (language, _) in crate::language::all() {
                crate::language::speak(language);
                let of = |name: &str| examples[language][name].as_array().unwrap();
                for e in of("numbers") {
                    assert_eq!(number(e[0].as_f64().unwrap(), 0, 2), e[1], "{language} {e}");
                }
                for e in of("money") {
                    assert_eq!(
                        money(e[0].as_f64().unwrap(), e[1].as_str().unwrap()),
                        e[2],
                        "{language} {e}"
                    );
                }
                for e in of("units") {
                    assert_eq!(
                        length(e[0].as_i64().unwrap(), e[1].as_str().unwrap()),
                        e[2],
                        "{language} {e}"
                    );
                }
                for e in of("days") {
                    assert_eq!(days_away(e[0].as_i64().unwrap()), e[1], "{language} {e}");
                }
                for e in of("percent") {
                    assert_eq!(percent(e[0].as_i64().unwrap()), e[1], "{language} {e}");
                }
            }
        });
    }
}
