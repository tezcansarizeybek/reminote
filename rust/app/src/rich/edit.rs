//! What typing and the buttons do to lines. Places are characters of `Lines::shown`, signs and line ends included.
use super::model::{BOLD, CODE, ITALIC, Kind, Line, Lines, Look, STRUCK, Text};

pub type Selection = (usize, usize);

impl Lines {
    /// Where each line starts, its sign and its text with the end.
    fn starts(&self) -> Vec<(usize, usize, usize)> {
        let mut at = 0;
        let one = |l: &Line| {
            let (from, sign) = (at, l.sign().chars().count());
            at += sign + l.text.len() + 1;
            (from, from + sign, at - 1)
        };
        self.lines.iter().map(one).collect()
    }
    /// The line a place is in, and the letter of it; the first one for a place in the sign.
    fn place(&self, at: usize) -> (usize, usize) {
        let starts = self.starts();
        let i = starts.partition_point(|s| s.0 <= at).saturating_sub(1);
        let Some(&(_, text, end)) = starts.get(i) else {
            return (0, 0);
        };
        (i, at.clamp(text, end) - text)
    }
    fn at(&self, line: usize, letter: usize) -> usize {
        self.starts().get(line).map_or(0, |s| s.1 + letter)
    }
    pub fn end(&self) -> usize {
        self.starts().last().map_or(0, |s| s.2)
    }
    /// For the window's text area (rust/vendor/blitz-dom/src/rich.rs). The inks: quiet, link, struck, sign, code.
    pub fn looks(&self) -> String {
        let mut out = format!("n{}", self.end());
        let mut say = |what: &str, from: usize, to: usize| {
            if from < to {
                out += &format!(";{what},{from},{to}");
            }
        };
        for (line, (from, text, end)) in self.lines.iter().zip(self.starts()) {
            say("k3", from, text);
            match line.kind {
                Kind::Heading(n) => {
                    say(
                        ["z1.6", "z1.32", "z1.13"][(n as usize).clamp(1, 3) - 1],
                        from,
                        end,
                    );
                    say("b", from, end);
                }
                Kind::Check(on) => {
                    say("z1.18", from, text);
                    if on {
                        say("k2", text, end);
                    }
                }
                Kind::Quote => {
                    say("i", text, end);
                    say("k0", text, end);
                }
                Kind::Code => {
                    say("m", from, end);
                    say("z0.92", from, end);
                    say("k4", from, end);
                }
                _ => {}
            }
            let mut i = 0;
            while i < line.text.len() {
                let look = line.text[i].1;
                let n = line.text[i..].iter().take_while(|c| c.1 == look).count();
                let (a, b) = (text + i, text + i + n);
                for (bit, what) in [
                    (BOLD, "b"),
                    (ITALIC, "i"),
                    (CODE, "m"),
                    (CODE, "k4"),
                    (STRUCK, "k2"),
                ] {
                    if look.marks & bit > 0 {
                        say(what, a, b);
                    }
                }
                if look.link > 0 {
                    say("k1", a, b);
                }
                i += n;
            }
        }
        for (i, (line, (from, text, _))) in self.lines.iter().zip(self.starts()).enumerate() {
            let before = i.checked_sub(1).map(|i| self.lines[i].kind);
            let gap = match (before, line.kind) {
                (None, _) => "0",
                _ if line.joined => "0",
                (Some(b), k) if b.is_list() && k.is_list() => "0.22",
                (Some(Kind::Quote), Kind::Quote) => "0",
                (_, Kind::Heading(_)) => "0.9",
                _ => "0.55",
            };
            out += &format!(";p,{from},{text},{gap}");
        }
        out
    }
    /// The text was changed by typing, pasting or taking away: the same is done to the lines.
    pub fn typed(&mut self, now: &str, caret: usize, look: Option<Look>) {
        let (was, now): (Vec<char>, Vec<char>) =
            (self.shown().chars().collect(), now.chars().collect());
        // The caret stands behind what was written; what follows it is as before.
        let most = was.len().min(now.len());
        let behind = now.len() - caret.min(now.len());
        let same_end =
            behind <= was.len() && was[was.len() - behind..] == now[now.len() - behind..];
        let back = if same_end {
            behind
        } else {
            (0..most)
                .take_while(|i| was[was.len() - 1 - i] == now[now.len() - 1 - i])
                .count()
        };
        let front = (0..most - back.min(most))
            .take_while(|i| was[*i] == now[*i])
            .count();
        let (from, to) = (front, was.len() - back);
        let new: String = now[front..now.len() - back].iter().collect();
        self.replace(from, to, &new, look);
    }
    /// Plain text in place of what is there.
    pub fn replace(&mut self, from: usize, to: usize, new: &str, look: Option<Look>) -> usize {
        let starts = self.starts();
        let line_of = |at: usize| starts.partition_point(|s| s.0 <= at).saturating_sub(1);
        let (a, b) = (line_of(from), line_of(to));
        let (_, text_a, end_a) = starts[a];
        let (_, text_b, _) = starts[b];
        let look = look.unwrap_or_else(|| self.look_at(a, from.clamp(text_a, end_a) - text_a));
        let rest: Text = self.lines[b].text[to.clamp(text_b, starts[b].2) - text_b..].to_vec();
        let sign_hurt = to > from && from < text_a;
        if sign_hurt {
            // Whole lines taken away leave the one behind them as it is.
            let whole = from == starts[a].0 && a < b && to >= text_b;
            let kept = self.lines[b].clone();
            self.lines[a] = if whole {
                Line {
                    text: vec![],
                    ..kept
                }
            } else {
                Line::default()
            };
        }
        let keep = if sign_hurt {
            0
        } else {
            from.clamp(text_a, end_a) - text_a
        };
        self.lines[a].text.truncate(keep);
        self.lines.drain(a + 1..=b.max(a));
        let mut at = a;
        for (i, part) in new.replace("\r\n", "\n").split('\n').enumerate() {
            if i > 0 {
                let like = &self.lines[at];
                let code = like.kind == Kind::Code;
                let next = Line {
                    kind: if code || like.kind.is_list() {
                        like.kind
                    } else {
                        Kind::Plain
                    },
                    depth: like.depth,
                    joined: code,
                    ..Line::default()
                };
                at += 1;
                self.lines.insert(at, next);
            }
            let part = part.chars().filter(|c| !c.is_control() || *c == '\t');
            self.lines[at].text.extend(part.map(|c| (c, look)));
        }
        let end = self.lines[at].text.len();
        self.lines[at].text.extend(rest);
        self.count();
        self.at(at, end)
    }
    /// The look of a letter written here: that of the one before, but a link ends where it ends.
    fn look_at(&self, line: usize, letter: usize) -> Look {
        let text = &self.lines[line].text;
        let (before, after) = (
            letter.checked_sub(1).and_then(|i| text.get(i)),
            text.get(letter),
        );
        let mut look = before.or(after).map(|c| c.1).unwrap_or_default();
        if after.is_none_or(|c| c.1.link != look.link) || before.is_none() {
            look.link = 0;
        }
        look
    }
    /// Enter: what is selected then. `soft` only breaks the line.
    pub fn enter(&mut self, (from, to): Selection, soft: bool) -> usize {
        if from < to {
            self.replace(from, to, "", None);
        }
        let (i, letter) = self.place(from);
        let here = self.lines[i].clone();
        let ends = here.text.is_empty()
            && (here.kind.is_list()
                || here.kind == Kind::Quote
                || (here.kind == Kind::Code && i + 1 == self.lines.len() && here.joined));
        if ends {
            // An item with nothing in it goes one list out, or ends the list.
            if here.depth > 0 {
                self.lines[i].depth -= 1;
            } else {
                self.lines[i] = Line::default();
            }
            self.count();
            return self.at(i, 0);
        }
        let rest = self.lines[i].text.split_off(letter);
        let next = Line {
            kind: match here.kind {
                Kind::Check(_) => Kind::Check(false),
                // Before a heading it makes room for it.
                Kind::Heading(n) if letter == 0 && !rest.is_empty() => Kind::Heading(n),
                Kind::Heading(_) => Kind::Plain,
                k => k,
            },
            depth: here.depth,
            joined: here.kind == Kind::Code
                || (soft && matches!(here.kind, Kind::Plain | Kind::Quote)),
            text: rest,
            ..Line::default()
        };
        if matches!(here.kind, Kind::Heading(_)) && letter == 0 && next.kind == here.kind {
            self.lines[i].kind = Kind::Plain;
        }
        self.lines.insert(i + 1, next);
        self.count();
        self.at(i + 1, 0)
    }
    /// Backspace at the start of a line takes its sign first; None when it takes a letter as always.
    pub fn back(&mut self, (from, to): Selection) -> Option<usize> {
        let (i, letter) = self.place(from);
        if from != to || letter > 0 {
            return None;
        }
        let line = &mut self.lines[i];
        if line.depth > 0 {
            line.depth -= 1;
        } else if line.kind != Kind::Plain {
            line.kind = Kind::Plain;
        } else if i > 0 {
            let text = std::mem::take(&mut line.text);
            self.lines.remove(i);
            let end = self.lines[i - 1].text.len();
            self.lines[i - 1].text.extend(text);
            self.count();
            return Some(self.at(i - 1, end));
        } else {
            return None;
        }
        self.count();
        Some(self.at(i, 0))
    }
    /// An item goes one list deeper or out. None when nothing here is in a list.
    pub fn tab(&mut self, (from, to): Selection, out: bool) -> Option<Selection> {
        let (a, b) = (self.place(from), self.place(to));
        let items = self.lines[a.0..=b.0]
            .iter_mut()
            .filter(|l| l.kind.is_list());
        let mut any = false;
        for line in items {
            any = true;
            line.depth = if out {
                line.depth.saturating_sub(1)
            } else {
                line.depth + 1
            };
        }
        self.count();
        any.then(|| (self.at(a.0, a.1), self.at(b.0, b.1)))
    }
    /// A space behind "-", "1.", "#" and the like at the start of a line makes it what they stand for.
    pub fn space(&mut self, (from, to): Selection) -> Option<usize> {
        let (i, letter) = self.place(from);
        let line = self
            .lines
            .get(i)
            .filter(|l| from == to && l.kind != Kind::Code)?;
        let sign: String = line.text[..letter].iter().map(|c| c.0).collect();
        let kind = match sign.as_str() {
            "[]" | "[ ]" if matches!(line.kind, Kind::Plain | Kind::Bullet) => Kind::Check(false),
            "[x]" | "[X]" if matches!(line.kind, Kind::Plain | Kind::Bullet) => Kind::Check(true),
            _ if line.kind != Kind::Plain => return None,
            "-" | "*" | "+" => Kind::Bullet,
            "#" => Kind::Heading(1),
            "##" => Kind::Heading(2),
            "###" => Kind::Heading(3),
            ">" => Kind::Quote,
            "```" => Kind::Code,
            s => Kind::Number(
                s.strip_suffix(['.', ')'])?
                    .parse()
                    .ok()
                    .filter(|n| *n < 1000)?,
            ),
        };
        self.lines[i].text.drain(..letter);
        self.lines[i].kind = kind;
        self.count();
        Some(self.at(i, 0))
    }
    fn letters(&mut self, (from, to): Selection) -> Vec<&mut (char, Look)> {
        let starts = self.starts();
        let inside = |s: &(usize, usize, usize)| (from.max(s.1), to.min(s.2), s.1);
        self.lines
            .iter_mut()
            .zip(starts)
            .filter(|(l, _)| l.kind != Kind::Code)
            .flat_map(|(l, s)| {
                let (a, b, start) = inside(&s);
                if a < b {
                    l.text[a - start..b - start].iter_mut()
                } else {
                    [].iter_mut()
                }
            })
            .collect()
    }
    /// A mark on all that is selected, or off when all of it has it.
    pub fn mark(&mut self, at: Selection, bit: u8) {
        let mut all = self.letters(at);
        let on = !all.iter().all(|c| c.1.marks & bit > 0);
        for c in &mut all {
            c.1.marks = if on {
                c.1.marks | bit
            } else {
                c.1.marks & !bit
            };
        }
    }
    /// No address takes the link away. Without a selection the link the caret stands in is meant.
    pub fn set_link(&mut self, at: Selection, address: &str) {
        let link = if address.is_empty() {
            0
        } else {
            self.link(address)
        };
        let at = if at.0 < at.1 { at } else { self.around(at.0) };
        for c in self.letters(at) {
            c.1.link = link;
        }
    }
    fn around(&self, at: usize) -> Selection {
        let (i, letter) = self.place(at);
        let text = &self.lines[i].text;
        let link = |n: usize| text.get(n).map_or(0, |c| c.1.link);
        let here = link(letter).max(letter.checked_sub(1).map_or(0, link));
        if here == 0 {
            return (at, at);
        }
        let from = (0..letter).rev().take_while(|n| link(*n) == here).count();
        let to = (letter..text.len())
            .take_while(|n| link(*n) == here)
            .count();
        (at - from, at + to)
    }
    pub fn address(&self, at: Selection) -> Option<&str> {
        let (i, letter) = self.place(at.0);
        let text = &self.lines.get(i)?.text;
        let link = |n: usize| text.get(n).map_or(0, |c| c.1.link);
        let here = link(letter).max(letter.checked_sub(1).map_or(0, link));
        self.links
            .get((here as usize).checked_sub(1)?)
            .map(String::as_str)
    }
    /// The lines of the selection become this, or plain again when they all are.
    pub fn make(&mut self, (from, to): Selection, kind: Kind) -> Selection {
        let (a, b) = (self.place(from), self.place(to));
        let lines = &mut self.lines[a.0..=b.0];
        let kind = if lines.iter().all(|l| l.kind.is_like(kind)) {
            Kind::Plain
        } else {
            kind
        };
        for (i, line) in lines.iter_mut().enumerate() {
            line.kind = kind;
            line.joined = kind == Kind::Code && i > 0;
            if kind == Kind::Code {
                line.text.iter_mut().for_each(|c| c.1 = Look::default());
            }
        }
        self.count();
        (self.at(a.0, a.1), self.at(b.0, b.1))
    }
    /// The box that was pressed, if it was one.
    pub fn tick(&mut self, at: usize) -> bool {
        let starts = self.starts();
        let i = starts.partition_point(|s| s.0 <= at).saturating_sub(1);
        match (starts.get(i), self.lines.get_mut(i)) {
            (
                Some(s),
                Some(Line {
                    kind: Kind::Check(on),
                    ..
                }),
            ) if at < s.1 => {
                *on = !*on;
                true
            }
            _ => false,
        }
    }
    /// What the buttons show as pressed.
    pub fn state(&self, at: Selection, next: Option<u8>) -> Vec<&'static str> {
        let (i, letter) = self.place(at.0);
        let Some(line) = self.lines.get(i) else {
            return vec![];
        };
        let marks = next.unwrap_or_else(|| {
            let i = if at.0 < at.1 {
                Some(letter)
            } else {
                letter.checked_sub(1)
            };
            i.and_then(|i| line.text.get(i))
                .or(line.text.first())
                .map_or(0, |c| c.1.marks)
        });
        let mut on: Vec<&str> = [
            (BOLD, "bold"),
            (ITALIC, "italic"),
            (STRUCK, "strike"),
            (CODE, "code"),
        ]
        .into_iter()
        .filter(|m| marks & m.0 > 0)
        .map(|m| m.1)
        .collect();
        match line.kind {
            Kind::Plain => {}
            Kind::Heading(1) => on.push("h1"),
            Kind::Heading(_) => on.push("h2"),
            Kind::Bullet => on.push("bullet"),
            Kind::Number(_) => on.push("number"),
            Kind::Check(_) => on.push("check"),
            Kind::Quote => on.push("quote"),
            Kind::Code => on.push("block"),
        }
        if self.address(at).is_some() {
            on.push("link");
        }
        on
    }
    /// The lines up to the one a place is in, and the others.
    pub fn split(mut self, at: usize) -> (Self, Self) {
        let (i, _) = self.place(at);
        let rest = self.lines.split_off((i + 1).min(self.lines.len()));
        let links = self.links.clone();
        (self, Self { lines: rest, links })
    }
}
#[cfg(test)]
mod tests {
    use super::super::model::{Block, read, write};
    use super::*;
    fn lines(text: &str) -> Lines {
        match read(text).remove(0) {
            Block::Lines(l) => l,
            b => panic!("{b:?}"),
        }
    }
    fn said(l: &Lines) -> String {
        write(&[Block::Lines(l.clone())])
    }
    /// Types letter by letter, as the text area reports it.
    fn write_in(l: &mut Lines, mut at: usize, text: &str) -> usize {
        for c in text.chars() {
            if c == '\n' {
                at = l.enter((at, at), false);
                continue;
            }
            if c == ' '
                && let Some(to) = l.space((at, at))
            {
                at = to;
                continue;
            }
            let mut now: Vec<char> = l.shown().chars().collect();
            now.insert(at, c);
            at += 1;
            l.typed(&now.into_iter().collect::<String>(), at, None);
        }
        at
    }
    #[test]
    fn a_note_from_nothing() {
        let mut l = lines("");
        write_in(
            &mut l,
            0,
            "# Plan\nilk satır\n- süt\nekmek\n\n[] bilet\notel\n\n1. bir\niki\n\nson",
        );
        assert_eq!(
            said(&l),
            "# Plan\n\nilk satır\n\n- süt\n- ekmek\n- [ ] bilet\n- [ ] otel\n\n1. bir\n2. iki\n\nson"
        );
    }
    #[test]
    fn marks_and_links() {
        let mut l = lines("bir iki üç");
        l.mark((4, 7), BOLD);
        assert_eq!(said(&l), "bir **iki** üç");
        assert_eq!(l.state((5, 5), None), ["bold"]);
        // Typing at its end goes on in bold, not in the link.
        l.typed("bir ikiz üç", 8, None);
        assert_eq!(said(&l), "bir **ikiz** üç");
        l.mark((4, 8), BOLD);
        l.set_link((4, 8), "https://a.test");
        l.typed("bir ikizx üç", 9, None);
        assert_eq!(said(&l), "bir [ikiz](https://a.test)x üç");
        assert_eq!(l.address((5, 5)), Some("https://a.test"));
        l.set_link((5, 5), "");
        assert_eq!(said(&l), "bir ikizx üç");
    }
    #[test]
    fn taking_away() {
        let mut l = lines("- a\n- b\n\nson");
        // Across two lines: "b" up to "so"
        let shown = l.shown();
        assert_eq!(shown, "•\u{2002}a\n•\u{2002}b\nson");
        l.replace(6, 10, "", None);
        assert_eq!(said(&l), "- a\n- n");
        assert_eq!(l.back((6, 6)), Some(4));
        assert_eq!(said(&l), "- a\n\nn");
        assert_eq!(l.back((4, 4)), Some(3));
        assert_eq!(said(&l), "- an");
        // All of it
        let n = l.end();
        l.replace(0, n, "", None);
        assert_eq!((said(&l).as_str(), l.lines.len()), ("", 1));
    }
    #[test]
    fn lists() {
        let mut l = lines("- a\n- b");
        assert_eq!(l.tab((6, 6), false), Some((7, 7)));
        assert_eq!(said(&l), "- a\n  - b");
        l.make((0, 8), Kind::Number(1));
        assert_eq!(said(&l), "1. a\n   1. b");
        l.make((0, 10), Kind::Check(false));
        assert!(l.tick(0) && !l.tick(3));
        assert_eq!(said(&l), "- [x] a\n  - [ ] b");
        l.make((0, 10), Kind::Check(false));
        assert_eq!(said(&l), "a\n\nb");
    }
    #[test]
    fn pasting_lines() {
        let mut l = lines("ab");
        assert_eq!(l.replace(1, 1, "x\ny", None), 4);
        assert_eq!(said(&l), "ax\n\nyb");
    }
}
