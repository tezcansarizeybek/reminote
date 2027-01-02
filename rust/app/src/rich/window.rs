//! The editor of the window: text areas that show looks, one for the lines between tables and pictures each.
use super::{
    Act, Hand,
    edit::Selection,
    model::{BOLD, Block, CODE, ITALIC, Kind, Line, Lines, STRUCK, read, settle, write},
};
use crate::{
    language::{either, t},
    markdown::Markdown,
    pictures::Picture,
    platform,
    ui::{Icon, icon},
};
use dioxus::prelude::*;
use std::time::{Duration, Instant};

/// The text area written in: a block, and the cell when it is a table.
type Spot = (usize, Option<(usize, usize)>);
fn id_of((block, cell): Spot) -> String {
    match cell {
        Some((row, column)) => format!("rich-{block}-{row}-{column}"),
        None => format!("rich-{block}"),
    }
}
/// How the note was, and where the caret stood.
type Was = (Vec<Block>, Option<Spot>, Selection);
/// Changes this close to each other are taken back together.
const TOGETHER: Duration = Duration::from_millis(700);
const KEPT: usize = 200;

#[derive(Clone, Copy, PartialEq)]
struct Page {
    blocks: Signal<Vec<Block>>,
    spot: Signal<Option<Spot>>,
    /// Marks for the next letter, when they are not those of the one before
    next: Signal<Option<u8>>,
    /// Counts what moved the caret, for the buttons.
    moved: Signal<u32>,
    past: Signal<Vec<Was>>,
    future: Signal<Vec<Was>>,
    last: Signal<Option<Instant>>,
    /// Counts the times a text area is to have the keyboard without having been pressed.
    call: Signal<u32>,
    readonly: bool,
}
impl Page {
    fn lines(self, spot: Spot) -> Option<Lines> {
        match (self.blocks.read().get(spot.0)?, spot.1) {
            (Block::Lines(l), None) => Some(l.clone()),
            (Block::Table(rows, _), Some((r, c))) => rows.get(r)?.get(c).cloned(),
            _ => None,
        }
    }
    fn put(mut self, spot: Spot, lines: Lines) {
        let mut blocks = self.blocks.write();
        match (blocks.get_mut(spot.0), spot.1) {
            (Some(Block::Lines(l)), None) => *l = lines,
            (Some(Block::Table(rows, _)), Some((r, c))) => {
                if let Some(cell) = rows.get_mut(r).and_then(|r| r.get_mut(c)) {
                    *cell = lines;
                }
            }
            _ => {}
        }
    }
    fn selection(self, spot: Spot) -> Selection {
        platform::caret(&id_of(spot)).unwrap_or_else(|| {
            let end = self.lines(spot).map_or(0, |l| l.end());
            (end, end)
        })
    }
    /// To be called before a change. `typing` goes together with what was typed just before.
    fn remember(mut self, typing: bool) {
        let recent = self.last.peek().is_some_and(|l| l.elapsed() < TOGETHER);
        self.last.set(typing.then(Instant::now));
        self.future.write().clear();
        if typing && recent {
            return;
        }
        let spot = *self.spot.peek();
        let at = spot.map_or((0, 0), |s| self.selection(s));
        let was = (self.blocks.peek().clone(), spot, at);
        let mut past = self.past.write();
        if past.len() >= KEPT {
            past.remove(0);
        }
        past.push(was);
    }
    fn go(mut self, back: bool) {
        let (mut from, mut to) = if back {
            (self.past, self.future)
        } else {
            (self.future, self.past)
        };
        let Some((blocks, spot, at)) = from.write().pop() else {
            return;
        };
        let here = *self.spot.peek();
        let now = here.map_or((0, 0), |s| self.selection(s));
        to.write().push((self.blocks.peek().clone(), here, now));
        self.last.set(None);
        self.blocks.set(blocks);
        if let Some(spot) = spot {
            self.stand(spot, at);
        }
    }
    /// The caret goes there, and the keyboard with it.
    fn stand(mut self, spot: Spot, at: Selection) {
        if let Some(lines) = self.lines(spot) {
            platform::set_caret(&id_of(spot), &lines.shown(), at.0, at.1);
        }
        if *self.spot.peek() != Some(spot) {
            self.spot.set(Some(spot));
            *self.call.write() += 1;
        }
        *self.moved.write() += 1;
    }
    /// Changes the lines written in, with the caret where it is said to be then.
    fn change(self, spot: Spot, at: Selection, lines: Lines) {
        platform::set_caret(&id_of(spot), &lines.shown(), at.0, at.1);
        self.put(spot, lines);
        let mut moved = self.moved;
        *moved.write() += 1;
    }
    fn act(mut self, act: Act) {
        if self.readonly {
            return;
        }
        let spot = (*self.spot.peek()).unwrap_or_else(|| (self.blocks.peek().len() - 1, None));
        let Some(mut lines) = self.lines(spot) else {
            return;
        };
        let at = self.selection(spot);
        let what = match act {
            Act::Do("undo") => return self.go(true),
            Act::Do("redo") => return self.go(false),
            Act::Do(what) => what,
            Act::Link(address) => {
                self.remember(false);
                // The address was typed elsewhere.
                *self.call.write() += 1;
                if at.0 == at.1 && lines.address(at).is_none() && !address.is_empty() {
                    let end = lines.replace(at.0, at.1, &address, None);
                    lines.set_link((at.0, end), &address);
                    return self.change(spot, (end, end), lines);
                }
                lines.set_link(at, &address);
                return self.change(spot, at, lines);
            }
            Act::Insert(text) => {
                self.remember(false);
                let new = read(&text);
                return self.insert(spot, at, new);
            }
        };
        let bit = match what {
            "bold" => BOLD,
            "italic" => ITALIC,
            "strike" => STRUCK,
            "code" => CODE,
            _ => 0,
        };
        if bit > 0 && at.0 == at.1 {
            let on: u8 = [
                ("bold", BOLD),
                ("italic", ITALIC),
                ("strike", STRUCK),
                ("code", CODE),
            ]
            .iter()
            .filter(|m| lines.state(at, *self.next.peek()).contains(&m.0))
            .map(|m| m.1)
            .sum();
            self.next.set(Some(on ^ bit));
            return;
        }
        self.remember(false);
        if bit > 0 {
            lines.mark(at, bit);
            return self.put(spot, lines);
        }
        if spot.1.is_some() {
            return self.table(spot, what);
        }
        let kind = match what {
            "h1" => Kind::Heading(1),
            "h2" => Kind::Heading(2),
            "bullet" => Kind::Bullet,
            "number" => Kind::Number(1),
            "check" => Kind::Check(false),
            "quote" => Kind::Quote,
            "table" => {
                let row = || (0..3).map(|_| empty()).collect();
                return self.insert(
                    spot,
                    at,
                    vec![Block::Table(vec![row(), row(), row()], vec![0; 3])],
                );
            }
            "rule" => return self.insert(spot, at, vec![Block::Rule]),
            _ => return,
        };
        let at = lines.make(at, kind);
        self.change(spot, at, lines);
    }
    /// Puts blocks behind the line a place is in, and the caret into or behind them.
    fn insert(mut self, spot: Spot, at: Selection, mut new: Vec<Block>) {
        let at = if spot.1.is_some() {
            (usize::MAX, usize::MAX)
        } else {
            at
        };
        let table = matches!(new[..], [Block::Table(..)]);
        let mut blocks = self.blocks.write();
        let mut place = spot.0 + 1;
        if let (Some(Block::Lines(l)), None) = (blocks.get(spot.0).cloned(), spot.1) {
            let blank = l.lines.len() == 1 && l.lines[0] == Line::default();
            let (before, after) = l.split(at.1);
            blocks[spot.0] = Block::Lines(before);
            if !after.lines.is_empty() {
                blocks.insert(place, Block::Lines(after));
            }
            if blank {
                blocks.remove(spot.0);
                place = spot.0;
            }
        }
        // Text goes on where it is, in lines of its own.
        new.retain(
            |b| !matches!(b, Block::Lines(l) if l.lines.iter().all(|l| *l == Line::default())),
        );
        for (i, block) in new.into_iter().enumerate() {
            blocks.insert(place + i, block);
        }
        settle(&mut blocks);
        let to = if table {
            blocks
                .iter()
                .enumerate()
                .skip(spot.0)
                .find(|b| matches!(b.1, Block::Table(..)))
                .map(|b| (b.0, Some((0, 0))))
        } else {
            let behind = blocks
                .iter()
                .enumerate()
                .skip(spot.0 + 1)
                .find(|b| matches!(b.1, Block::Lines(_)));
            behind.map(|b| (b.0, None))
        };
        drop(blocks);
        match to {
            Some(to) => self.stand(to, (0, 0)),
            None => {
                let end = self.lines((spot.0, None)).map_or(0, |l| l.end());
                self.stand((spot.0, None), (end, end));
            }
        }
    }
    fn table(mut self, (block, cell): Spot, what: &str) {
        let (mut row, mut column) = cell.unwrap_or_default();
        {
            let mut blocks = self.blocks.write();
            let Some(Block::Table(rows, stand)) = blocks.get_mut(block) else {
                return;
            };
            match what {
                "row+" => {
                    let wide = rows.first().map_or(1, Vec::len);
                    row += 1;
                    rows.insert(row, (0..wide).map(|_| empty()).collect());
                }
                "column+" => {
                    column += 1;
                    for r in rows.iter_mut() {
                        r.insert(column.min(r.len()), empty());
                    }
                    stand.insert(column.min(stand.len()), 0);
                }
                "row-" if rows.len() > 1 => {
                    rows.remove(row);
                    row = row.min(rows.len() - 1);
                }
                "column-" if rows.first().is_some_and(|r| r.len() > 1) => {
                    for r in rows.iter_mut().filter(|r| column < r.len()) {
                        r.remove(column);
                    }
                    if column < stand.len() {
                        stand.remove(column);
                    }
                    column = column.saturating_sub(1);
                }
                "row-" | "column-" | "table-" => {
                    blocks.remove(block);
                    settle(&mut blocks);
                    drop(blocks);
                    let end = self.lines((block - 1, None)).map_or(0, |l| l.end());
                    return self.stand((block - 1, None), (end, end));
                }
                _ => return,
            }
        }
        self.stand((block, Some((row, column))), (0, 0));
    }
    fn take_out(mut self, block: usize) {
        self.remember(false);
        let mut blocks = self.blocks.write();
        if block < blocks.len() {
            blocks.remove(block);
            settle(&mut blocks);
        }
        drop(blocks);
        self.spot.set(None);
    }
}
fn empty() -> Lines {
    Lines {
        lines: vec![Line::default()],
        links: vec![],
    }
}

