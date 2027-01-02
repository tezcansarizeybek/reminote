//! Writing Markdown: the buttons that format it, and how it will look beside it.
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
    let press = move |mark: Mark| {
        let now = text.peek().clone();
        let end = now.chars().count();
        let (new, at) = apply(&now, platform::caret(id).unwrap_or((end, end)), mark);
        platform::set_caret(id, new.clone(), at.0, at.1);
        text.set(new);
        oninput(());
    };
    rsx! {
        if !readonly { Marks { onpress: press } }
        div { class: if beside { "writing beside" } else { "writing" },
            textarea { id, class: "note-text", rows: if beside { "20" } else { "14" }, readonly, value: "{text}", aria_label: "{label}",
                oninput: move |e| { text.set(e.value()); oninput(()) } }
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
/// What Enter writes behind this text where the parts are not swapped: how many characters go first, and what comes.
/// None for a new line like any other, as between code or the rows of a table.
fn enter(before: &str) -> Option<(usize, String)> {
    let line = before.rsplit('\n').next().unwrap_or_default();
    let fences = before
        .lines()
        .filter(|l| ["```", "~~~"].iter().any(|f| l.trim_start().starts_with(f)))
        .count();
    if fences % 2 == 1 || line.trim().is_empty() || line.trim_start().starts_with('|') {
        return None;
    }
    Some(match next_item(line) {
        Some(_) if signed(line).1.trim().is_empty() => {
            let first = line.len() == before.len();
            (line.chars().count(), if first { "" } else { "\n" }.into())
        }
        Some(sign) => (0, format!("\n{sign}")),
        None => (0, "\n\n".into()),
    })
}
/// What makes a part a heading or an item of a list, with what follows it. While it is written the sign is drawn, and
/// only the rest is text.
fn signed(part: &str) -> (&str, &str) {
    let inner = part.trim_start_matches(' ');
    let space = part.len() - inner.len();
    let level = inner.bytes().take_while(|b| *b == b'#').count();
    let digits = inner.bytes().take_while(u8::is_ascii_digit).count();
    let mut sign = if (1..=6).contains(&level) && inner[level..].starts_with(' ') {
        level + 1
    } else if ["- ", "* ", "+ "].iter().any(|m| inner.starts_with(m)) {
        2
    } else if digits > 0 && inner[digits..].starts_with(". ") {
        digits + 2
    } else {
        return ("", part);
    };
    if level == 0
        && ["[ ] ", "[x] ", "[X] "]
            .iter()
            .any(|b| inner[sign..].starts_with(b))
    {
        sign += 4;
    }
    part.split_at(space + sign)
}
/// How much of a part is drawn beside the text area instead of being in it.
fn sign_of(part: &str) -> usize {
    if platform::SWAPS_QUICKLY {
        signed(part).0.len()
    } else {
        0
    }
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
    // How much of it is a sign that is drawn beside the text area. One typed now stays in the text until the part is
    // left: taking letters out from under somebody who types loses some.
    let mut hidden = use_signal(|| 0);
    // What this page wrote. When the text becomes something else, the lines are not where they were.
    let mut mine = use_signal(|| text.peek().clone());
    use_effect(move || {
        if text() != *mine.peek() {
            mine.set(text());
            open.set(None);
        }
    });
    let lines_of = |s: &str| s.split('\n').count();
    // Ready to be written in, behind what is there
    let mut start_at = move |line: usize, what: String| {
        let rest = what[sign_of(&what)..].to_owned();
        let end = rest.chars().count();
        platform::set_caret(PART, rest, end, end);
        hidden.set(sign_of(&what));
        open.set(Some((line, what)));
    };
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
            start_at(lines_of(&fresh) - 1, String::new());
            put(fresh);
        }
        let now = open.peek().clone().map(|o| o.1).unwrap_or_default();
        // The sign is not in the text area, but the mark has to know of it.
        let before = now[..*hidden.peek()].chars().count();
        let at = platform::caret(PART).map(|(a, b)| (a + before, b + before));
        let end = now.chars().count();
        let (new, (from, to)) = apply(&now, at.unwrap_or((end, end)), mark);
        let (sign, rest) = new.split_at(sign_of(&new));
        let (from, to) = [from, to]
            .map(|n| n.saturating_sub(sign.chars().count()))
            .into();
        hidden.set(sign_of(&new));
        platform::set_caret(PART, rest.to_owned(), from, to);
        write(new);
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
                if platform::SWAPS_QUICKLY
                    && !e.modifiers().shift()
                    && !["```", "~~~", "|"]
                        .iter()
                        .any(|s| now.trim_start().starts_with(s)) =>
            {
                e.prevent_default();
                match next_item(&now) {
                    // An item with nothing in it ends the list.
                    Some(_) if signed(&now).1.trim().is_empty() => {
                        // What follows would belong to the last item without an empty line.
                        let new = with_lines((start, start + size), "\n");
                        put(new);
                        start_at(start + 1, String::new());
                    }
                    Some(sign) => {
                        let new = with_lines((start + size, start + size), &sign);
                        put(new);
                        start_at(start + size, sign);
                    }
                    None => {
                        let new = with_lines((start + size, start + size), "\n");
                        put(new);
                        start_at(start + size + 1, String::new());
                    }
                }
            }
            Key::Named(NamedKey::Enter) if !platform::SWAPS_QUICKLY && !e.modifiers().shift() => {
                let at = platform::caret(PART).map_or(usize::MAX, |c| c.0);
                let before: String = now.chars().take(at).collect();
                if let Some((back, text)) = enter(&before) {
                    platform::enter_writes(back, &text);
                }
            }
            Key::Named(NamedKey::Tab) if next_item(&now).is_some() => {
                e.prevent_default();
                let moved = if e.modifiers().shift() {
                    now.strip_prefix("  ").unwrap_or(&now).to_owned()
                } else {
                    format!("  {now}")
                };
                let by = moved.chars().count() as isize - now.chars().count() as isize;
                if !platform::SWAPS_QUICKLY
                    && let Some((from, to)) = platform::caret(PART)
                {
                    let [from, to] = [from, to].map(|n| n.saturating_add_signed(by));
                    platform::set_caret(PART, moved.clone(), from, to);
                }
                hidden.set(sign_of(&moved));
                write(moved);
            }
            Key::Named(NamedKey::Backspace)
                if *hidden.peek() > 0 && now.len() == *hidden.peek() =>
            {
                e.prevent_default();
                hidden.set(0);
                write(String::new());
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
                match above {
                    Some(b) => start_at(b.0, lines[b.0..b.1].join("\n")),
                    None => start_at(0, String::new()),
                }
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
        start_at(lines_of(&fresh) - 1, String::new());
        put(fresh);
    };
    let written = now.map(|n| n.1).unwrap_or_default();
    let (sign, rest) = written.split_at(hidden().min(written.len()));
    let (sign, rest) = (sign.to_owned(), rest.to_owned());
    let rows = rest
        .split('\n')
        .map(|l| l.chars().count() / 88 + 1)
        .sum::<usize>();
    let indent = (sign.len() - sign.trim_start().len()) * 12 + 6;
    let bullet = match sign.trim() {
        s if s.ends_with("[ ]") => "☐",
        s if s.to_lowercase().ends_with("[x]") => "☑",
        "-" | "*" | "+" => "•",
        s if s.starts_with('#') => "",
        s => s,
    };
    let look = match sign.trim() {
        "#" => "h1",
        "##" => "h2",
        s if s.starts_with('#') => "h3",
        _ => "",
    };
    rsx! {
        Marks { onpress: press }
        div { class: "page md", aria_label: "{label}",
            for (from, to, is_open) in parts {
                if is_open {
                    div { key: "open{from}", class: "part open {look}", padding_left: "{indent}px",
                        if !bullet.is_empty() { span { class: "sign", "aria-hidden": "true", "{bullet}" } }
                        textarea { id: PART, rows: "{rows}", value: "{rest}", aria_label: "{label}",
                            onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                            onkeydown: key,
                            oninput: { let sign = sign.clone(); move |e: FormEvent| write(format!("{sign}{}", e.value())) }
                        }
                    }
                } else {
                    div { key: "{from}", class: "part", onclick: { let part = lines[from..to].join("\n"); move |_| start_at(from, part.clone()) },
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
    fn signs() {
        assert_eq!(signed("## Ad"), ("## ", "Ad"));
        assert_eq!(signed("  - [x] a\n    b"), ("  - [x] ", "a\n    b"));
        assert_eq!(signed("12. a"), ("12. ", "a"));
        assert_eq!(signed("- [ ]a"), ("- ", "[ ]a"));
        assert_eq!(
            [
                signed("#a").0,
                signed("-a").0,
                signed("1.5").0,
                signed("").0
            ],
            [""; 4]
        );
    }
    #[test]
    fn enter_in_one_text_area() {
        let to = |back, text: &str| Some((back, text.to_owned()));
        assert_eq!(enter("- [x] çay"), to(0, "\n- [ ] "));
        assert_eq!(enter("a\n\n  9. b"), to(0, "\n  10. "));
        // An item with nothing in it ends the list.
        assert_eq!(enter("- a\n- "), to(2, "\n"));
        assert_eq!(enter("- "), to(2, ""));
        assert_eq!(enter("a"), to(0, "\n\n"));
        assert!(
            ["", "a\n\n", "```\n- a", "| a |"]
                .iter()
                .all(|t| enter(t).is_none())
        );
        assert_eq!(enter("```\na\n```\nb"), to(0, "\n\n"));
    }
}
