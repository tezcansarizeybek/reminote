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
    let mut press = move |mark: Mark| {
        let now = text.peek().clone();
        let end = last.peek().unwrap_or_else(|| now.chars().count());
        let (new, at) = apply(&now, platform::caret(id).unwrap_or((end, end)), mark);
        text.set(new.clone());
        last.set(Some(at.1));
        platform::set_caret(id, new, at.0, at.1);
        oninput(());
    };
    rsx! {
        if !readonly {
            div { class: "row format-bar", role: "toolbar", aria_label: either("Biçimlendirme", "Formatting"),
                for (sign, turkish, english, mark) in MARKS {
                    button { key: "{sign}", class: "btn small", r#type: "button", title: either(turkish, english), aria_label: either(turkish, english),
                        // The text area keeps its selection.
                        onmousedown: move |e| e.prevent_default(), onclick: move |_| press(mark),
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
        div { class: if beside { "writing beside" } else { "writing" },
            textarea { id, class: "note-text", rows: if beside { "20" } else { "14" }, readonly, value: "{text}", aria_label: "{label}",
                onclick: move |_| last.set(None),
                onkeydown: move |e| if matches!(e.key(), Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::Home | NamedKey::End)) { last.set(None) },
                oninput: move |e| { let now = e.value(); last.set(Some(typed(&text.peek(), &now))); text.set(now); oninput(()) } }
            if beside { div { class: "looks", Markdown { text: text(), pictures: true, oncheck: move |which| { let now = toggle_item(&text.peek(), which); text.set(now); oninput(()) } } } }
        }
    }
}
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
    fn where_one_typed() {
        assert_eq!(typed("bir üç", "bir iki üç"), 8);
        assert_eq!(typed("", "ab"), 2);
        assert_eq!(typed("abc", "ac"), 1);
    }
}