#[component]
pub fn RichText(
    text: Signal<String>,
    label: String,
    hand: Hand,
    #[props(default)] first: bool,
    #[props(default)] oninput: EventHandler<()>,
    #[props(default)] readonly: bool,
) -> Element {
    let page = Page {
        blocks: use_signal(|| read(&text.peek())),
        spot: use_signal(|| None),
        next: use_signal(|| None),
        moved: use_signal(|| 0),
        past: use_signal(Vec::new),
        future: use_signal(Vec::new),
        last: use_signal(|| None),
        call: use_signal(|| 0),
        readonly,
    };
    // What was written from here: anything else came from elsewhere. And what the text says read and written back,
    // so that a note is not rewritten only for having been opened.
    let mut mine = use_signal(|| (text.peek().clone(), write(&page.blocks.peek())));
    use_effect(move || {
        if text() != mine.peek().0 {
            let mut page = page;
            let blocks = read(&text.peek());
            mine.set((text.peek().clone(), write(&blocks)));
            page.blocks.set(blocks);
        }
    });
    use_effect(move || {
        let now = write(&page.blocks.read());
        if now != mine.peek().1 {
            mine.set((now.clone(), now.clone()));
            text.set(now);
            oninput(());
        }
    });
    use_effect(move || {
        for act in hand.take() {
            page.act(act);
        }
    });
    use_effect(move || {
        (page.moved)();
        let spot = (page.spot)();
        let lines = spot.and_then(|s| page.lines(s));
        let (Some(spot), Some(lines)) = (spot, lines) else {
            return hand.say(vec![], String::new());
        };
        let at = page.selection(spot);
        let mut on = lines.state(at, (page.next)());
        if spot.1.is_some() {
            on.push("table");
        }
        let address = lines.address(at).unwrap_or_default().to_owned();
        hand.say(on.into_iter().map(str::to_owned).collect(), address);
    });
    let blocks = page.blocks.read().clone();
    let alone = blocks.len() == 1;
    rsx! {
        div { class: "rich-page", role: "group", aria_label: "{label}",
            // What gives parts of the text their colours and lines, in the order rich.rs counts them
            for ink in ["quiet", "address", "struck", "sign", "code"] { i { class: "ink ink-{ink}" } }
            for (i, block) in blocks.into_iter().enumerate() {
                match block {
                    Block::Lines(lines) => {
                        let hint = alone && lines == empty();
                        rsx! {
                            div { key: "{i}l", class: "rich-lines",
                                if hint { span { class: "ghost", "aria-hidden": "true", {t("editor.yazmaya_baslayin_madde_onay_kutusu_baslik")} } }
                                Area { page, spot: (i, None), lines, label: label.clone(), first: first && i == 0 }
                            }
                        }
                    }
                    Block::Table(rows, _) => rsx! {
                        div { key: "{i}t", class: "rich-table",
                            for (r, row) in rows.into_iter().enumerate() {
                                div { key: "{r}", class: if r == 0 { "rich-row head" } else { "rich-row" },
                                    for (c, cell) in row.into_iter().enumerate() { div { key: "{c}", class: "rich-cell", Area { page, spot: (i, Some((r, c))), lines: cell, label: either("Hücre", "Cell"), first: false } } }
                                }
                            }
                        }
                    },
                    Block::Picture { name, address, .. } => rsx! {
                        div { key: "{i}p", class: "rich-thing",
                            if let Some(id) = address.strip_prefix("att:") { Picture { key: "{id}", id: id.to_owned(), name } } else { Markdown { text: format!("![{name}]({address})") } }
                            Out { page, block: i }
                        }
                    },
                    Block::Rule => rsx! { div { key: "{i}r", class: "rich-thing", hr {} Out { page, block: i } } },
                    Block::Source(source) => rsx! { div { key: "{i}s", class: "rich-thing", Markdown { text: source, pictures: true } Out { page, block: i } } },
                }
            }
            button { class: "rich-end", r#type: "button", tabindex: "-1", aria_label: either("Yazmaya devam et", "Go on writing"), onclick: move |_| {
                let last = page.blocks.peek().len() - 1;
                let end = page.lines((last, None)).map_or(0, |l| l.end());
                page.stand((last, None), (end, end));
                let mut call = page.call;
                *call.write() += 1;
            } }
        }
    }
}
#[component]
fn Out(page: Page, block: usize) -> Element {
    rsx! { button { class: "icon-btn rich-out", r#type: "button", title: t("notes.sil"), aria_label: t("notes.sil"), onclick: move |_| page.take_out(block), Icon { d: icon::CLOSE } } }
}
#[component]
fn Area(page: Page, spot: Spot, lines: Lines, label: String, first: bool) -> Element {
    let id = id_of(spot);
    // What a key has just made of the lines: the text area says the same a moment later.
    let mut made = use_signal(|| None::<Lines>);
    let mut element = use_signal(|| None::<std::rc::Rc<MountedData>>);
    use_effect(move || {
        (page.call)();
        if *page.spot.peek() == Some(spot)
            && let Some(e) = element()
        {
            spawn(async move {
                let _ = e.set_focus(true).await;
            });
        }
    });
    let (mut next, mut moved, mut here) = (page.next, page.moved, page.spot);
    let cell = spot.1.is_some();
    let shown = lines.shown();
    let looks = lines.looks();
    let key = {
        move |e: KeyboardEvent| {
            let Some(mut lines) = page.lines(spot).filter(|_| !page.readonly) else {
                return;
            };
            let at = page.selection(spot);
            let (ctrl, shift) = (
                e.modifiers().ctrl() || e.modifiers().meta(),
                e.modifiers().shift(),
            );
            let mut becomes = |lines: Lines, at: Selection| {
                page.remember(false);
                platform::key_writes(&lines.shown(), at.0, at.1);
                made.set(Some(lines));
            };
            match e.key() {
                Key::Character(c) if ctrl => {
                    let what = match c.to_lowercase().as_str() {
                        "b" => "bold",
                        "i" => "italic",
                        "e" => "code",
                        "z" if shift => "redo",
                        "z" => "undo",
                        "y" => "redo",
                        _ => return,
                    };
                    e.prevent_default();
                    page.act(Act::Do(what));
                }
                Key::Character(c) if c == " " && !cell => {
                    if let Some(to) = lines.space(at) {
                        becomes(lines, (to, to));
                    }
                }
                Key::Named(NamedKey::Enter) if cell => e.prevent_default(),
                Key::Named(NamedKey::Enter) => {
                    let to = lines.enter(at, shift);
                    becomes(lines, (to, to));
                    next.set(None);
                }
                Key::Named(NamedKey::Backspace) if !cell => {
                    if let Some(to) = lines.back(at) {
                        becomes(lines, (to, to));
                    }
                }
                Key::Named(NamedKey::Tab) if !cell => match lines.tab(at, shift) {
                    Some(to) => becomes(lines, to),
                    None => e.prevent_default(),
                },
                // Out of the lines into what stands above or below
                Key::Named(k @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) => {
                    let (up, text) = (k == NamedKey::ArrowUp, lines.shown());
                    let edge = if up {
                        !text.chars().take(at.0).any(|c| c == '\n')
                    } else {
                        !text.chars().skip(at.1).any(|c| c == '\n')
                    };
                    let to = if up {
                        spot.0.checked_sub(1)
                    } else {
                        Some(spot.0 + 1)
                    };
                    let to = to.and_then(|to| match (page.blocks.peek().get(to)?, spot.1) {
                        (Block::Lines(_), _) => Some((to, None)),
                        (Block::Table(rows, _), None) => {
                            Some((to, Some((if up { rows.len() - 1 } else { 0 }, 0))))
                        }
                        _ => Some((if up { to.checked_sub(1)? } else { to + 1 }, None)),
                    });
                    let to = match (spot.1, page.blocks.peek().get(spot.0)) {
                        (Some((r, c)), Some(Block::Table(rows, _)))
                            if (up && r > 0) || (!up && r + 1 < rows.len()) =>
                        {
                            Some((spot.0, Some((if up { r - 1 } else { r + 1 }, c))))
                        }
                        _ => to,
                    };
                    if let Some(to) = to.filter(|to| edge && !shift && page.lines(*to).is_some()) {
                        e.prevent_default();
                        let end = if up {
                            page.lines(to).map_or(0, |l| l.end())
                        } else {
                            0
                        };
                        page.stand(to, (end, end));
                    }
                }
                Key::Named(
                    NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Home | NamedKey::End,
                ) => next.set(None),
                _ => {}
            }
        }
    };
    let input = {
        let id = id.clone();
        move |e: FormEvent| {
            let now = e.value();
            if let Some(lines) = made.take().filter(|l| l.shown() == now) {
                page.put(spot, lines);
            } else if let Some(mut lines) = page.lines(spot).filter(|l| l.shown() != now) {
                page.remember(true);
                let caret = platform::caret(&id).map_or(usize::MAX, |c| c.1);
                let look = (*next.peek()).map(|marks| super::model::Look { marks, link: 0 });
                lines.typed(&now, caret, look);
                next.set(None);
                let made = lines.shown();
                // A sign that was hurt is gone altogether, and a cell has one line.
                if made != now {
                    let to = caret
                        .saturating_sub(now.chars().count().saturating_sub(made.chars().count()));
                    platform::set_caret(&id, &made, to, to);
                }
                page.put(spot, lines);
            }
            *moved.write() += 1;
        }
    };
    let press = {
        let id = id.clone();
        move |_| {
            here.set(Some(spot));
            next.set(None);
            *moved.write() += 1;
            let Some(mut lines) = page.lines(spot).filter(|_| !page.readonly) else {
                return;
            };
            if let Some(at) = platform::pressed(&id)
                && lines.tick(at)
            {
                page.remember(false);
                let to = page.selection(spot);
                page.change(spot, to, lines);
            }
        }
    };
    rsx! {
        textarea { id: "{id}", class: "rich-area", readonly: page.readonly, "data-rich": "{looks}", value: "{shown}", aria_label: "{label}", spellcheck: "false",
            onmounted: move |e| { element.set(Some(e.data())); if first { here.set(Some(spot)) } },
            onfocus: move |_| if *here.peek() != Some(spot) { here.set(Some(spot)) },
            onclick: press, onkeydown: key, onkeyup: move |e| if !matches!(e.key(), Key::Character(_)) { *moved.write() += 1 }, oninput: input }
    }
}
