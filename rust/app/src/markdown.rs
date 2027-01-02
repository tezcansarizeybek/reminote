//! Shows a note's Markdown. Notes may come from someone else: raw HTML stays text, and links lead only to web pages,
//! mail and phone numbers (web/src/markdown.ts).
use crate::pictures::Picture;
use dioxus::prelude::*;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    All,
    Paragraph,
    Heading(u8),
    Quote,
    List(Option<u64>),
    Item,
    Code,
    Emphasis,
    Strong,
    Struck,
    Link(String),
    Image(String),
    Table,
    Row,
    Cell(bool),
}
#[derive(Clone, Debug, PartialEq)]
enum Node {
    Text(String),
    Code(String),
    /// Which box of the note it is, and whether it is ticked.
    Check(usize, bool),
    Break,
    Rule,
    Part(Kind, Vec<Node>),
}
fn is_safe(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    ["https://", "http://", "mailto:", "tel:"]
        .iter()
        .any(|s| url.starts_with(s))
}
/// Empty lines that Markdown would drop, each as a paragraph of its own. Code stays as it is.
pub fn readable(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<&str> = vec![];
    let (mut fence, mut empty) = (None::<String>, 0);
    for line in text.split('\n') {
        let inner = line.trim_start();
        if let Some(f) = &fence {
            out.push(line);
            if inner.starts_with(f.as_str()) && inner.trim_end().chars().all(|c| f.starts_with(c)) {
                fence = None;
            }
            continue;
        }
        if line.trim().is_empty() {
            empty += 1;
            out.push("");
            // Three empty lines hold one empty paragraph, five two.
            if empty >= 3 && empty % 2 == 1 && out.len() > empty {
                out.pop();
                out.pop();
                out.extend(["&nbsp;", ""]);
            }
            continue;
        }
        empty = 0;
        let ticks = inner
            .chars()
            .take_while(|c| Some(*c) == inner.chars().next())
            .count();
        if ticks >= 3 && (inner.starts_with('`') || inner.starts_with('~')) {
            fence = Some(inner[..ticks].into());
        }
        out.push(line);
    }
    out.join("\n")
}

