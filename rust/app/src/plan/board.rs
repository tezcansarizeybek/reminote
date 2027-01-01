//! What a planning board is made of: milestones (its columns), cards, and the checklists in their text. All of
//! them are in `plans`, told apart by `type` and linked by `board_id` and `milestone_id`.
use super::items::{by_position, on, position, words};
use fancy_regex::Regex;
use reminote_client::Doc;
use std::sync::LazyLock;

pub const COLORS: [&str; 8] = [
    "#2f6b4f", "#2563eb", "#7c3aed", "#db2777", "#ea580c", "#ca8a04", "#0891b2", "#475569",
];
const STEP: f64 = 1024.;

fn sorted(plans: &[Doc], keep: impl Fn(&Doc) -> bool) -> Vec<Doc> {
    let mut found: Vec<Doc> = plans.iter().filter(|p| keep(p)).cloned().collect();
    found.sort_by(by_position);
    found
}
pub fn boards(plans: &[Doc]) -> Vec<Doc> {
    sorted(plans, |p| words(p, "type") == "board")
}
pub fn milestones(plans: &[Doc], board: &str) -> Vec<Doc> {
    sorted(plans, |p| {
        words(p, "type") == "milestone" && words(p, "board_id") == board
    })
}
pub fn cards(plans: &[Doc], milestone: &str) -> Vec<Doc> {
    sorted(plans, |p| {
        words(p, "type") == "card" && words(p, "milestone_id") == milestone
    })
}
pub fn board_cards(plans: &[Doc], board: &str) -> Vec<Doc> {
    sorted(plans, |p| {
        words(p, "type") == "card" && words(p, "board_id") == board
    })
}
/// How many are done, and how many there are.
pub fn progress(cards: &[Doc]) -> (usize, usize) {
    (cards.iter().filter(|c| on(c, "done")).count(), cards.len())
}
pub fn percent((done, all): (usize, usize)) -> usize {
    (done * 200 + all).checked_div(all * 2).unwrap_or(0)
}
/// The place after the last of them; none while nothing there was placed by hand.
pub fn after(list: &[Doc]) -> Option<f64> {
    list.last().and_then(position).map(|p| p + STEP)
}
/// The new places when `moved` stands at its index in `order`: between its neighbours when both have one,
/// otherwise everything is numbered again. Only those that change.
pub fn positions(order: &[(String, Option<f64>)], moved: &str) -> Vec<(String, f64)> {
    let Some(i) = order.iter().position(|o| o.0 == moved) else {
        return vec![];
    };
    let before = i.checked_sub(1).map(|i| order[i].1);
    let next = order.get(i + 1).map(|o| o.1);
    if before != Some(None) && next != Some(None) {
        let (before, next) = (before.flatten(), next.flatten());
        let value = match (before, next) {
            (None, None) => 0.,
            (None, Some(n)) => n - STEP,
            (Some(b), None) => b + STEP,
            (Some(b), Some(n)) => (b + n) / 2.,
        };
        // Midpoints stay distinct for some fifty moves between the same two.
        if before != Some(value) && next != Some(value) && value.abs() < 1e12 {
            return vec![(moved.into(), value)];
        }
    }
    let numbered = order
        .iter()
        .enumerate()
        .map(|(i, o)| (o, (i + 1) as f64 * STEP));
    numbered
        .filter(|(o, place)| o.1 != Some(*place))
        .map(|(o, place)| (o.0.clone(), place))
        .collect()
}

// Checklists: quoted items count, those inside a fenced code block and empty ones do not (web/src/checklist.ts).

static ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^((?:\s*>)*\s*(?:(?:[-*+]|[0-9]+[.)])\s+)+\[)([ xX])(\][ \t]+)(\S.*)$")
        .expect("a pattern of ours")
});
static FENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:\s*>)*\s*(?:(?:[-*+]|[0-9]+[.)])\s+)*(`{3,}|~{3,})(.*)$")
        .expect("a pattern of ours")
});

/// Goes through the lines; `each` gets an item's number and its parts (before the mark, mark, after it, text).
fn each_item(text: &str, mut each: impl FnMut(usize, [&str; 4]) -> String) -> String {
    let (mut n, mut fence) = (0, String::new());
    let line = |line: &str| {
        let mark = FENCE.captures(line).ok().flatten().map(|m| {
            (
                m.get(1).map_or("", |g| g.as_str()),
                m.get(2).map_or("", |g| g.as_str()),
            )
        });
        if !fence.is_empty() {
            if mark.is_some_and(|m| {
                m.0.starts_with(&fence[..1]) && m.0.len() >= fence.len() && m.1.trim().is_empty()
            }) {
                fence.clear();
            }
            return line.to_owned();
        }
        if let Some((f, rest)) = mark
            && !(f.starts_with('`') && rest.contains('`'))
        {
            fence = f.into();
            return line.to_owned();
        }
        let Some(item) = ITEM.captures(line).ok().flatten() else {
            return line.to_owned();
        };
        n += 1;
        each(
            n - 1,
            [1, 2, 3, 4].map(|i| item.get(i).map_or("", |g| g.as_str())),
        )
    };
    text.split('\n').map(line).collect::<Vec<_>>().join("\n")
}
/// The items and whether they are ticked.
pub fn checklist(text: &str) -> Vec<(String, bool)> {
    let mut found = vec![];
    each_item(text, |_, [_, mark, _, text]| {
        found.push((text.trim().to_owned(), mark != " "));
        String::new()
    });
    found
}
pub fn toggle_item(text: &str, which: usize) -> String {
    each_item(text, |i, [before, mark, after, text]| {
        let mark = if i != which {
            mark
        } else if mark == " " {
            "x"
        } else {
            " "
        };
        format!("{before}{mark}{after}{text}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn places() {
        let order = |list: &[(&str, Option<f64>)]| {
            list.iter()
                .map(|(id, p)| ((*id).to_owned(), *p))
                .collect::<Vec<_>>()
        };
        let moved = |list: &[(&str, Option<f64>)], id: &str| {
            positions(&order(list), id)
                .into_iter()
                .map(|(id, p)| format!("{id}{p}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            moved(&[("a", Some(1.)), ("b", None), ("c", Some(2.))], "b"),
            ["b1.5"]
        );
        assert_eq!(moved(&[("b", Some(9.)), ("a", Some(5.))], "b"), ["b-1019"]);
        assert_eq!(moved(&[("a", Some(5.)), ("b", None)], "b"), ["b1029"]);
        // One of the neighbours was never placed, or there is no room between them
        assert_eq!(
            moved(&[("a", None), ("b", Some(1.)), ("c", Some(3072.))], "b"),
            ["a1024", "b2048"]
        );
        assert_eq!(
            moved(&[("a", Some(1.)), ("b", None), ("c", Some(1.))], "b").len(),
            3
        );
        assert!(moved(&[], "x").is_empty());
    }
    #[test]
    fn ticking() {
        let text = "- [ ] süt\n> 1. [x] ekmek \n```\n- [ ] kod\n```\n- [ ] \nmetin\n* [X] su";
        assert_eq!(
            checklist(text),
            [
                ("süt".into(), false),
                ("ekmek".into(), true),
                ("su".into(), true)
            ]
        );
        assert_eq!(toggle_item(text, 1), text.replace("[x] ekmek", "[ ] ekmek"));
        assert_eq!(toggle_item(text, 0), text.replace("[ ] süt", "[x] süt"));
        assert_eq!(toggle_item(text, 9), text);
    }
    #[test]
    fn done_ones() {
        let c = |done: bool| json!({"done": done}).as_object().unwrap().clone();
        assert_eq!(percent(progress(&[c(true), c(false), c(true)])), 67);
        assert_eq!(percent(progress(&[])), 0);
    }
}
