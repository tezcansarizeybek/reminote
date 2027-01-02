//! In the window: one text area for the whole file, coloured by what paint.rs finds (rust/vendor/blitz-dom draws it).
use super::{
    Pen, State,
    paint::{language, paint},
};
use crate::{language::either, platform, ui::Line};
use dioxus::{
    html::{Key, NamedKey},
    prelude::*,
};
use std::time::{Duration, Instant};

/// Steps that can be taken back
const KEPT: usize = 200;
type Selection = (usize, usize);

/// The text and the caret after a key; positions count characters.
type Changed = (String, Selection);
fn line_start(c: &[char], at: usize) -> usize {
    c[..at]
        .iter()
        .rposition(|c| *c == '\n')
        .map_or(0, |i| i + 1)
}
/// Two or four spaces or a tab, whichever the file uses already.
fn step(text: &str) -> &'static str {
    let first = text
        .lines()
        .find(|l| l.starts_with([' ', '\t']) && !l.trim().is_empty());
    match first {
        Some(l) if l.starts_with('\t') => "\t",
        Some(l) if l.starts_with("    ") => "    ",
        _ => "  ",
    }
}
/// A new line begins as far in as the last one, and further after an opening bracket.
fn enter(text: &str, (from, to): Selection) -> Changed {
    let c: Vec<char> = text.chars().collect();
    let line = &c[line_start(&c, from)..from];
    let mut room: String = line
        .iter()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .collect();
    let last = line.iter().rev().find(|c| !c.is_whitespace());
    let opens = matches!(last, Some('{' | '[' | '(' | ':'));
    let closes = matches!(c.get(to), Some('}' | ']' | ')'));
    let mut rest = String::new();
    if opens {
        if closes {
            rest = format!("\n{room}");
        }
        room += step(text);
    }
    let caret = from + 1 + room.chars().count();
    let before: String = c[..from].iter().collect();
    let after: String = c[to..].iter().collect();
    (format!("{before}\n{room}{rest}{after}"), (caret, caret))
}
fn indent(text: &str, (from, to): Selection, less: bool) -> Changed {
    let c: Vec<char> = text.chars().collect();
    let step = step(text);
    let size = step.chars().count();
    if !less && from == to {
        let (before, after): (String, String) =
            (c[..from].iter().collect(), c[to..].iter().collect());
        return (format!("{before}{step}{after}"), (from + size, from + size));
    }
    let begin = line_start(&c, from);
    // A line whose first character only is beyond the selection does not count.
    let end = if to > from && c[to - 1] == '\n' {
        to - 1
    } else {
        to
    };
    let (mut out, mut a, mut b): (String, usize, usize) = (c[..begin].iter().collect(), from, to);
    let mut at = begin;
    for line in c[begin..end].split(|c| *c == '\n') {
        if at > begin {
            out.push('\n');
        }
        let gone = if less {
            line.iter()
                .take(size)
                .take_while(|c| matches!(c, ' ' | '\t'))
                .count()
        } else {
            0
        };
        let gone = if line.first() == Some(&'\t') {
            gone.min(1)
        } else {
            gone
        };
        let more = !less && !line.is_empty();
        if more {
            out += step;
            b += size;
            a += if at <= from && from > begin || at < from {
                size
            } else {
                0
            };
        }
        if at == begin {
            a = a.saturating_sub(gone).max(begin);
        }
        b = b.saturating_sub(gone);
        out.extend(&line[gone..]);
        at += line.len() + 1;
    }
    out.extend(&c[end..]);
    (out, (a, b.max(a)))
}
/// Puts the sign of a comment before the lines, or takes it away when all of them have it.
fn comment(text: &str, (from, to): Selection, sign: &str) -> Changed {
    let c: Vec<char> = text.chars().collect();
    let begin = line_start(&c, from);
    let end = (to..c.len()).find(|i| c[*i] == '\n').unwrap_or(c.len());
    let lines: String = c[begin..end].iter().collect();
    let on = lines
        .lines()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with(sign));
    let change = |l: &str| {
        let room = l.len() - l.trim_start().len();
        let (room, rest) = l.split_at(room);
        match rest.strip_prefix(sign) {
            _ if rest.is_empty() => l.to_owned(),
            Some(bare) if on => format!("{room}{}", bare.strip_prefix(' ').unwrap_or(bare)),
            _ => format!("{room}{sign} {rest}"),
        }
    };
    let new = lines.split('\n').map(change).collect::<Vec<_>>().join("\n");
    let caret = begin + new.chars().count();
    let (before, after): (String, String) =
        (c[..begin].iter().collect(), c[end..].iter().collect());
    (format!("{before}{new}{after}"), (caret, caret))
}
/// Where a word is, whatever the size of its letters, in characters.
fn find(text: &str, word: &str) -> Vec<Selection> {
    let small = |c: char| c.to_lowercase().next().unwrap_or(c);
    let (c, w): (Vec<char>, Vec<char>) = (
        text.chars().map(small).collect(),
        word.chars().map(small).collect(),
    );
    let (mut all, mut i) = (vec![], 0);
    while !w.is_empty() && i + w.len() <= c.len() {
        if c[i..i + w.len()] == w[..] {
            all.push((i, i + w.len()));
            i += w.len();
        } else {
            i += 1;
        }
    }
    all
}
fn replace(text: &str, places: &[Selection], with: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut at) = (String::new(), 0);
    for (from, to) in places {
        out.extend(&c[at..*from]);
        out += with;
        at = *to;
    }
    out.extend(&c[at..]);
    out
}