fn read(text: &str) -> Vec<Node> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut open: Vec<(Kind, Vec<Node>)> = vec![(Kind::All, vec![])];
    let (mut boxes, mut in_head) = (0, false);
    for event in Parser::new_ext(&readable(text), options) {
        let node = match event {
            Event::Start(tag) => {
                let kind = match tag {
                    Tag::Heading { level, .. } => Kind::Heading(level as u8),
                    Tag::BlockQuote(_) => Kind::Quote,
                    Tag::CodeBlock(_) => Kind::Code,
                    Tag::List(first) => Kind::List(first),
                    Tag::Item => Kind::Item,
                    Tag::Emphasis => Kind::Emphasis,
                    Tag::Strong => Kind::Strong,
                    Tag::Strikethrough => Kind::Struck,
                    Tag::Link { dest_url, .. } => Kind::Link(dest_url.into_string()),
                    Tag::Image { dest_url, .. } => Kind::Image(dest_url.into_string()),
                    Tag::Table(_) => Kind::Table,
                    Tag::TableHead => {
                        in_head = true;
                        Kind::Row
                    }
                    Tag::TableRow => Kind::Row,
                    Tag::TableCell => Kind::Cell(in_head),
                    _ => Kind::Paragraph,
                };
                open.push((kind, vec![]));
                continue;
            }
            Event::End(end) => {
                in_head &= end != TagEnd::TableHead;
                let Some((kind, inside)) = open.pop() else {
                    continue;
                };
                Node::Part(kind, inside)
            }
            Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => Node::Text(s.into_string()),
            Event::Code(s) => Node::Code(s.into_string()),
            // A new line in a note is one on the screen too.
            Event::SoftBreak | Event::HardBreak => Node::Break,
            Event::Rule => Node::Rule,
            Event::TaskListMarker(on) => {
                boxes += 1;
                Node::Check(boxes - 1, on)
            }
            _ => continue,
        };
        if let Some(last) = open.last_mut() {
            last.1.push(node);
        }
    }
    open.pop().map(|o| o.1).unwrap_or_default()
}
/// The text alone, a line for each part.
pub fn plain(text: &str) -> String {
    fn write(nodes: &[Node], out: &mut String) {
        for n in nodes {
            match n {
                Node::Text(s) | Node::Code(s) => *out += s,
                Node::Check(_, on) => *out += if *on { "☑ " } else { "☐ " },
                Node::Break | Node::Rule => out.push('\n'),
                Node::Part(kind, inside) => {
                    // A list in an item
                    if matches!(kind, Kind::List(_)) && !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    write(inside, out);
                    if !matches!(
                        kind,
                        Kind::Emphasis
                            | Kind::Strong
                            | Kind::Struck
                            | Kind::Link(_)
                            | Kind::Image(_)
                    ) && !out.ends_with('\n')
                    {
                        out.push('\n');
                    }
                }
            }
        }
    }
    let mut out = String::new();
    write(&read(text), &mut out);
    out.replace('\u{a0}', " ").trim().to_owned()
}
#[derive(Clone, Copy)]
struct Pictures(bool);
#[component]
pub fn Markdown(
    text: String,
    #[props(default)] oncheck: Option<EventHandler<usize>>,
    /* Files of the account are shown, not only named. */ #[props(default)] pictures: bool,
) -> Element {
    use_context_provider(|| Pictures(pictures));
    let nodes = use_memo(use_reactive!(|text| read(&text)));
    rsx! { div { class: "md", Nodes { nodes: nodes(), oncheck } } }
}
#[component]
fn Nodes(nodes: Vec<Node>, oncheck: Option<EventHandler<usize>>) -> Element {
    rsx! { for (i, node) in nodes.into_iter().enumerate() { One { key: "{i}", node, oncheck } } }
}
#[component]
fn One(node: Node, oncheck: Option<EventHandler<usize>>) -> Element {
    let (kind, nodes) = match node {
        Node::Text(s) => return rsx! { "{s}" },
        Node::Code(s) => return rsx! { code { "{s}" } },
        Node::Break => return rsx! { br {} },
        Node::Rule => return rsx! { hr {} },
        Node::Check(which, on) => {
            return rsx! { input { r#type: "checkbox", checked: on, disabled: oncheck.is_none(), onclick: move |e| e.stop_propagation(), oninput: move |_| if let Some(f) = oncheck { f(which) } } };
        }
        Node::Part(kind, nodes) => (kind, nodes),
    };
    if let Kind::Image(url) = &kind {
        let name = nodes
            .iter()
            .map(|n| {
                if let Node::Text(s) = n {
                    s.as_str()
                } else {
                    ""
                }
            })
            .collect::<String>();
        return if is_safe(url) {
            rsx! { img { src: "{url}", alt: "{name}", referrerpolicy: "no-referrer" } }
        } else {
            match url.strip_prefix("att:") {
                Some(id) if use_context::<Pictures>().0 => {
                    rsx! { Picture { key: "{id}", id: id.to_owned(), name } }
                }
                _ => rsx! { span { class: "pill", "📎 {name}" } },
            }
        };
    }
    let ticked = matches!(nodes.first(), Some(Node::Check(..)));
    let inside = rsx! { Nodes { nodes, oncheck } };
    match kind {
        Kind::All => inside,
        Kind::Paragraph => rsx! { p { {inside} } },
        Kind::Heading(1) => rsx! { h1 { {inside} } },
        Kind::Heading(2) => rsx! { h2 { {inside} } },
        Kind::Heading(_) => rsx! { h3 { {inside} } },
        Kind::Quote => rsx! { blockquote { {inside} } },
        Kind::List(None) => rsx! { ul { {inside} } },
        Kind::List(Some(first)) => rsx! { ol { start: first as i64, {inside} } },
        Kind::Item => rsx! { li { class: if ticked { "ticked" }, {inside} } },
        Kind::Code => rsx! { pre { code { {inside} } } },
        Kind::Emphasis => rsx! { em { {inside} } },
        Kind::Strong => rsx! { strong { {inside} } },
        Kind::Struck => rsx! { del { {inside} } },
        Kind::Link(url) if is_safe(&url) => {
            rsx! { a { href: "{url}", target: "_blank", rel: "noopener noreferrer", {inside} } }
        }
        Kind::Link(_) | Kind::Image(_) => rsx! { span { {inside} } },
        Kind::Table => rsx! { table { tbody { {inside} } } },
        Kind::Row => rsx! { tr { {inside} } },
        Kind::Cell(true) => rsx! { th { {inside} } },
        Kind::Cell(false) => rsx! { td { {inside} } },
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_note() {
        let text = "# Başlık\nilk **kalın**\nikinci\n\n- [ ] süt\n- [x] ekmek\n\n<b>ham</b> [kötü](javascript:alert(1)) `kod`\n\n&nbsp;\n\n| a | b |\n|---|---|\n| 1 | 2 |";
        assert_eq!(
            plain(text),
            "Başlık\nilk kalın\nikinci\n☐ süt\n☑ ekmek\n<b>ham</b> kötü kod\n \na\nb\n1\n2"
        );
        assert_eq!(readable("a\n\n\n\nb"), "a\n\n&nbsp;\n\nb");
        assert_eq!(readable("a\n\nb"), "a\n\nb");
        let code = "```\na\n\n\n\nb\n```";
        assert_eq!(readable(code), code);
        // An empty line between two paragraphs is there to be seen.
        assert_eq!(read("a\n\n\n\nb").len(), 3);
        assert_eq!(plain("- a\n  - b\n- c"), "a\nb\nc");
        let all = read(text);
        assert!(matches!(&all[0], Node::Part(Kind::Heading(1), _)));
        let Node::Part(Kind::List(None), items) = &all[2] else {
            panic!("{all:?}")
        };
        let boxes: Vec<_> = items
            .iter()
            .map(|i| {
                if let Node::Part(_, n) = i {
                    n[0].clone()
                } else {
                    Node::Break
                }
            })
            .collect();
        assert_eq!(boxes, [Node::Check(0, false), Node::Check(1, true)]);
        assert!(is_safe("HTTPS://a.test") && !is_safe("javascript:x") && !is_safe("att:1"));
    }
}
