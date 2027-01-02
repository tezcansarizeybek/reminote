//! A note as it is written: lines with looks, and the tables, pictures and rules between them. Read from Markdown and
//! written back to it the way the web client's editor does (web/src/note-markdown.ts): one empty line is four line
//! breaks, each further one an `&nbsp;` of its own. What this cannot hold is kept as it is, as `Block::Source`.
use crate::markdown::readable;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const STRUCK: u8 = 4;
pub const CODE: u8 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub marks: u8,
    /// Its address is `Lines::links[link - 1]`; 0 for none.
    pub link: u16,
}
pub type Text = Vec<(char, Look)>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Plain,
    Heading(u8),
    Bullet,
    Number(u64),
    Check(bool),
    Quote,
    Code,
}
impl Kind {
    pub fn is_list(self) -> bool {
        matches!(self, Self::Bullet | Self::Number(_) | Self::Check(_))
    }
    /// The same button makes both.
    pub fn is_like(self, other: Self) -> bool {
        match (self, other) {
            (Self::Heading(a), Self::Heading(b)) => a == b,
            _ => std::mem::discriminant(&self) == std::mem::discriminant(&other),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub kind: Kind,
    /// How deep in lists
    pub depth: u8,
    /// A line break, not a new paragraph, parts it from the one before.
    pub joined: bool,
    /// The language of code, on its first line
    pub language: String,
    pub text: Text,
}
impl Line {
    /// What stands before its text on the screen.
    pub fn sign(&self) -> String {
        let deep = "\u{2003}".repeat(self.depth.into());
        match self.kind {
            Kind::Bullet => format!("{deep}{}\u{2002}", ["•", "◦", "▪"][self.depth as usize % 3]),
            Kind::Number(n) => format!("{deep}{n}.\u{2002}"),
            Kind::Check(false) => format!("{deep}☐\u{2002}"),
            Kind::Check(true) => format!("{deep}☑\u{2002}"),
            Kind::Quote => "▎\u{2002}".into(),
            _ => String::new(),
        }
    }
    fn is_blank(&self) -> bool {
        self.kind == Kind::Plain && self.text.is_empty()
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines {
    pub lines: Vec<Line>,
    pub links: Vec<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Lines(Lines),
    /// Rows of cells, the first one the head, and how the columns stand
    Table(Vec<Vec<Lines>>, Vec<u8>),
    Picture {
        name: String,
        address: String,
        title: String,
    },
    Rule,
    Source(String),
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}
/// Reads the inside of a part of the text; None when something in it has no place here.
struct Reader<'a> {
    events: Vec<(Event<'a>, Range<usize>)>,
    at: usize,
    links: Vec<String>,
}
impl<'a> Reader<'a> {
    fn next(&mut self) -> Option<Event<'a>> {
        self.at += 1;
        self.events.get(self.at - 1).map(|e| e.0.clone())
    }
    fn peek(&self) -> Option<&Event<'a>> {
        self.events.get(self.at).map(|e| &e.0)
    }
    /// Text up to an event that is none of text; a line for every break.
    fn inline(&mut self) -> Option<Vec<Text>> {
        let (mut lines, mut look, mut links) = (vec![Text::new()], Look::default(), vec![]);
        while let Some(event) = self.peek().cloned() {
            let last = lines.last_mut()?;
            match event {
                Event::Text(s) => last.extend(s.chars().filter(|c| *c != '\n').map(|c| (c, look))),
                Event::Code(s) => last.extend(s.chars().map(|c| {
                    let marks = look.marks | CODE;
                    (c, Look { marks, ..look })
                })),
                Event::SoftBreak | Event::HardBreak => lines.push(vec![]),
                Event::Start(Tag::Strong) => look.marks |= BOLD,
                Event::End(TagEnd::Strong) => look.marks &= !BOLD,
                Event::Start(Tag::Emphasis) => look.marks |= ITALIC,
                Event::End(TagEnd::Emphasis) => look.marks &= !ITALIC,
                Event::Start(Tag::Strikethrough) => look.marks |= STRUCK,
                Event::End(TagEnd::Strikethrough) => look.marks &= !STRUCK,
                Event::Start(Tag::Link { dest_url, .. }) => {
                    links.push(look.link);
                    self.links.push(dest_url.into_string());
                    look.link = self.links.len().try_into().ok()?;
                }
                Event::End(TagEnd::Link) => look.link = links.pop()?,
                Event::Start(Tag::Image { .. })
                | Event::InlineHtml(_)
                | Event::FootnoteReference(_) => return None,
                _ => break,
            }
            self.at += 1;
        }
        Some(lines)
    }
    fn lines(&mut self, kind: Kind, depth: u8) -> Option<Vec<Line>> {
        let mut out = vec![];
        for (i, text) in self.inline()?.into_iter().enumerate() {
            out.push(Line {
                kind: if i == 0 || kind == Kind::Quote {
                    kind
                } else {
                    Kind::Plain
                },
                depth,
                joined: i > 0,
                text,
                ..Line::default()
            });
        }
        // A heading or an item has no second line here.
        (out.len() == 1 || matches!(kind, Kind::Plain | Kind::Quote)).then_some(out)
    }
    fn list(&mut self, mut number: Option<u64>, depth: u8) -> Option<Vec<Line>> {
        let mut out: Vec<Line> = vec![];
        loop {
            match self.next()? {
                Event::Start(Tag::Item) => {
                    let mut kind = match &mut number {
                        Some(n) => {
                            *n += 1;
                            Kind::Number(*n - 1)
                        }
                        None => Kind::Bullet,
                    };
                    let loose = matches!(self.peek(), Some(Event::Start(Tag::Paragraph)));
                    self.at += usize::from(loose);
                    if let Some(Event::TaskListMarker(on)) = self.peek() {
                        // A numbered box is neither here.
                        kind = (kind == Kind::Bullet).then_some(Kind::Check(*on))?;
                        self.at += 1;
                    }
                    let mut line = self.lines(kind, depth)?;
                    let first = line.first_mut()?;
                    while first.text.first().is_some_and(|c| c.0 == ' ') {
                        first.text.remove(0);
                    }
                    out.extend(line);
                    if loose {
                        matches!(self.next()?, Event::End(TagEnd::Paragraph)).then_some(())?;
                    }
                    loop {
                        match self.next()? {
                            Event::End(TagEnd::Item) => break,
                            Event::Start(Tag::List(first)) => {
                                out.extend(self.list(first, depth + 1)?);
                            }
                            // An empty paragraph between items ended up in the one before.
                            Event::Start(Tag::Paragraph) => {
                                let text = self.inline()?;
                                let blank = text.iter().flatten().all(|c| c.0 == '\u{a0}');
                                (blank && matches!(self.next()?, Event::End(TagEnd::Paragraph)))
                                    .then_some(())?;
                                out.push(Line::default());
                            }
                            _ => return None,
                        }
                    }
                }
                Event::End(TagEnd::List(_)) => return Some(out),
                _ => return None,
            }
        }
    }
    fn part(&mut self, source: &str) -> Option<Vec<Block>> {
        let lines = match self.next()? {
            Event::Rule => return Some(vec![Block::Rule]),
            Event::Start(Tag::Paragraph) => {
                if matches!(self.peek(), Some(Event::Start(Tag::Image { .. }))) {
                    return self.pictures();
                }
                let mut lines = self.lines(Kind::Plain, 0)?;
                if let [one] = &mut lines[..]
                    && one.text.iter().all(|c| c.0 == '\u{a0}')
                {
                    one.text.clear();
                }
                lines
            }
            Event::Start(Tag::Heading { level, .. }) => {
                self.lines(Kind::Heading((level as u8).min(3)), 0)?
            }
            Event::Start(Tag::List(first)) => self.list(first, 0)?,
            Event::Start(Tag::BlockQuote(_)) => {
                let mut out = vec![];
                while matches!(self.peek()?, Event::Start(Tag::Paragraph)) {
                    self.at += 1;
                    out.extend(self.lines(Kind::Quote, 0)?);
                    matches!(self.next()?, Event::End(TagEnd::Paragraph)).then_some(())?;
                }
                matches!(self.peek()?, Event::End(TagEnd::BlockQuote(_))).then_some(())?;
                out
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let mut code = String::new();
                while let Some(Event::Text(s)) = self.peek() {
                    code += s;
                    self.at += 1;
                }
                let language = match kind {
                    CodeBlockKind::Fenced(l) => l.into_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let code = code.strip_suffix('\n').unwrap_or(&code);
                let line = |(i, l): (usize, &str)| Line {
                    kind: Kind::Code,
                    joined: i > 0,
                    language: if i == 0 {
                        language.clone()
                    } else {
                        String::new()
                    },
                    text: l.chars().map(|c| (c, Look::default())).collect(),
                    ..Line::default()
                };
                code.split('\n').enumerate().map(line).collect()
            }
            Event::Start(Tag::Table(columns)) => return self.table(&columns),
            _ => return None,
        };
        let _ = source;
        Some(vec![Block::Lines(Lines {
            lines,
            links: std::mem::take(&mut self.links),
        })])
    }
    /// A paragraph of pictures alone
    fn pictures(&mut self) -> Option<Vec<Block>> {
        let mut out = vec![];
        loop {
            match self.next()? {
                Event::Start(Tag::Image {
                    dest_url, title, ..
                }) => {
                    let mut name = String::new();
                    loop {
                        match self.next()? {
                            Event::Text(s) => name += &s,
                            Event::End(TagEnd::Image) => break,
                            _ => return None,
                        }
                    }
                    out.push(Block::Picture {
                        name,
                        address: dest_url.into_string(),
                        title: title.into_string(),
                    });
                }
                Event::SoftBreak | Event::HardBreak => {}
                Event::Text(s) if s.trim().is_empty() => {}
                Event::End(TagEnd::Paragraph) => return Some(out),
                _ => return None,
            }
        }
    }
    fn table(&mut self, columns: &[Alignment]) -> Option<Vec<Block>> {
        let columns = columns.iter().map(|a| *a as u8).collect();
        let mut rows = vec![];
        loop {
            match self.next()? {
                Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(vec![]),
                Event::Start(Tag::TableCell) => {
                    let text = self.inline()?;
                    let [text] = <[Text; 1]>::try_from(text).ok()?;
                    rows.last_mut()?.push(Lines {
                        lines: vec![Line {
                            text,
                            ..Line::default()
                        }],
                        links: std::mem::take(&mut self.links),
                    });
                }
                Event::End(TagEnd::Table) => return Some(vec![Block::Table(rows, columns)]),
                Event::End(TagEnd::TableHead | TagEnd::TableRow | TagEnd::TableCell) => {}
                _ => return None,
            }
        }
    }
}
impl Lines {
    /// Puts other lines behind these.
    fn join(&mut self, mut more: Lines) {
        let n = self.links.len() as u16;
        for c in more.lines.iter_mut().flat_map(|l| &mut l.text) {
            if c.1.link > 0 {
                c.1.link += n;
            }
        }
        self.lines.append(&mut more.lines);
        self.links.append(&mut more.links);
    }
    pub fn link(&mut self, address: &str) -> u16 {
        let found = self.links.iter().position(|l| l == address);
        let i = found.unwrap_or_else(|| {
            self.links.push(address.into());
            self.links.len() - 1
        });
        (i + 1).try_into().unwrap_or(0)
    }
    /// Counts the numbers again. A list begins with the number it has.
    pub fn count(&mut self) {
        let mut open: Vec<Option<u64>> = vec![];
        for line in &mut self.lines {
            if !line.kind.is_list() {
                line.depth = 0;
                open.clear();
                continue;
            }
            // Only one deeper than the item it belongs to
            line.depth = line.depth.min(open.len() as u8).min(8);
            open.truncate(line.depth as usize + 1);
            if open.len() <= line.depth as usize {
                open.push(None);
            }
            let here = open.last_mut();
            if let (Kind::Number(n), Some(here)) = (&mut line.kind, here) {
                *n = here.map_or(*n, |b| b + 1);
                *here = Some(*n);
            } else if let Some(here) = open.last_mut() {
                *here = None;
            }
        }
    }
    /// What the screen shows.
    pub fn shown(&self) -> String {
        let lines = self
            .lines
            .iter()
            .map(|l| l.sign() + &l.text.iter().map(|c| c.0).collect::<String>());
        lines.collect::<Vec<_>>().join("\n")
    }
}

/// Parts of the text with the same look follow each other; opens and closes the marks between them.
fn inline(text: &[(char, Look)], links: &[String]) -> String {
    const SIGNS: [(u8, &str); 3] = [(BOLD, "**"), (ITALIC, "*"), (STRUCK, "~~")];
    // A mark begins and ends at a letter: spaces at its ends would make it none.
    let mut text = text.to_vec();
    for (bit, _) in SIGNS {
        for i in 0..text.len() {
            let on = |j: Option<&(char, Look)>| j.is_some_and(|c| c.1.marks & bit > 0);
            let edge = (i == 0 || !on(text.get(i.wrapping_sub(1)))) || !on(text.get(i + 1));
            if on(text.get(i)) && text[i].0.is_whitespace() && edge {
                text[i].1.marks &= !bit;
                // Further ones before it are at the end now.
                for j in (0..i).rev() {
                    if !text[j].0.is_whitespace() {
                        break;
                    }
                    text[j].1.marks &= !bit;
                }
            }
        }
    }
    let (mut out, mut open) = (String::new(), vec![]);
    let (mut link, mut at) = (0, 0);
    while at < text.len() {
        let look = text[at].1;
        let end = at + text[at..].iter().take_while(|c| c.1 == look).count();
        if look.link != link {
            while let Some((_, sign)) = open.pop() {
                out += sign;
            }
            close(&mut out, link, links);
            link = look.link;
            if link > 0 {
                out.push('[');
            }
        }
        while open.iter().any(|(bit, _)| look.marks & bit == 0) {
            out += open.pop().map_or("", |o: (u8, &str)| o.1);
        }
        for (bit, sign) in SIGNS {
            if look.marks & bit > 0 && !open.iter().any(|o| o.0 == bit) {
                out += sign;
                open.push((bit, sign));
            }
        }
        let run: String = text[at..end].iter().map(|c| c.0).collect();
        if look.marks & CODE > 0 {
            let ticks = "`".repeat(if run.contains('`') { 2 } else { 1 });
            let room = if run.starts_with('`') || run.ends_with('`') {
                " "
            } else {
                ""
            };
            out += &format!("{ticks}{room}{run}{room}{ticks}");
        } else {
            let all: Vec<char> = text.iter().map(|c| c.0).collect();
            for i in at..end {
                if means_something(&all, i) {
                    out.push('\\');
                }
                out.push(all[i]);
            }
        }
        at = end;
    }
    while let Some((_, sign)) = open.pop() {
        out += sign;
    }
    close(&mut out, link, links);
    out
}
fn close(out: &mut String, link: u16, links: &[String]) {
    if let Some(address) = (link as usize).checked_sub(1).and_then(|i| links.get(i)) {
        let bare = !address.contains([' ', '(', ')', '<', '>']) && !address.is_empty();
        *out += &if bare {
            format!("]({address})")
        } else {
            format!("](<{}>)", address.replace(['<', '>', '\n'], ""))
        };
    }
}
/// A letter that Markdown would take for a sign.
fn means_something(text: &[char], i: usize) -> bool {
    let (before, after) = (i.checked_sub(1).map(|i| text[i]), text.get(i + 1).copied());
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    match text[i] {
        '\\' => after.is_some_and(|c| c.is_ascii_punctuation()) || after.is_none(),
        '*' | '`' | '[' | ']' => true,
        '_' => !(word(before) && word(after)),
        '~' => before == Some('~') || after == Some('~'),
        '<' => after.is_some_and(|c| c.is_ascii_alphabetic() || "/!?".contains(c)),
        '&' => {
            let rest: String = text[i + 1..].iter().take(12).collect();
            rest.split_once(';')
                .is_some_and(|(n, _)| !n.is_empty() && !n.contains(' '))
        }
        _ => false,
    }
}
/// Text that would begin something else at the start of a line
fn start(text: String) -> String {
    let inner = text.trim_start_matches(' ');
    let digits = inner.bytes().take_while(u8::is_ascii_digit).count();
    let ends = |rest: &str| rest.is_empty() || rest.starts_with(' ');
    let hashes = inner.bytes().take_while(|b| *b == b'#').count();
    let only = |c: char| inner.len() >= 2 && inner.trim_end().chars().all(|x| x == c || x == ' ');
    if digits > 0
        && digits < 10
        && inner[digits..].starts_with(['.', ')'])
        && ends(&inner[digits + 1..])
    {
        return format!("{}\\{}", &inner[..digits], &inner[digits..]);
    }
    let sign = (1..=6).contains(&hashes) && ends(&inner[hashes..])
        || inner.starts_with('>')
        || (inner.starts_with(['-', '+']) && ends(&inner[1..]))
        || only('-')
        || only('=')
        || inner.starts_with("~~~")
        || inner.starts_with('|');
    if sign {
        format!("\\{inner}")
    } else {
        inner.into()
    }
}
/// Markdown of lines, without the empty ones at both ends.
fn write_lines(all: &Lines, edges: (bool, bool)) -> String {
    let mut lines = &all.lines[..];
    while edges.0 && lines.first().is_some_and(Line::is_blank) {
        lines = &lines[1..];
    }
    while edges.1 && lines.last().is_some_and(Line::is_blank) {
        lines = &lines[..lines.len() - 1];
    }
    let mut out = String::new();
    // How wide the signs of the items around are
    let mut deep: Vec<usize> = vec![];
    for (i, line) in lines.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| &lines[i]);
        let text = inline(&line.text, &all.links);
        let numbered = |l: &Line| matches!(l.kind, Kind::Number(_));
        // Lists of another kind stand apart, and only a first item may follow text directly.
        let same = line.kind.is_list() && {
            let list = lines[..i].iter().rev().take_while(|l| l.kind.is_list());
            match list.into_iter().find(|l| l.depth <= line.depth) {
                Some(l) if l.depth == line.depth => numbered(l) == numbered(line),
                Some(_) => matches!(line.kind, Kind::Number(1) | Kind::Bullet | Kind::Check(_)),
                None => false,
            }
        };
        let code = |l: Option<&Line>| l.is_some_and(|l| l.kind == Kind::Code);
        let code_goes_on = code(before) && line.kind == Kind::Code && line.joined;
        let joined = line.joined
            && before.is_some_and(|b| {
                b.kind.is_like(line.kind) && !b.text.is_empty() && !line.text.is_empty()
            })
            && matches!(line.kind, Kind::Plain | Kind::Quote);
        if code(before) && !code_goes_on {
            out += "\n```";
        }
        if i > 0 {
            out += if code_goes_on || same {
                "\n"
            } else if joined {
                "  \n"
            } else if line.kind == Kind::Quote && before.is_some_and(|b| b.kind == Kind::Quote) {
                "\n>\n"
            } else {
                "\n\n"
            };
        }
        if line.kind.is_list() {
            deep.truncate(line.depth.into());
            out += &" ".repeat(deep.iter().sum());
        } else {
            deep.clear();
        }
        match line.kind {
            // The second empty one in a row, and one that nothing stands before, say so themselves.
            Kind::Plain if line.text.is_empty() => {
                if before.is_none_or(Line::is_blank) {
                    out += "&nbsp;";
                }
            }
            Kind::Plain => out += &start(text),
            Kind::Heading(n) => out += &format!("{} {text}", "#".repeat(n.into())),
            Kind::Bullet => out += &format!("- {text}"),
            Kind::Check(on) => out += &format!("- [{}] {text}", if on { 'x' } else { ' ' }),
            Kind::Number(n) => out += &format!("{n}. {text}"),
            Kind::Quote => out += &format!("> {text}"),
            Kind::Code => {
                if !code_goes_on {
                    out += &format!("```{}\n", line.language);
                }
                out.extend(line.text.iter().map(|c| c.0));
            }
        }
        if line.kind.is_list() {
            deep.push(match line.kind {
                Kind::Number(n) => n.to_string().len() + 2,
                _ => 2,
            });
        }
    }
    if lines.last().is_some_and(|l| l.kind == Kind::Code) {
        out += "\n```";
    }
    out
}

pub fn read(text: &str) -> Vec<Block> {
    let text = readable(text.trim_matches('\n'));
    let mut out: Vec<Block> = vec![];
    let (mut depth, mut from, mut events) = (0, 0, vec![]);
    for (event, range) in Parser::new_ext(&text, options()).into_offset_iter() {
        if depth == 0 {
            from = range.start;
        }
        match &event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        events.push((event, range.clone()));
        if depth > 0 {
            continue;
        }
        let source = text[from..range.end.max(from)].trim_end_matches('\n');
        let mut reader = Reader {
            events: std::mem::take(&mut events),
            at: 0,
            links: vec![],
        };
        let read = reader.part(source).filter(|b| keeps(b, source));
        for block in read.unwrap_or_else(|| vec![Block::Source(source.into())]) {
            match (out.last_mut(), block) {
                (Some(Block::Lines(last)), Block::Lines(more)) => last.join(more),
                (_, block) => out.push(block),
            }
        }
    }
    for block in &mut out {
        if let Block::Lines(lines) = block {
            lines.count();
        }
    }
    settle(&mut out);
    out
}
/// Written back it must say the same.
fn keeps(blocks: &[Block], source: &str) -> bool {
    let all = |text: &str| -> Vec<String> {
        let (mut out, mut words) = (vec![], String::new());
        for e in Parser::new_ext(&readable(text), options()) {
            match e {
                Event::Text(s) => words += &s,
                // Whether a list is loose, or an address has a name, is not shown.
                Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => {}
                Event::Start(Tag::Heading { level, .. }) => {
                    out.push(std::mem::take(&mut words));
                    out.push(format!("h{}", (level as u8).min(3)));
                }
                Event::End(TagEnd::Heading(_)) => out.push(std::mem::take(&mut words)),
                Event::Start(Tag::Link { dest_url, .. }) => {
                    out.push(std::mem::take(&mut words));
                    out.push(dest_url.into_string());
                }
                Event::Start(Tag::CodeBlock(_)) => out.push(std::mem::take(&mut words)),
                Event::SoftBreak | Event::HardBreak => {
                    out.push(std::mem::take(&mut words));
                    out.push("br".into());
                }
                e => {
                    out.push(std::mem::take(&mut words));
                    out.push(format!("{e:?}"));
                }
            }
        }
        out.push(words);
        let mut out: Vec<String> = out.iter().map(|s| s.trim().to_owned()).collect();
        out.retain(|s| !s.is_empty());
        out
    };
    all(source) == all(&write(blocks))
}
/// There are always lines to write in: first, last, and between two others.
pub fn settle(blocks: &mut Vec<Block>) {
    let empty = || {
        Block::Lines(Lines {
            lines: vec![Line::default()],
            links: vec![],
        })
    };
    let mut i = 0;
    while i <= blocks.len() {
        let is = |b: Option<&Block>| matches!(b, Some(Block::Lines(_)));
        if !is(blocks.get(i)) && (i == 0 || !is(blocks.get(i - 1))) {
            blocks.insert(i, empty());
        } else if i > 0 && is(blocks.get(i)) && is(blocks.get(i - 1)) {
            if let Block::Lines(more) = blocks.remove(i)
                && let Block::Lines(last) = &mut blocks[i - 1]
            {
                last.join(more);
                last.count();
            }
            continue;
        }
        i += 1;
    }
}
pub fn write(blocks: &[Block]) -> String {
    let mut out: Vec<String> = vec![];
    for (i, block) in blocks.iter().enumerate() {
        out.push(match block {
            Block::Lines(lines) => write_lines(lines, (true, true)),
            Block::Rule => "---".into(),
            Block::Source(s) => s.clone(),
            Block::Picture {
                name,
                address,
                title,
            } => {
                let title = if title.is_empty() {
                    String::new()
                } else {
                    format!(" \"{}\"", title.replace('"', "'"))
                };
                format!(
                    "![{}]({address}{title})",
                    name.replace(['[', ']', '\\'], " ")
                )
            }
            Block::Table(rows, columns) => {
                let cell = |c: &Lines| {
                    let text = c.lines.first().map(|l| inline(&l.text, &c.links));
                    text.unwrap_or_default().replace('|', "\\|")
                };
                let row = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
                let mut lines: Vec<String> = rows
                    .iter()
                    .map(|r| row(r.iter().map(cell).collect()))
                    .collect();
                let stands = |i: usize| match columns.get(i) {
                    Some(1) => ":---",
                    Some(2) => ":---:",
                    Some(3) => "---:",
                    _ => "---",
                };
                let wide = rows.first().map_or(0, Vec::len);
                lines.insert(
                    1.min(lines.len()),
                    row((0..wide).map(|i| stands(i).into()).collect()),
                );
                lines.join("\n")
            }
        });
        let _ = i;
    }
    out.retain(|s| !s.is_empty());
    out.join("\n\n")
}
#[cfg(test)]
mod tests {
    use super::*;
    fn back(text: &str) -> String {
        write(&read(text))
    }
    #[test]
    fn says_the_same_again() {
        for text in [
            "bir",
            "bir\n\niki",
            // One and two empty lines
            "bir\n\n\n\niki",
            "bir\n\n\n\n&nbsp;\n\niki",
            "# Başlık\n\nmetin **kalın** ve *eğik* ~~yok~~ `kod`",
            "- a\n- b\n  - c\n  - d\n- e",
            "- [ ] süt\n- [x] ekmek\n  - [ ] tam buğday",
            "1. a\n2. b\n   - c\n3. d",
            "> alıntı\n>\n> ikinci",
            "bir  \niki",
            "```rust\nfn a() {}\n\n  b\n```",
            "[ad](https://a.test) ve [**kalın** ad](https://b.test/x?y=1)",
            "| a | b |\n| --- | ---: |\n| 1 | **2** |",
            "önce\n\n![resim](att:12 \"audio\")\n\nsonra",
            "a\n\n---\n\nb",
            "***ikisi** biri*",
        ] {
            assert_eq!(back(text), text, "{:?}", read(text));
        }
    }
    #[test]
    fn what_it_cannot_hold_stays() {
        for text in [
            "<div>ham</div>",
            "- a\n\n  ikinci paragraf",
            "metin ![x](https://a.test/b.png) içinde",
            "> - liste",
        ] {
            assert!(
                read(text).iter().any(|b| matches!(b, Block::Source(_))),
                "{text}"
            );
            assert_eq!(back(text), text);
        }
        assert_eq!(back("bir\niki"), "bir  \niki");
    }
    #[test]
    fn signs_in_the_text_stay_text() {
        let plain = |text: &str| {
            write(&[Block::Lines(Lines {
                lines: vec![Line {
                    text: text.chars().map(|c| (c, Look::default())).collect(),
                    ..Line::default()
                }],
                links: vec![],
            })])
        };
        for text in [
            "- a",
            "1. a",
            "# a",
            "**a**",
            "a_b_c",
            "[x](y)",
            "> a",
            "a < b && c",
            "---",
            "| a |",
            "2 * 3",
        ] {
            let all = read(&plain(text));
            let Block::Lines(l) = &all[0] else {
                panic!("{all:?}")
            };
            assert_eq!(
                (l.shown().as_str(), l.lines[0].kind),
                (text, Kind::Plain),
                "{}",
                plain(text)
            );
        }
        assert_eq!(plain("a_b_c"), "a_b_c");
    }
    #[test]
    fn empty_lines_are_seen() {
        let all = read("a\n\n\n\n&nbsp;\n\nb");
        let Block::Lines(l) = &all[0] else { panic!() };
        assert_eq!(l.shown(), "a\n\n\nb");
    }
    #[test]
    fn spaces_at_the_ends_of_marks() {
        let bold = |c: char| {
            (
                c,
                Look {
                    marks: BOLD,
                    link: 0,
                },
            )
        };
        let text: Text = " a b ".chars().map(bold).collect();
        assert_eq!(inline(&text, &[]), " **a b** ");
    }
}
