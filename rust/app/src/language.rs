//! The web client's texts. Changing the language redraws whatever shows one.
use dioxus::prelude::*;
use serde_json::{Map, Value};
use std::{cell::OnceCell, fs, path::PathBuf};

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
    let saved = fs::read_to_string(file())
        .ok()
        .and_then(|code| find(code.trim()));
    saved
        .or_else(|| system(&sys_locale::get_locale()?))
        .unwrap_or(0)
});

fn file() -> PathBuf {
    crate::data_dir().join("language")
}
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
    // Chosen again next time when it cannot be kept.
    let _ = fs::write(file(), code);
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

#[cfg(test)]
mod tests {
    use super::*;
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
            include_str!("main.rs"),
            include_str!("home.rs"),
            include_str!("sign_in.rs"),
            include_str!("session.rs"),
        ];
        let quoted = sources.iter().flat_map(|s| s.split('"').skip(1).step_by(2));
        let keys: Vec<_> = quoted
            .filter(|s| {
                [
                    "main.",
                    "notes.",
                    "common.",
                    "shortcuts.",
                    "ai.",
                    "admin.",
                    "sync.",
                    "home.",
                ]
                .iter()
                .any(|p| s.starts_with(p))
            })
            .filter(|s| !s.ends_with(".rs"))
            .collect();
        assert!(keys.len() > 20);
        for key in keys {
            assert!(text(0, key).is_some(), "{key}");
        }
    }
}
