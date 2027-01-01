//! Writing Markdown: the buttons that format it, and how it will look beside it. The caret is known in a browser; the
//! window's renderer does not tell, so there it is where one typed last, or the end.
use crate::{
    language::either,
    markdown::Markdown,
    plan::board::toggle_item,
    platform,
    ui::{Icon, icon},
};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    /// Around what is selected
    Around(&'static str),
    /// Before every line
    Before(&'static str),
    /// Lines of their own
    Lines(&'static str),
    Link,
}
type Range = (usize, usize);

fn put(text: &[char], (from, to): Range, new: &str) -> String {
    text[..from]
        .iter()
        .copied()
        .chain(new.chars())
        .chain(text[to..].iter().copied())
        .collect()
}
/// The word the caret stands in or right behind.
fn word(text: &[char], at: usize) -> Range {
    let inside = |c: &&char| c.is_alphanumeric() || "'’_-".contains(**c);
    let back = text[..at].iter().rev().take_while(inside).count();
    let on = if back > 0 {
        text[at..].iter().take_while(inside).count()
    } else {
        0
    };
    (at - back, at + on)
}
/// The text with the mark, and what is selected then. A mark that is there already is taken away.
fn apply(text: &str, at: Range, mark: Mark) -> (String, Range) {
    let all: Vec<char> = text.chars().collect();
    let to = at.1.min(all.len());
    let from = at.0.min(to);
    match mark {
        Mark::Around(sign) => {
            let n = sign.chars().count();
            let (from, to) = if from == to {
                word(&all, to)
            } else {
                (from, to)
            };
            let is = |r: Option<&[char]>| r.is_some_and(|r| r.iter().copied().eq(sign.chars()));
            let bold = |i: Option<usize>| i.and_then(|i| all.get(i)) == Some(&'*');
            // One star of "**" is no mark of its own.
            let part = sign == "*" && (bold(from.checked_sub(2)) != bold(from.checked_sub(3)));
            if from >= n && !part && is(all.get(from - n..from)) && is(all.get(to..to + n)) {
                let inner: String = all[from..to].iter().collect();
                return (put(&all, (from - n, to + n), &inner), (from - n, to - n));
            }
            let inner: String = if from == to {
                either("metin", "text")
            } else {
                all[from..to].iter().collect()
            };
            let length = inner.chars().count();
            let new = put(&all, (from, to), &format!("{sign}{inner}{sign}"));
            (new, (from + n, from + n + length))
        }
        Mark::Before(sign) => {
            let start = all[..from]
                .iter()
                .rposition(|c| *c == '\n')
                .map_or(0, |i| i + 1);
            let end = all[to..]
                .iter()
                .position(|c| *c == '\n')
                .map_or(all.len(), |i| to + i);
            let block: String = all[start..end].iter().collect();
            let numbered = sign == "1. ";
            let bare = |l: &str| {
                let digits = l.bytes().take_while(u8::is_ascii_digit).count();
                if numbered && digits > 0 {
                    l[digits..].strip_prefix(". ").map(str::to_owned)
                } else {
                    l.strip_prefix(sign).map(str::to_owned)
                }
            };
            let lines: Vec<&str> = block.split('\n').collect();
            let new: Vec<String> = if lines.iter().all(|l| bare(l).is_some()) {
                lines.iter().filter_map(|l| bare(l)).collect()
            } else {
                let sign = |i: usize| {
                    if numbered {
                        format!("{}. ", i + 1)
                    } else {
                        sign.to_owned()
                    }
                };
                lines
                    .iter()
                    .enumerate()
                    .map(|(i, l)| bare(l).map_or_else(|| sign(i) + l, |rest| sign(i) + &rest))
                    .collect()
            };
            let new = new.join("\n");
            let end_now = start + new.chars().count();
            (put(&all, (start, end), &new), (end_now, end_now))
        }
        Mark::Lines(lines) => {
            let before = if all[..to].is_empty() || all[..to].ends_with(&['\n', '\n']) {
                ""
            } else if all[..to].ends_with(&['\n']) {
                "\n"
            } else {
                "\n\n"
            };
            let new = format!("{before}{lines}\n");
            let end = to + new.chars().count();
            (put(&all, (to, to), &new), (end, end))
        }
        Mark::Link => {
            let inner: String = if from == to {
                either("metin", "text")
            } else {
                all[from..to].iter().collect()
            };
            let address = from + inner.chars().count() + 3;
            let new = put(&all, (from, to), &format!("[{inner}](https://)"));
            (new, (address, address + 8))
        }
    }
}
/// Where typing ended, from what the text was and is.
fn typed(was: &str, now: &str) -> usize {
    let (was, now): (Vec<char>, Vec<char>) = (was.chars().collect(), now.chars().collect());
    let most = was.len().min(now.len());
    let front = (0..most).take_while(|i| was[*i] == now[*i]).count();
    let back = (0..most - front)
        .take_while(|i| was[was.len() - 1 - i] == now[now.len() - 1 - i])
        .count();
    now.len() - back
}
const MARKS: [(&str, &str, &str, Mark); 11] = [
    ("B", "Kalın", "Bold", Mark::Around("**")),
    ("I", "Eğik", "Italic", Mark::Around("*")),
    ("S", "Üstü çizili", "Strikethrough", Mark::Around("~~")),
    ("<>", "Kod", "Code", Mark::Around("`")),
    ("H", "Başlık", "Heading", Mark::Before("## ")),
    ("•", "Liste", "List", Mark::Before("- ")),
    ("1.", "Numaralı liste", "Numbered list", Mark::Before("1. ")),
    ("☐", "Yapılacak", "Checklist", Mark::Before("- [ ] ")),
    ("❝", "Alıntı", "Quote", Mark::Before("> ")),
    (
        "▦",
        "Tablo",
        "Table",
        Mark::Lines("| A | B |\n| --- | --- |\n|  |  |"),
    ),
    ("↗", "Bağlantı", "Link", Mark::Link),
];
#[component]
fn Marks(onpress: EventHandler<Mark>) -> Element {
    rsx! {
            div { class: "row format-bar", role: "toolbar", aria_label: either("Biçimlendirme", "Formatting"),
                for (sign, turkish, english, mark) in MARKS {
                    button { key: "{sign}", class: "btn small", r#type: "button", title: either(turkish, english), aria_label: either(turkish, english),
                        // The text area keeps its selection.
                        onmousedown: move |e| e.prevent_default(), onclick: move |_| onpress(mark),
                        match mark {
                            Mark::Around("`") => rsx! { Icon { d: icon::CODE } },
                            Mark::Before("- [ ] ") => rsx! { Icon { d: icon::TODO } },
                            Mark::Lines(_) => rsx! { Icon { d: icon::GRID } },
                            Mark::Link => rsx! { Icon { d: icon::GLOBE } },
                            Mark::Around("*") => rsx! { i { "{sign}" } },
                            Mark::Around("~~") => rsx! { s { "{sign}" } },
                            _ => rsx! { b { "{sign}" } },
                        }
                    }
                }
            }
    }
}
#[component]
pub fn Writing(
    id: &'static str,
    text: Signal<String>,
    label: String,
    /// Shows how it looks beside it.
    beside: bool,
    #[props(default)] readonly: bool,
    #[props(default)] oninput: EventHandler<()>,
) -> Element {
    let mut last = use_signal(|| None::<usize>);
    let press = move |mark: Mark| {
        let now = text.peek().clone();
        let end = last.peek().unwrap_or_else(|| now.chars().count());
        let (new, at) = apply(&now, platform::caret(id).unwrap_or((end, end)), mark);
        text.set(new.clone());
        last.set(Some(at.1));
        platform::set_caret(id, new, at.0, at.1);
        oninput(());
    };
    rsx! {
        if !readonly { Marks { onpress: press } }
        div { class: if beside { "writing beside" } else { "writing" },
            textarea { id, class: "note-text", rows: if beside { "20" } else { "14" }, readonly, value: "{text}", aria_label: "{label}",
                onclick: move |_| last.set(None),
                onkeydown: move |e| if matches!(e.key(), Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::Home | NamedKey::End)) { last.set(None) },
                oninput: move |e| { let now = e.value(); last.set(Some(typed(&text.peek(), &now))); text.set(now); oninput(()) } }
            if beside { div { class: "looks", Markdown { text: text(), pictures: true, oncheck: move |which| { let now = toggle_item(&text.peek(), which); text.set(now); oninput(()) } } } }
        }
    }
}

// The note as a document: every part of it looks as it will, and the one being written shows its signs. The window's
// renderer cannot edit formatted text itself.

/// The lines each part has: paragraphs, tables and code together, headings and the items of lists one by one.
fn blocks(text: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let alone = |l: &str| {
        let l = l.trim_start();
        let number = l.bytes().take_while(u8::is_ascii_digit).count();
        l.starts_with('#')
            || ["- ", "* ", "+ "].iter().any(|m| l.starts_with(m))
            || (number > 0 && l[number..].starts_with(". "))
    };
    let (mut out, mut at) = (vec![], 0);
    while at < lines.len() {
        let start = at;
        let line = lines[at].trim();
        at += 1;
        if line.is_empty() {
            continue;
        }
        if let Some(fence) = ["```", "~~~"].into_iter().find(|f| line.starts_with(f)) {
            while at < lines.len() && !lines[at].trim_start().starts_with(fence) {
                at += 1;
            }
            at = (at + 1).min(lines.len());
        } else {
            while at < lines.len() && !lines[at].trim().is_empty() && !alone(lines[at]) {
                // A heading is one line; what follows an item belongs to it only when it stands further in.
                if line.starts_with('#') || (alone(line) && !lines[at].starts_with(' ')) {
                    break;
                }
                at += 1;
            }
        }
        out.push((start, at));
    }
    out
}
/// The sign at the beginning of the next item after this one; None when it is no list.
fn next_item(line: &str) -> Option<String> {
    let inner = line.trim_start();
    let space = &line[..line.len() - inner.len()];
    for sign in ["- ", "* ", "+ "] {
        if let Some(rest) = inner.strip_prefix(sign) {
            let boxed = ["[ ] ", "[x] ", "[X] "].iter().any(|b| rest.starts_with(b));
            return Some(format!("{space}{sign}{}", if boxed { "[ ] " } else { "" }));
        }
    }
    let digits = inner.bytes().take_while(u8::is_ascii_digit).count();
    inner[digits..].starts_with(". ").then_some(())?;
    let n: u64 = inner[..digits].parse().ok()?;
    Some(format!("{space}{}. ", n + 1))
}
/// Lines `from` to `to` of the text replaced.
fn replace_lines(text: &str, (from, to): (usize, usize), new: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<&str> = lines[..from.min(lines.len())].to_vec();
    out.extend(new.split('\n'));
    out.extend(&lines[to.min(lines.len())..]);
    out.join("\n")
}
#[component]
pub fn Page(
    text: Signal<String>,
    label: String,
    #[props(default)] oninput: EventHandler<()>,
) -> Element {
    // The part being written: its first line and what it says.
    let mut open = use_signal(|| text.peek().trim().is_empty().then(|| (0, String::new())));
    let mut last = use_signal(|| None::<usize>);
    // What this page wrote. When the text becomes something else, the lines are not where they were.
    let mut mine = use_signal(|| text.peek().clone());
    use_effect(move || {
        if text() != *mine.peek() {
            mine.set(text());
            open.set(None);
        }
    });
    let lines_of = |s: &str| s.split('\n').count();
    // The text with lines replaced: it must no longer be read from by the time it is changed.
    let with_lines = move |at: (usize, usize), new: &str| replace_lines(&text.peek(), at, new);
    let mut put = move |new: String| {
        if new != *text.peek() {
            mine.set(new.clone());
            text.set(new);
            oninput(());
        }
    };
    let mut write = move |now: String| {
        let Some((start, was)) = open.peek().clone() else {
            return;
        };
        let new = replace_lines(&text.peek(), (start, start + lines_of(&was)), &now);
        open.set(Some((start, now)));
        put(new);
    };
    let press = move |mark: Mark| {
        if open.peek().is_none() {
            // At the end of the note
            let end = text.peek().trim_end().to_owned();
            let fresh = if end.is_empty() { end } else { end + "\n\n" };
            open.set(Some((lines_of(&fresh) - 1, String::new())));
            put(fresh);
        }
        let now = open.peek().clone().map(|o| o.1).unwrap_or_default();
        let end = last.peek().unwrap_or_else(|| now.chars().count());
        let (new, at) = apply(&now, platform::caret(PART).unwrap_or((end, end)), mark);
        last.set(Some(at.1));
        write(new.clone());
        platform::set_caret(PART, new, at.0, at.1);
    };
    let key = move |e: KeyboardEvent| {
        let Some((start, now)) = open.peek().clone() else {
            return;
        };
        let size = lines_of(&now);
        match e.key() {
            Key::Named(NamedKey::Escape) => {
                e.stop_propagation();
                open.set(None);
            }
            // Between code or the rows of a table, and with Shift, it is a new line like any other.
            Key::Named(NamedKey::Enter)
                if !e.modifiers().shift()
                    && !["```", "~~~", "|"]
                        .iter()
                        .any(|s| now.trim_start().starts_with(s)) =>
            {
                e.prevent_default();
                last.set(None);
                match next_item(&now) {
                    // An item with nothing in it ends the list.
                    Some(sign) if now.trim_end().len() <= sign.trim_end().len() && size == 1 => {
                        write(String::new());
                    }
                    Some(sign) => {
                        let new = with_lines((start + size, start + size), &sign);
                        put(new);
                        open.set(Some((start + size, sign)));
                    }
                    None => {
                        let new = with_lines((start + size, start + size), "\n");
                        put(new);
                        open.set(Some((start + size + 1, String::new())));
                    }
                }
            }
            Key::Named(NamedKey::Tab) if next_item(&now).is_some() => {
                e.prevent_default();
                let moved = if e.modifiers().shift() {
                    now.strip_prefix("  ").unwrap_or(&now).to_owned()
                } else {
                    format!("  {now}")
                };
                write(moved);
            }
            Key::Named(NamedKey::Backspace) if now.is_empty() && start > 0 => {
                e.prevent_default();
                // Together with the empty line before it
                let all = text.peek().clone();
                let above = blocks(&all).into_iter().rev().find(|b| b.1 <= start);
                let from = above.map_or(0, |b| b.1);
                let lines: Vec<&str> = all.split('\n').collect();
                let kept = [&lines[..from], &lines[(start + 1).min(lines.len())..]].concat();
                put(kept.join("\n"));
                open.set(above.map(|b| (b.0, lines[b.0..b.1].join("\n"))));
            }
            _ => {}
        }
    };
    let all = text();
    let lines: Vec<String> = all.split('\n').map(str::to_owned).collect();
    let now = open();
    let writing = now.as_ref().map(|(s, t)| (*s, *s + lines_of(t)));
    // The written part as one, whatever it looks like in between; the others as they are found.
    let mut parts: Vec<(usize, usize, bool)> = blocks(&all)
        .into_iter()
        .filter(|b| writing.is_none_or(|w| b.1 <= w.0 || b.0 >= w.1))
        .map(|b| (b.0, b.1, false))
        .collect();
    parts.extend(writing.map(|w| (w.0, w.1, true)));
    parts.sort();
    let end = move |_| {
        let old = text.peek().trim_end().to_owned();
        let fresh = if old.is_empty() { old } else { old + "\n\n" };
        open.set(Some((lines_of(&fresh) - 1, String::new())));
        put(fresh);
    };
    rsx! {
        Marks { onpress: press }
        div { class: "page md", aria_label: "{label}",
            for (from, to, is_open) in parts {
                if is_open {
                    textarea { key: "open{from}", id: PART, class: "part", rows: (to - from).max(now.as_ref().map_or(0, |n| n.1.chars().count() / 90 + 1)).to_string(),
                        value: now.as_ref().map(|n| n.1.clone()).unwrap_or_default(), aria_label: "{label}",
                        onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                        onclick: move |_| last.set(None), onkeydown: key,
                        oninput: move |e| { let new = e.value(); let was = open.peek().clone().map(|o| o.1).unwrap_or_default(); last.set(Some(typed(&was, &new))); write(new) } }
                } else {
                    div { key: "{from}", class: "part", onclick: { let part = lines[from..to].join("\n"); move |_| { last.set(None); open.set(Some((from, part.clone()))) } },
                        Markdown { text: lines[from..to].join("\n"), pictures: true, oncheck: { let part = lines[from..to].join("\n"); move |which| { let now = toggle_item(&part, which); let new = with_lines((from, to), &now); put(new) } } }
                    }
                }
            }
            button { class: "page-end", r#type: "button", aria_label: either("Devam et", "Go on writing"), onclick: end }
        }
    }
}
const PART: &str = "note-part";
#[cfg(test)]
mod tests {
    use super::*;
    fn at(text: &str, from: usize, to: usize, mark: Mark) -> (String, Range) {
        VirtualDom::new(|| rsx! {}).in_scope(dioxus::core::ScopeId::ROOT, || {
            crate::language::speak("tr");
            apply(text, (from, to), mark)
        })
    }
    #[test]
    fn marks() {
        let bold = Mark::Around("**");
        assert_eq!(at("çay iç", 0, 3, bold), ("**çay** iç".into(), (2, 5)));
        assert_eq!(at("**çay** iç", 2, 5, bold), ("çay iç".into(), (0, 3)));
        assert_eq!(at("çay iç", 6, 6, bold), ("çay **iç**".into(), (6, 8)));
        assert_eq!(at("çay ", 9, 9, bold), ("çay **metin**".into(), (6, 11)));
        let italic = Mark::Around("*");
        assert_eq!(at("**a**", 2, 3, italic).0, "***a***");
        assert_eq!(at("*a*", 1, 2, italic).0, "a");
        assert_eq!(at("***a***", 3, 4, italic).0, "**a**");
        assert_eq!(
            at("a b", 2, 3, Mark::Link),
            ("a [b](https://)".into(), (6, 14))
        );
    }
    #[test]
    fn lines() {
        let list = Mark::Before("- ");
        assert_eq!(at("a\nb\nc", 2, 5, list), ("a\n- b\n- c".into(), (9, 9)));
        assert_eq!(at("- b\n- c", 0, 7, list).0, "b\nc");
        assert_eq!(at("a\nb", 0, 3, Mark::Before("1. ")).0, "1. a\n2. b");
        assert_eq!(at("1. a\n2. b", 0, 9, Mark::Before("1. ")).0, "a\nb");
        assert_eq!(at("", 0, 0, Mark::Before("## ")), ("## ".into(), (3, 3)));
        assert_eq!(at("x", 1, 1, Mark::Lines("| a |")).0, "x\n\n| a |\n");
    }
    #[test]
    fn parts_of_a_page() {
        let text = "# A\nbir\niki\n\n- x\n  y\n- z\nson\n\n```\na\n\nb\n```\n| a |\n| - |\n";
        assert_eq!(
            blocks(text),
            [(0, 1), (1, 3), (4, 6), (6, 7), (7, 8), (9, 14), (14, 16)]
        );
        assert!(blocks("\n\n").is_empty() && blocks("```\na") == [(0, 2)]);
        assert_eq!(next_item("  - [x] a").as_deref(), Some("  - [ ] "));
        assert_eq!(next_item("9. a").as_deref(), Some("10. "));
        assert!(next_item("a").is_none() && next_item("-a").is_none());
        assert_eq!(replace_lines("a\nb\nc", (1, 2), "x\ny"), "a\nx\ny\nc");
        assert_eq!(replace_lines("a", (1, 1), "\n"), "a\n\n");
    }
    #[test]
    fn where_one_typed() {
        assert_eq!(typed("bir üç", "bir iki üç"), 8);
        assert_eq!(typed("", "ab"), 2);
        assert_eq!(typed("abc", "ac"), 1);
    }
}