#[derive(Clone, Copy, PartialEq)]
struct Page {
    id: Signal<String>,
    text: Signal<String>,
    past: Signal<Vec<Changed>>,
    future: Signal<Vec<Changed>>,
    last: Signal<Option<Instant>>,
    moved: Signal<u32>,
    oninput: EventHandler<()>,
}
impl Page {
    fn at(self) -> Selection {
        let end = self.text.peek().chars().count();
        platform::caret(&self.id.peek()).map_or((end, end), |(a, b)| (a.min(b), a.max(b)))
    }
    /// Letters that come right after each other are taken back together.
    fn remember(mut self, typing: bool) {
        let now = Instant::now();
        let soon = self
            .last
            .peek()
            .is_some_and(|l| now - l < Duration::from_millis(900));
        self.last.set(typing.then_some(now));
        self.future.write().clear();
        if typing && soon {
            return;
        }
        let was = (self.text.peek().clone(), self.at());
        let mut past = self.past.write();
        if past.len() >= KEPT {
            past.remove(0);
        }
        past.push(was);
    }
    fn show(mut self, (text, at): Changed) {
        platform::set_caret(&self.id.peek(), &text, at.0, at.1);
        self.text.set(text);
        *self.moved.write() += 1;
        self.oninput.call(());
    }
    fn change(self, to: Changed) {
        self.remember(false);
        self.show(to);
    }
    fn go(mut self, back: bool) {
        let (mut from, mut to) = if back {
            (self.past, self.future)
        } else {
            (self.future, self.past)
        };
        let Some(was) = from.write().pop() else {
            return;
        };
        to.write().push((self.text.peek().clone(), self.at()));
        self.last.set(None);
        self.show(was);
    }
}
#[component]
pub fn Code(
    name: String,
    text: Signal<String>,
    pen: Pen,
    oninput: EventHandler<()>,
    #[props(default)] readonly: bool,
) -> Element {
    let page = Page {
        id: use_signal(|| format!("code-{}", reminote_client::new_id().unwrap_or_default())),
        text,
        past: use_signal(Vec::new),
        future: use_signal(Vec::new),
        last: use_signal(|| None),
        moved: use_signal(|| 0),
        oninput,
    };
    let mut moved = page.moved;
    let mut finding = use_signal(|| false);
    let (word, with) = (use_signal(String::new), use_signal(String::new));
    let speaks = language(&name);
    let title = speaks.map_or_else(|| either("Düz metin", "Plain text"), |l| l.name.to_owned());
    use_effect(move || {
        for what in pen.take() {
            match what {
                "undo" => page.go(true),
                "redo" => page.go(false),
                "indent" | "outdent" => {
                    let to = indent(&text.peek(), page.at(), what == "outdent");
                    page.change(to);
                }
                "find" => finding.toggle(),
                "format" => {
                    let pretty = serde_json::from_str::<serde_json::Value>(&text.peek());
                    if let Ok(pretty) = pretty.and_then(|v| serde_json::to_string_pretty(&v)) {
                        page.change((pretty + "\n", (0, 0)));
                    }
                }
                _ => {}
            }
        }
    });
    use_effect(use_reactive!(|title| {
        moved();
        platform::show_caret(&page.id.peek());
        let text = text.read();
        let before: Vec<char> = text.chars().take(page.at().1).collect();
        pen.say(State {
            line: before.iter().filter(|c| **c == '\n').count() + 1,
            column: before.len() - line_start(&before, before.len()) + 1,
            language: title,
            ..State::default()
        });
    }));
    let places = use_memo(move || {
        if finding() {
            find(&text.read(), &word())
        } else {
            vec![]
        }
    });
    let looks = use_memo(use_reactive!(|name| {
        let text = text.read();
        let mut all = format!("m,0,{}", text.chars().count());
        for (ink, from, to) in language(&name).map_or_else(Vec::new, |l| paint(l, &text)) {
            all += &format!(";k{ink},{from},{to}");
        }
        for (from, to) in places.read().iter().take(2000) {
            all += &format!(";k8,{from},{to};b,{from},{to}");
        }
        all
    }));
    let key = move |e: KeyboardEvent| {
        let (ctrl, shift) = (
            e.modifiers().ctrl() || e.modifiers().meta(),
            e.modifiers().shift(),
        );
        let at = page.at();
        let becomes = |(text, at): Changed| {
            page.remember(false);
            platform::key_writes(&text, at.0, at.1);
        };
        match e.key() {
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("f") => {
                e.prevent_default();
                finding.set(true);
            }
            _ if readonly => {}
            Key::Character(c) if ctrl => match c.to_lowercase().as_str() {
                "z" => {
                    e.prevent_default();
                    page.go(!shift);
                }
                "y" => {
                    e.prevent_default();
                    page.go(false);
                }
                "/" => {
                    if let Some(l) = speaks.filter(|l| !l.line.is_empty()) {
                        e.prevent_default();
                        page.change(comment(&text.peek(), at, l.line));
                    }
                }
                _ => {}
            },
            Key::Named(NamedKey::Enter) => becomes(enter(&text.peek(), at)),
            Key::Named(NamedKey::Tab) => becomes(indent(&text.peek(), at, shift)),
            _ => {}
        }
    };
    let input = move |e: FormEvent| {
        let now = e.value();
        if *text.peek() == now {
            return;
        }
        // What a key wrote by itself is remembered already.
        if page
            .past
            .peek()
            .last()
            .is_none_or(|was| was.0 != *text.peek())
        {
            page.remember(true);
        }
        text.set(now);
        *moved.write() += 1;
        oninput(());
    };
    let next = move |back: bool| {
        let (all, at) = (places(), page.at());
        let found = if back {
            all.iter().rev().find(|p| p.1 <= at.0).or(all.last())
        } else {
            all.iter().find(|p| p.0 >= at.1).or(all.first())
        };
        if let Some(to) = found {
            platform::set_caret(&page.id.peek(), &text.peek(), to.0, to.1);
            *moved.write() += 1;
        }
    };
    let replace_all = move |_| {
        let all = places();
        if !all.is_empty() {
            page.change((replace(&text.peek(), &all, &with.peek()), (0, 0)));
        }
    };
    let shown = text();
    let id = (page.id)();
    rsx! {
        if finding() {
            div { class: "rich-link code-find",
                Line { value: word(), hint: either("Bul", "Find"), first: true, oninput: { let mut word = word; move |v| word.set(v) }, onenter: { let mut next = next; move |()| next(false) } }
                span { class: "muted", "{places().len()}" }
                button { class: "btn small", r#type: "button", onclick: { let mut next = next; move |_| next(true) }, {either("Önceki", "Previous")} }
                button { class: "btn small", r#type: "button", onclick: { let mut next = next; move |_| next(false) }, {either("Sonraki", "Next")} }
                if !readonly {
                    Line { value: with(), hint: either("Yenisi", "Replace with"), oninput: { let mut with = with; move |v| with.set(v) } }
                    button { class: "btn small", r#type: "button", onclick: replace_all, {either("Tümünü değiştir", "Replace all")} }
                }
                button { class: "icon-btn", r#type: "button", aria_label: crate::language::t("create.kapat"), onclick: move |_| finding.set(false), crate::ui::Icon { d: crate::ui::icon::CLOSE } }
            }
        }
        div { class: "code-surface",
            for n in 0..9 { span { key: "{n}", class: "ink code-ink-{n}" } }
            textarea { id: "{id}", class: "rich-area", readonly, "data-rich": "{looks}", value: "{shown}", aria_label: "{name}", spellcheck: "false",
                onclick: move |_| *moved.write() += 1, onkeydown: key, onkeyup: move |e| if !matches!(e.key(), Key::Character(_)) { *moved.write() += 1 }, oninput: input }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys() {
        assert_eq!(
            enter("  a {}", (5, 5)),
            ("  a {\n    \n  }".into(), (10, 10))
        );
        assert_eq!(enter("\tx", (2, 2)), ("\tx\n\t".into(), (4, 4)));
        assert_eq!(indent("ab", (1, 1), false), ("a  b".into(), (3, 3)));
        assert_eq!(
            indent("a\nb\nc", (0, 4), false),
            ("  a\n  b\nc".into(), (0, 8))
        );
        assert_eq!(
            indent("    a\n  b\nc", (4, 9), true),
            ("a\nb\nc".into(), (0, 3))
        );
        assert_eq!(indent("\ta", (2, 2), true), ("a".into(), (1, 1)));
        assert_eq!(
            comment("  a\n  b", (3, 5), "//"),
            ("  // a\n  // b".into(), (13, 13))
        );
        assert_eq!(comment("  // a\n  //b", (0, 9), "//").0, "  a\n  b");
    }
    #[test]
    fn words() {
        assert_eq!(find("Ağ ağ", "ağ"), [(0, 2), (3, 5)]);
        assert!(find("a", "").is_empty());
        assert_eq!(replace("Ağ ağ", &[(0, 2), (3, 5)], "x"), "x x");
    }
}
