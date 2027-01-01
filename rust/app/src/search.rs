//! Search through every kind of record. Everything is read on this device (web/src/search.ts).
use crate::{
    home::{Screen, Tab},
    house::{expenses, money, recipes, recurring},
    language::{self, t},
    notes::{tags, title_of},
    plan::{
        dates::parse,
        editor::Open,
        items::{is_special, is_todo, words},
    },
    session::Account,
    ui::{Icon, Line, Sheet, icon},
};
use dioxus::prelude::*;
use fancy_regex::Regex;
use reminote_client::{Client, Doc};
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Long documents are searched up to here.
const MOST: usize = 200_000;
const SHOWN: usize = 40;

/// One character in, one out, so that a place in the result is the same place in the text.
fn fold(text: &str) -> Vec<char> {
    text.nfc()
        .map(|c| {
            let mut plain = c
                .to_lowercase()
                .nfd()
                .filter(|c| !is_combining_mark(*c))
                .map(|c| if c == 'ı' { 'i' } else { c });
            match (plain.next(), plain.next()) {
                (Some(one), None) => one,
                _ => c,
            }
        })
        .collect()
}
/// What a reader sees of Markdown: no attachments, addresses or marks.
fn plain(md: &str) -> String {
    static PARTS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"&nbsp;|\u{a0}", " "),
            (r"!\[[^\]]*\]\([^)]*\)", " "),
            (r"\[([^\]]*)\]\([^)]*\)", "$1"),
            (
                r"(?m)^[ \t]*(?:[#>*+-]+|\d+\.)[ \t]+(?:\[[ xX]\][ \t]*)?",
                "",
            ),
            (r"[*_~`|]{1,3}", ""),
            (r"\s+", " "),
        ]
        .map(|(p, to)| (Regex::new(p).expect("a part"), to))
        .into()
    });
    PARTS
        .iter()
        .fold(md.to_owned(), |text, (part, to)| {
            part.replace_all(&text, *to).into_owned()
        })
        .trim()
        .nfc()
        .collect()
}
fn find(text: &[char], word: &[char]) -> Option<usize> {
    text.windows(word.len()).position(|w| w == word)
}
/// Every word has to be there. Higher is better: the whole phrase, then the start of words.
fn score(text: &[char], words: &[Vec<char>]) -> usize {
    let mut score = 0;
    for w in words {
        let Some(at) = find(text, w) else { return 0 };
        score += if at == 0 || !text[at - 1].is_alphanumeric() {
            3
        } else {
            1
        };
    }
    score
        + if words.len() > 1 && find(text, &words.join(&' ')).is_some() {
            3
        } else {
            0
        }
}
/// The text around the first word found.
fn excerpt(text: &[char], folded: &[char], words: &[Vec<char>]) -> String {
    let at = words
        .iter()
        .filter_map(|w| find(folded, w))
        .min()
        .unwrap_or(0);
    let mut from = at.saturating_sub(24);
    if from > 0 {
        // Not in the middle of a word.
        from = text[from..at]
            .iter()
            .position(|c| *c == ' ')
            .map_or(from, |i| from + i + 1);
    }
    let to = (from + 90).min(text.len());
    let part: String = text[from..to].iter().collect();
    format!(
        "{}{}{}",
        if from > 0 { "…" } else { "" },
        part.trim(),
        if to < text.len() { "…" } else { "" }
    )
}
#[derive(Clone, PartialEq)]
pub enum Goal {
    Editor(Open),
    Board(String),
    Recipe(String),
    File(String),
    Tab(Tab),
}
impl Goal {
    pub fn open(self, mut screen: Screen) {
        match self {
            Self::Editor(open) => screen.editor.set(Some(open)),
            Self::Board(id) => {
                screen.board.set(Some(id));
                screen.tab.set(Tab::Boards);
            }
            Self::Recipe(id) => {
                screen.recipe.set(Some(id));
                screen.tab.set(Tab::Recipes);
            }
            Self::File(id) => {
                screen.file.set(Some(id));
                screen.tab.set(Tab::Files);
            }
            Self::Tab(tab) => screen.tab.set(tab),
        }
    }
}
#[derive(Clone, PartialEq)]
struct Entry {
    key: String,
    icon: &'static str,
    group: String,
    title: String,
    detail: String,
    goal: Goal,
    at: String,
    text: Vec<char>,
    folded_title: Vec<char>,
    folded: Vec<char>,
}
fn day(iso: &str) -> String {
    parse(iso)
        .map(|d| language::short_day(d.date_naive()))
        .unwrap_or_default()
}
fn entries(client: &Client) -> Vec<Entry> {
    let mut out = vec![];
    let mut add = |coll: &str,
                   d: &Doc,
                   icon,
                   group: String,
                   title: String,
                   text: String,
                   detail: String,
                   goal| {
        let title = if title.trim().is_empty() {
            t("notes.basliksiz")
        } else {
            title.trim().to_owned()
        };
        let end = text.char_indices().nth(MOST).map_or(text.len(), |c| c.0);
        let text: Vec<char> = plain(&text[..end]).chars().collect();
        let folded = fold(&text.iter().collect::<String>());
        out.push(Entry {
            key: format!("{coll}:{}", words(d, "id")),
            icon,
            group,
            folded_title: fold(&title),
            title,
            detail,
            goal,
            at: words(d, "updated_at").into(),
            text,
            folded,
        });
    };
    let (notes, plans) = (client.records("notes"), client.records("plans"));
    let none = String::new;
    let note_goal = |n: &Doc| {
        let id = words(n, "id").to_owned();
        Goal::Editor(if is_todo(n) || is_special(n) {
            Open::Task(id)
        } else {
            Open::Note(id)
        })
    };
    for n in &notes {
        let (sign, group) = match (is_special(n), is_todo(n)) {
            (true, _) => (icon::GIFT, "folders.ozel_gunler"),
            (_, true) => (icon::TODO, "notes.gorev"),
            _ => (icon::NOTE, "notes.not"),
        };
        let text = [
            words(n, "content"),
            &tags(n).join(" "),
            words(n, "transcript"),
        ]
        .join("\n");
        add(
            "notes",
            n,
            sign,
            t(group),
            title_of(n),
            text,
            none(),
            note_goal(n),
        );
    }
    let board = |id: &str| {
        plans
            .iter()
            .find(|p| words(p, "id") == id)
            .map_or_else(|| t("planning.pano"), |b| words(b, "title").to_owned())
    };
    let plan_goal = |p: &Doc| match words(p, "type") {
        "card" => Goal::Editor(Open::Card(words(p, "id").into())),
        "board" => Goal::Board(words(p, "id").into()),
        _ => Goal::Board(words(p, "board_id").into()),
    };
    for p in &plans {
        let group = if words(p, "type") == "board" {
            t("planning.pano")
        } else {
            board(words(p, "board_id"))
        };
        let text = [words(p, "content"), words(p, "description")].join("\n");
        add(
            "plans",
            p,
            icon::KANBAN,
            group,
            words(p, "title").into(),
            text,
            none(),
            plan_goal(p),
        );
    }
    for c in client.records("comments") {
        let on = |list: &[Doc]| {
            list.iter()
                .find(|d| words(d, "id") == words(&c, "record_id"))
                .cloned()
        };
        let found = match words(&c, "on") {
            "notes" => on(&notes).map(|n| (title_of(&n), note_goal(&n))),
            _ => on(&plans).map(|p| (words(&p, "title").to_owned(), plan_goal(&p))),
        };
        if let Some((title, goal)) = found {
            add(
                "comments",
                &c,
                icon::COMMENT,
                t("comments.yorumlar"),
                title,
                words(&c, "text").into(),
                none(),
                goal,
            );
        }
    }
    for r in client.records("recipes") {
        let names: Vec<String> = recipes::ingredients(&r)
            .into_iter()
            .map(|i| i.name)
            .collect();
        add(
            "recipes",
            &r,
            icon::BOOK,
            t("home.tarifler"),
            words(&r, "title").into(),
            format!("{} {}", names.join(", "), words(&r, "notes")),
            none(),
            Goal::Recipe(words(&r, "id").into()),
        );
    }
    for s in client.records("shopping") {
        add(
            "shopping",
            &s,
            icon::CART,
            t("food.alisveris"),
            words(&s, "name").into(),
            none(),
            none(),
            Goal::Tab(Tab::Shopping),
        );
    }
    for f in client.records("fridge") {
        add(
            "fridge",
            &f,
            icon::FRIDGE,
            t("ai.buzdolabi"),
            words(&f, "name").into(),
            none(),
            day(words(&f, "expires_at")),
            Goal::Tab(Tab::Fridge),
        );
    }
    let spendings = client.records("expenses");
    for e in money::rules(&spendings) {
        add(
            "expenses",
            &e,
            icon::REPEAT,
            t("recurring.tekrarlayanlar"),
            recurring::name(&e),
            money::label(words(&e, "category")),
            recurring::price_text(&e),
            Goal::Tab(Tab::Expenses),
        );
    }
    for e in money::entries(&spendings) {
        let title = if e.note.is_empty() {
            money::label(&e.category)
        } else {
            e.note.clone()
        };
        let detail = format!(
            "{} · {}",
            expenses::signed(e.amount, &e.currency, &e.category),
            language::short_day(e.at.date_naive())
        );
        if let Some(d) = spendings.iter().find(|d| words(d, "id") == e.id) {
            add(
                "expenses",
                d,
                icon::WALLET,
                t("home.harcamalar"),
                title,
                money::label(&e.category),
                detail,
                Goal::Tab(Tab::Expenses),
            );
        }
    }
    for m in client.records("meals") {
        add(
            "meals",
            &m,
            icon::UTENSILS,
            t("nav.yemek_plani"),
            words(&m, "title").into(),
            words(&m, "note").into(),
            day(&format!("{}T12:00:00", words(&m, "date"))),
            Goal::Tab(Tab::Meals),
        );
    }
    for h in client.records("habits") {
        add(
            "habits",
            &h,
            icon::HABIT,
            t("nav.aliskanliklar"),
            words(&h, "name").into(),
            none(),
            none(),
            Goal::Tab(Tab::Habits),
        );
    }
    for c in client.records("counters") {
        add(
            "counters",
            &c,
            icon::HOURGLASS,
            t("nav.gun_sayaclari"),
            words(&c, "title").into(),
            none(),
            none(),
            Goal::Tab(Tab::Counters),
        );
    }
    for d in client
        .records("docs")
        .iter()
        .filter(|d| !words(d, "path").is_empty() && !words(d, "path").ends_with('/'))
    {
        add(
            "docs",
            d,
            icon::FILE,
            t("nav.dosyalar"),
            words(d, "path").into(),
            words(d, "content").into(),
            none(),
            Goal::File(words(d, "id").into()),
        );
    }
    out
}
/// The best ones, with the place in the text when the title does not hold the words.
fn search(all: &[Entry], query: &str) -> Vec<(Entry, String)> {
    let words: Vec<Vec<char>> = query.split_whitespace().map(fold).collect();
    if words.iter().map(Vec::len).sum::<usize>() < 2 {
        return vec![];
    }
    let mut found: Vec<(usize, bool, &Entry)> = all
        .iter()
        .filter_map(|e| {
            let title = score(&e.folded_title, &words);
            // Words may be spread over the title and the text.
            let both = || score(&[&e.folded_title[..], &[' '], &e.folded].concat(), &words);
            let score = if title > 0 {
                title + 20
            } else if e.folded.is_empty() {
                0
            } else {
                both()
            };
            (score > 0).then_some((score, title == 0, e))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.2.at.cmp(&a.2.at)));
    found.truncate(SHOWN);
    let show = |(_, in_text, e): (usize, bool, &Entry)| {
        let there = in_text && words.iter().any(|w| find(&e.folded, w).is_some());
        (
            e.clone(),
            if there {
                excerpt(&e.text, &e.folded, &words)
            } else {
                String::new()
            },
        )
    };
    found.into_iter().map(show).collect()
}
#[component]
pub fn Finder(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let screen = use_context::<Screen>();
    let mut query = use_signal(String::new);
    // Made when it opens, and used until it closes.
    let all = use_hook(|| CopyValue::new(entries(&account.client())));
    let found = use_memo(move || search(&all.read(), &query()));
    let go = move |goal: Goal| {
        goal.open(screen);
        onclose(());
    };
    rsx! {
        Sheet { title: t("main.ara"), class: "wide-sheet finder", onclose,
            div { class: "search", Line { value: query(), hint: t("main.ara"), first: true, oninput: move |v| query.set(v), onenter: move |()| if let Some((e, _)) = found().first() { go(e.goal.clone()) } } }
            if found().is_empty() && query().trim().chars().count() > 1 { p { class: "hint", role: "status", {t("notes.eslesen_not_yok")} } }
            div { class: "found",
                for (e, part) in found() {
                    button { key: "{e.key}", r#type: "button", class: "found-row", onclick: { let goal = e.goal.clone(); move |_| go(goal.clone()) },
                        Icon { d: e.icon }
                        span { class: "grow", b { "{e.title}" } if !part.is_empty() { small { "{part}" } } }
                        span { class: "muted", if !e.detail.is_empty() { "{e.detail} · " } "{e.group}" }
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn entry(title: &str, text: &str) -> Entry {
        let text: Vec<char> = plain(text).chars().collect();
        Entry {
            key: title.into(),
            icon: "",
            group: String::new(),
            title: title.into(),
            detail: String::new(),
            goal: Goal::Tab(Tab::Notes),
            at: String::new(),
            folded_title: fold(title),
            folded: fold(&text.iter().collect::<String>()),
            text,
        }
    }
    #[test]
    fn whatever_the_accents() {
        let all = [
            entry("Ispanaklı börek", "- [ ] 1 kg **ıspanak**\n![x](att:1)"),
            entry(
                "Alışveriş",
                "ISPANAK ve [peynir](https://a.test) al, sonra da fırına uğra, ekmek de bitmiş; akşama misafir var ve çay demlenecek.",
            ),
        ];
        let names = |q: &str| {
            search(&all, q)
                .into_iter()
                .map(|f| f.0.title)
                .collect::<Vec<_>>()
        };
        assert_eq!(names("ispanak"), ["Ispanaklı börek", "Alışveriş"]);
        assert_eq!(names("borek kg"), ["Ispanaklı börek"]);
        assert!(names("x").is_empty() && names("att").is_empty() && names("a.test").is_empty());
        assert_eq!(
            search(&all, "cay")[0].1,
            "…akşama misafir var ve çay demlenecek."
        );
        assert_eq!(plain("## Başlık\n1. bir\n> iki"), "Başlık bir iki");
    }
}
