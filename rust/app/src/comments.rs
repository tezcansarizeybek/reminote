//! Comments under a shared note or card, and those that mention me (web/src/comments.ts, comment-text.ts).
use crate::{
    language::{self, t, with},
    plan::{
        card::People,
        dates::parse,
        editor::Open,
        items::{is_todo, words},
    },
    platform,
    session::Account,
    ui::{Ask, Empty, Icon, Sheet, icon},
};
use dioxus::prelude::*;
use reminote_client::{Doc, now, sync::Role};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

const LONGEST: usize = 4000;
/// Which mentions this account has seen, on any device: a private record among the comments.
const SEEN: &str = "read";
type Person = (String, String);

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Text(String),
    Link(String),
    Mention(String, String),
}
/// What to type after "@" for each person: what stands before the "@" of their address, or all of it when two share
/// that.
fn handles(people: &[Person]) -> Vec<(String, String)> {
    let local = |p: &Person| p.1.split('@').next().unwrap_or_default().to_owned();
    let same = |p: &Person| {
        people
            .iter()
            .filter(|o| local(o).to_lowercase() == local(p).to_lowercase())
            .count()
    };
    people
        .iter()
        .filter(|p| !p.1.is_empty())
        .map(|p| {
            (
                p.0.clone(),
                if same(p) > 1 { p.1.clone() } else { local(p) },
            )
        })
        .collect()
}
/// How much of the text is this name, in any case; None when it goes on differently.
fn starts_with(text: &str, name: &str) -> Option<usize> {
    let mut rest = text.char_indices();
    for wanted in name.chars() {
        let (_, c) = rest.next()?;
        if !c.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
    }
    Some(rest.next().map_or(text.len(), |(i, _)| i))
}
/// The text cut into plain parts, links and mentions of `people`.
fn parts(text: &str, people: &[Person]) -> Vec<Part> {
    let mut names = handles(people);
    // Longest first: "@ali.can" is not "@ali" and ".can".
    names.sort_by_key(|n| std::cmp::Reverse(n.1.chars().count()));
    let in_word = |c: char| c.is_alphabetic() || c.is_numeric() || "_+@-".contains(c);
    // A suffix may follow an apostrophe ("@bora'ya").
    let ends = |rest: &str| {
        let mut next = rest.chars();
        match next.next() {
            Some('.') => !next
                .next()
                .is_some_and(|c| c.is_alphabetic() || c.is_numeric()),
            Some(c) => !in_word(c),
            None => true,
        }
    };
    let (mut out, mut from, mut i) = (vec![], 0, 0);
    while i < text.len() {
        let (rest, before) = (&text[i..], text[..i].chars().next_back());
        let scheme = ["https://", "http://"]
            .iter()
            .find_map(|s| starts_with(rest, s));
        let link = scheme.and_then(|s| {
            let end = rest[s..]
                .find(|c: char| c.is_whitespace() || "<>\"".contains(c))
                .map_or(rest.len(), |e| s + e);
            // The full stop or bracket after an address is not part of it.
            (end > s).then(|| rest[..end].trim_end_matches(|c| ".,;:!?)]}'’”".contains(c)))
        });
        let found = match link {
            Some(link) => Some(Part::Link(link.into())),
            None if rest.starts_with('@') && before.is_none_or(|c| !in_word(c) && c != '.') => {
                names.iter().find_map(|(uid, name)| {
                    let end = 1 + starts_with(&rest[1..], name)?;
                    ends(&rest[end..]).then(|| Part::Mention(rest[..end].into(), uid.clone()))
                })
            }
            None => None,
        };
        let Some(part) = found else {
            i += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        if i > from {
            out.push(Part::Text(text[from..i].into()));
        }
        i += match &part {
            Part::Text(s) | Part::Link(s) | Part::Mention(s, _) => s.len(),
        };
        from = i;
        out.push(part);
    }
    if from < text.len() {
        out.push(Part::Text(text[from..].into()));
    }
    out
}
/// The people a comment mentions, each once.
fn mentioned_in(text: &str, people: &[Person]) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for part in parts(text, people) {
        if let Part::Mention(_, uid) = part
            && !all.contains(&uid)
        {
            all.push(uid);
        }
    }
    all
}
/// The "@…" being typed at the end, and where it begins.
fn typed_mention(text: &str) -> Option<(usize, &str)> {
    let at = text.rfind('@')?;
    let query = &text[at + 1..];
    let free = text[..at]
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || "([{\"'“‘«".contains(c));
    (free && query.chars().count() <= 40 && !query.contains(char::is_whitespace))
        .then_some((at, query))
}
fn is_comment(d: &Doc) -> bool {
    matches!(words(d, "on"), "notes" | "plans") && d.get("text").is_some_and(Value::is_string)
}
fn members(account: Account, space: &str) -> Vec<Person> {
    account
        .client()
        .spaces()
        .into_iter()
        .find(|s| s.id == space)
        .map(|s| s.members)
        .unwrap_or_default()
}
fn writer(c: &Doc, people: &[Person]) -> String {
    let known = handles(people)
        .into_iter()
        .find(|h| h.0 == words(c, "author"))
        .map(|h| h.1);
    known
        .or_else(|| {
            words(c, "author_email")
                .split('@')
                .next()
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "?".into())
}
fn moment(iso: &str) -> String {
    parse(iso)
        .map(|d| {
            format!(
                "{} {}",
                language::short_day(d.date_naive()),
                language::time(d.time())
            )
        })
        .unwrap_or_default()
}
/// Comments that mention me and whether I have seen them, the newest first.
fn mentions(account: Account) -> Vec<(Doc, bool)> {
    let client = account.records();
    let (me, all) = (client.uid().unwrap_or_default(), client.records("comments"));
    let seen: HashSet<&str> = all
        .iter()
        .find(|d| words(d, "id") == SEEN)
        .and_then(|d| d["ids"].as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let of_me = |c: &&Doc| {
        is_comment(c)
            && words(c, "author") != me
            && c.get("mentions")
                .and_then(Value::as_array)
                .is_some_and(|m| m.iter().any(|m| m == &me))
    };
    let mut mine: Vec<(Doc, bool)> = all
        .iter()
        .filter(of_me)
        .map(|c| (c.clone(), seen.contains(words(c, "id"))))
        .collect();
    mine.sort_by(|a, b| words(&b.0, "created_at").cmp(words(&a.0, "created_at")));
    mine
}
/// Marks my mentions as seen: those on one record, or all of them.
fn mark_seen(account: Account, record: Option<&str>) {
    let fresh: Vec<Value> = mentions(account)
        .into_iter()
        .filter(|(c, seen)| !seen && record.is_none_or(|r| words(c, "record_id") == r))
        .map(|(c, _)| c["id"].clone())
        .collect();
    if fresh.is_empty() {
        return;
    }
    let mut mark = account
        .client()
        .record("comments", SEEN)
        .unwrap_or_default();
    let mut ids = mark
        .get("ids")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    ids.extend(fresh);
    ids.drain(..ids.len().saturating_sub(1000));
    for (key, value) in [
        ("id", json!(SEEN)),
        ("on", json!("read")),
        ("ids", json!(ids)),
    ] {
        mark.insert(key.into(), value);
    }
    account.put("comments", mark);
}
#[component]
fn Text(text: String, people: Vec<Person>, me: String) -> Element {
    rsx! {
        for (i, part) in parts(&text, &people).into_iter().enumerate() {
            match part {
                Part::Text(s) => rsx! { span { key: "{i}", "{s}" } },
                Part::Link(s) => rsx! { a { key: "{i}", href: "{s}", target: "_blank", rel: "noopener noreferrer", "{s}" } },
                Part::Mention(s, uid) => rsx! { span { key: "{i}", class: if uid == me { "mention me" } else { "mention" }, "{s}" } },
            }
        }
    }
}
/// The comments under a record. New ones need others to read them: the record has to be in a space.
#[component]
pub fn Comments(on: &'static str, id: String, space: String) -> Element {
    let account = use_context::<Account>();
    let mut text = use_signal(String::new);
    let mut editing = use_signal(|| None::<Doc>);
    let mut leaving = use_signal(|| None::<String>);
    let client = account.records();
    let (me, email) = (
        client.uid().unwrap_or_default(),
        client.email().unwrap_or_default(),
    );
    let mut list: Vec<Doc> = client
        .records("comments")
        .into_iter()
        .filter(|c| words(c, "on") == on && words(c, "record_id") == id)
        .filter(|c| c.get("text").is_some_and(Value::is_string))
        .collect();
    list.sort_by(|a, b| words(a, "created_at").cmp(words(b, "created_at")));
    let spaces = client.spaces();
    let here = spaces.iter().find(|s| s.id == space);
    let role = here.and_then(|s| s.role);
    let open = role != Some(Role::View) && here.is_some_and(|s| s.takes(on) && s.takes("comments"));
    // With only that role what was said stays.
    let corrects = open && role != Some(Role::Comment);
    let people = members(account, &space);
    let record = id.clone();
    use_effect(move || {
        account.records();
        mark_seen(account, Some(&record));
    });
    let offered: Vec<(String, String)> = typed_mention(&text())
        .map(|(_, query)| {
            let query = query.to_lowercase();
            handles(&people)
                .into_iter()
                .filter(|(uid, name)| *uid != me && name.to_lowercase().contains(&query))
                .take(6)
                .collect()
        })
        .unwrap_or_default();
    let send = {
        let (id, space, people, me) = (id.clone(), space.clone(), people.clone(), me.clone());
        move |_| {
            let written: String = text().trim().chars().take(LONGEST).collect();
            if written.is_empty() {
                return;
            }
            let before = editing();
            let told = |c: &Doc, uid: &str| {
                c.get("mentions")
                    .and_then(Value::as_array)
                    .is_some_and(|m| m.iter().any(|m| m == uid))
            };
            let mut c = before
                .clone()
                .and_then(|c| account.client().record("comments", words(&c, "id")))
                .unwrap_or_default();
            let named: Vec<String> = mentioned_in(&written, &people)
                .into_iter()
                .filter(|uid| *uid != me)
                .collect();
            let new: Vec<String> = named
                .iter()
                .filter(|uid| before.as_ref().is_none_or(|b| !told(b, uid)))
                .cloned()
                .collect();
            if before.is_some() {
                c.insert("edited_at".into(), now().into());
            } else {
                for (key, value) in [
                    ("on", json!(on)),
                    ("record_id", json!(id)),
                    ("author", json!(me)),
                    ("author_email", json!(email)),
                ] {
                    c.insert(key.into(), value);
                }
            }
            c.insert("text".into(), written.into());
            c.insert("mentions".into(), json!(named));
            if account.put_in("comments", c, Some(space.clone())) {
                // A notification leads to a note or a card.
                if on != "docs" {
                    account.tell("mentioned", &space, new);
                }
                text.set(String::new());
                editing.set(None);
            }
        }
    };
    if !open && list.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "comments",
            h3 { Icon { d: icon::COMMENT } {t("comments.yorumlar")} " " if !list.is_empty() { span { class: "comment-n", "{list.len()}" } } }
            ul { class: "comment-list",
                for c in list {
                    li { key: "{words(&c, \"id\")}",
                        People { people: vec![(words(&c, "author").to_owned(), words(&c, "author_email").to_owned())], me: me.clone() }
                        div { class: "comment-main",
                            div { class: "comment-head", b { {writer(&c, &people)} } span { {moment(words(&c, "created_at"))} }
                                if !words(&c, "edited_at").is_empty() { span { {t("comments.duzenlendi")} } }
                                if words(&c, "author") == me && corrects {
                                    span { class: "comment-acts",
                                        button { class: "icon-btn", r#type: "button", aria_label: t("budgets.duzenle"), onclick: { let c = c.clone(); move |_| { text.set(words(&c, "text").to_owned()); editing.set(Some(c.clone())) } }, Icon { d: icon::EDIT } }
                                        button { class: "icon-btn", r#type: "button", aria_label: t("notes.sil"), onclick: { let id = words(&c, "id").to_owned(); move |_| leaving.set(Some(id.clone())) }, Icon { d: icon::TRASH } }
                                    }
                                }
                            }
                            div { class: "comment-text", Text { text: words(&c, "text").to_owned(), people: people.clone(), me: me.clone() } }
                        }
                    }
                }
            }
            if open {
                div { class: "comment-write",
                    textarea { rows: "2", value: "{text}", aria_label: t("comments.yorum_yaz"), placeholder: t("comments.yorum_yaz"), oninput: move |e| text.set(e.value()) }
                    if !offered.is_empty() {
                        div { class: "chips",
                            for (uid, name) in offered {
                                button { key: "{uid}", r#type: "button", class: "chip", onclick: move |_| {
                                    let now = text();
                                    if let Some((at, _)) = typed_mention(&now) { text.set(format!("{}@{name} ", &now[..at])) }
                                }, "@{name}" }
                            }
                        }
                    }
                    div { class: "comment-send",
                        if editing().is_some() { button { class: "btn small", r#type: "button", onclick: move |_| { editing.set(None); text.set(String::new()) }, {t("ai.vazgec")} } }
                        button { class: "btn small primary", r#type: "button", disabled: text().trim().is_empty(), onclick: send, {t(if editing().is_some() { "ai.kaydet" } else { "comments.gonder" })} }
                    }
                }
            } else if space.is_empty() { p { class: "hint", {t("comments.paylasinca")} } }
        }
        if let Some(id) = leaving() {
            Ask { text: t("comments.silinsin_mi"), yes: t("notes.sil"), onanswer: move |yes| { leaving.set(None); if yes { account.remove("comments", &id) } } }
        }
    }
}
/// How many comments a card has, in a list of cards.
#[component]
pub fn Count(id: String) -> Element {
    let account = use_context::<Account>();
    let n = account
        .records()
        .records("comments")
        .iter()
        .filter(|c| is_comment(c) && words(c, "record_id") == id)
        .count();
    rsx! { if n > 0 { span { class: "pill comment-chip", title: with("comments.yorum_sayisi", n), Icon { d: icon::COMMENT } "{n}" } } }
}
pub fn unseen(account: Account) -> usize {
    mentions(account).iter().filter(|m| !m.1).count()
}
/// The comments that mention me.
#[component]
pub fn Mentions(onopen: EventHandler<Open>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let (list, me) = (
        mentions(account),
        account.client().uid().unwrap_or_default(),
    );
    rsx! {
        Sheet { title: t("comments.bahsetmeler"), onclose,
            if list.is_empty() { Empty { d: icon::AT, text: t("comments.bahseden_yok") } }
            if list.iter().any(|m| !m.1) { button { class: "btn small", onclick: move |_| mark_seen(account, None), Icon { d: icon::CHECK } {t("comments.tumunu_okundu")} } }
            div { class: "mention-items",
                for (c, seen) in list {
                    {
                        let people = members(account, words(&c, "_space"));
                        let record = account.client().record(if words(&c, "on") == "notes" { "notes" } else { "plans" }, words(&c, "record_id"));
                        let title = record.as_ref().map(|r| words(r, "title").to_owned()).filter(|t| !t.is_empty()).unwrap_or_else(|| t("trash.basliksiz"));
                        let opens = record.as_ref().map(|r| {
                            let id = words(r, "id").to_owned();
                            match words(r, "type") {
                                "card" => Open::Card(id),
                                _ if is_todo(r) => Open::Task(id),
                                _ => Open::Note(id),
                            }
                        });
                        rsx! {
                            button { key: "{words(&c, \"id\")}", class: if seen { "mention-item" } else { "mention-item fresh" },
                                onclick: { move |_| match &opens {
                                    Some(open) => onopen(open.clone()),
                                    None => account.say(t("comments.kayit_yok"))
                                } },
                                div { class: "comment-main",
                                    div { class: "comment-head", b { {writer(&c, &people)} } span { "{title}" } span { {moment(words(&c, "created_at"))} } if !seen { span { class: "mention-new", {t("comments.okunmadi")} } } }
                                    div { class: "comment-text", Text { text: words(&c, "text").to_owned(), people: people.clone(), me: me.clone() } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
/// Says so when a new comment mentions me.
#[component]
pub fn TellMentions() -> Element {
    let account = use_context::<Account>();
    use_future(move || async move {
        let name = format!("mentioned-{}", account.client().uid().unwrap_or_default());
        // When the account is first opened here, what was written before is not news.
        let start = now();
        let mut told: Option<HashSet<String>> =
            platform::kept(&name).map(|t| t.lines().map(str::to_owned).collect());
        loop {
            platform::sleep(Duration::from_secs(10)).await;
            if !account.client().is_ready() {
                continue;
            }
            let all: Vec<Doc> = mentions(account)
                .into_iter()
                .filter(|m| !m.1)
                .map(|m| m.0)
                .collect();
            let fresh: Vec<&Doc> = all
                .iter()
                .filter(|c| match &told {
                    Some(told) => !told.contains(words(c, "id")),
                    None => words(c, "created_at") > start.as_str(),
                })
                .collect();
            for c in &fresh {
                let title = with(
                    "comments.bahsetti",
                    writer(c, &members(account, words(c, "_space"))),
                );
                platform::notify(&title, words(c, "text"));
                account.say(title);
            }
            if told.is_none() || !fresh.is_empty() {
                let known: Vec<&str> = all.iter().map(|c| words(c, "id")).collect();
                platform::keep(&name, &known.join("\n"));
                told = Some(known.into_iter().map(str::to_owned).collect());
            }
        }
    });
    rsx! {}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_as_the_web_client() {
        let cases: Value = serde_json::from_str(include_str!("../tests/house.json")).unwrap();
        for c in cases["comments"].as_array().unwrap() {
            let people: Vec<Person> = c["people"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    (
                        p["uid"].as_str().unwrap().into(),
                        p["email"].as_str().unwrap().into(),
                    )
                })
                .collect();
            let text = c["text"].as_str().unwrap();
            let found: Vec<Value> = parts(text, &people)
                .into_iter()
                .map(|p| match p {
                    Part::Text(s) => json!({"kind": "text", "text": s}),
                    Part::Link(s) => json!({"kind": "link", "text": s}),
                    Part::Mention(s, uid) => json!({"kind": "mention", "text": s, "uid": uid}),
                })
                .collect();
            assert_eq!(json!(found), c["parts"], "{text}");
            assert_eq!(
                json!(
                    typed_mention(text)
                        .map(|(at, query)| json!([text[..at].encode_utf16().count(), query]))
                ),
                c["typed"],
                "{text}"
            );
        }
    }
}
