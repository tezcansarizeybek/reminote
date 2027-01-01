//! Two people (or two devices) changed the same note: both changes are kept. The same rules as
//! web/src/note-merge.ts; tests/merges.json holds what that one answers.
use crate::{
    Doc,
    text::{is_space, trim_end},
};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    sync::LazyLock,
};

type Pair = (usize, usize);
/// Differences past this many are not worked out one by one: the whole stretch counts as changed.
const MAX_EDITS: usize = 1500;

/// The positions two lists have in common, in order (Myers).
fn common_pairs<T: PartialEq>(a: &[T], b: &[T]) -> Vec<Pair> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a_rest, b_rest) = (&a[start..], &b[start..]);
    let tail = a_rest
        .iter()
        .rev()
        .zip(b_rest.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (end_a, end_b) = (a.len() - tail, b.len() - tail);
    let mut pairs: Vec<Pair> = (0..start).map(|i| (i, i)).collect();
    pairs.extend(
        middle(&a[start..end_a], &b[start..end_b])
            .into_iter()
            .map(|(x, y)| (x + start, y + start)),
    );
    pairs.extend((0..tail).map(|i| (end_a + i, end_b + i)));
    pairs
}
/// How far each diagonal has come.
type Reach = HashMap<i64, i64>;
fn goes_down(reach: &Reach, k: i64, d: i64) -> bool {
    let at = |k| reach.get(&k).copied().unwrap_or(-1);
    k == -d || (k != d && at(k - 1) < at(k + 1))
}
fn middle<T: PartialEq>(a: &[T], b: &[T]) -> Vec<Pair> {
    if a.is_empty() || b.is_empty() {
        return vec![];
    }
    let (n, m) = (a.len() as i64, b.len() as i64);
    let max = (a.len() + b.len()).min(MAX_EDITS) as i64;
    let mut reach = Reach::from([(1, 0)]);
    let mut steps: Vec<Reach> = vec![];
    for d in 0..=max {
        steps.push(reach.clone());
        for k in (-d..=d).step_by(2) {
            let at = |k| reach.get(&k).copied().unwrap_or(0);
            let mut x = if goes_down(&reach, k, d) {
                at(k + 1)
            } else {
                at(k - 1) + 1
            };
            while x < n && x - k < m && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            reach.insert(k, x);
            if x >= n && x - k >= m {
                return trace(&steps, n, m);
            }
        }
        reach.retain(|k, _| k.abs() <= d + 1);
    }
    vec![]
}
fn trace(steps: &[Reach], mut x: i64, mut y: i64) -> Vec<Pair> {
    let mut pairs = vec![];
    for (d, reach) in steps.iter().enumerate().rev() {
        let k = x - y;
        let from = if goes_down(reach, k, d as i64) {
            k + 1
        } else {
            k - 1
        };
        let from_x = if d == 0 {
            0
        } else {
            reach.get(&from).copied().unwrap_or(0)
        };
        let from_y = if d == 0 { 0 } else { from_x - from };
        while x > from_x && y > from_y {
            x -= 1;
            y -= 1;
            pairs.push((x as usize, y as usize));
        }
        (x, y) = (from_x, from_y);
    }
    pairs.reverse();
    pairs
}

fn merge3(base: &[&str], mine: &[&str], theirs: &[&str]) -> String {
    let in_mine: HashMap<_, _> = common_pairs(base, mine).into_iter().collect();
    let in_theirs: HashMap<_, _> = common_pairs(base, theirs).into_iter().collect();
    let mut out = String::new();
    let (mut i, mut m, mut h) = (0, 0, 0);
    loop {
        // The next piece all three still have; what comes before it changed on one side or both.
        let j = (i..base.len()).find(|j| in_mine.contains_key(j) && in_theirs.contains_key(j));
        let (next_m, next_h) =
            j.map_or((mine.len(), theirs.len()), |j| (in_mine[&j], in_theirs[&j]));
        let was = &base[i..j.unwrap_or(base.len())];
        let (a, b) = (&mine[m..next_m], &theirs[h..next_h]);
        if a == was || a == b {
            out += &b.concat();
        } else if b == was {
            out += &a.concat();
        } else {
            out += &clash(was, a, b);
        }
        let Some(j) = j else { return out };
        out += base[j];
        (i, m, h) = (j + 1, next_m + 1, next_h + 1);
    }
}
fn clash(was: &[&str], a: &[&str], b: &[&str]) -> String {
    let (w, x, y) = (was.concat(), a.concat(), b.concat());
    // One side took it away while the other wrote on.
    if a.is_empty() {
        y
    } else if b.is_empty() {
        x
    } else if w.chars().all(is_space) {
        both_added(&x, &y)
    } else {
        merge_words(&w, &x, &y)
    }
}
static WORDS: LazyLock<Regex> = LazyLock::new(|| {
    // JavaScript's \s, which is not quite the one of Unicode.
    let s = r"\t\x0B\f\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";
    Regex::new(&format!(
        r"\n|[{s}]+|[\p{{L}}\p{{M}}\p{{N}}_]+|[^\p{{L}}\p{{M}}\p{{N}}_\n{s}]"
    ))
    .expect("words")
});
fn words(text: &str) -> Vec<&str> {
    WORDS.find_iter(text).map(|m| m.as_str()).collect()
}
static LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}]$").expect("letter"));
fn letter(c: Option<char>) -> bool {
    c.is_some_and(|c| LETTER.is_match(c.encode_utf8(&mut [0; 4])))
}
/// Both sides wrote something new in one place: theirs, then mine, unless one is the other going on.
fn both_added(mine: &str, theirs: &str) -> String {
    if trim_end(mine).starts_with(trim_end(theirs)) {
        return mine.into();
    }
    if trim_end(theirs).starts_with(trim_end(mine)) {
        return theirs.into();
    }
    let stuck = letter(theirs.chars().next_back()) && letter(mine.chars().next());
    let between = match stuck {
        false => "",
        true if mine.contains('\n') || theirs.contains('\n') => "\n\n",
        true => " ",
    };
    format!("{theirs}{between}{mine}")
}
/// What a side did to `base`: which pieces it kept, and what it wrote before each of them (and at the end).
fn changes_to(base: &[&str], side: &[&str]) -> (Vec<bool>, Vec<String>) {
    let mut kept = vec![false; base.len()];
    let mut added = vec![String::new(); base.len() + 1];
    let (mut gap, mut next) = (0, 0);
    for (i, j) in common_pairs(base, side)
        .into_iter()
        .chain([(base.len(), side.len())])
    {
        added[gap] = side[next..j].concat();
        if i < base.len() {
            kept[i] = true;
            gap = i + 1;
            next = j + 1;
        }
    }
    (kept, added)
}
/// The words of a stretch both sides changed. Every addition is kept wherever it is, and only what a side
/// really took out goes.
fn merge_words(base: &str, mine: &str, theirs: &str) -> String {
    let was = words(base);
    let (kept_m, added_m) = changes_to(&was, &words(mine));
    let (kept_h, added_h) = changes_to(&was, &words(theirs));
    let mut out = String::new();
    for i in 0..=was.len() {
        let (x, y) = (&added_m[i], &added_h[i]);
        let same_word =
            i < was.len() && !kept_m[i] && !kept_h[i] && !x.chars().chain(y.chars()).any(is_space);
        if x.is_empty() {
            out += y;
        } else if y.is_empty() || same_word {
            out += x;
        } else {
            out += &both_added(x, y);
        }
        if i < was.len() && kept_m[i] && kept_h[i] {
            out += was[i];
        }
    }
    out
}
/// Lines with the blank ones after them: those are everywhere, so they say nothing about where a line went.
fn lines(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut from = 0;
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'\n' && bytes.get(i + 1) != Some(&b'\n') {
            out.push(&text[from..=i]);
            from = i + 1;
        }
    }
    out
}
/// `mine` with the changes between `base` and `theirs` brought in. The same word changed twice stays as in `mine`.
pub fn merge_text(base: &str, mine: &str, theirs: &str) -> String {
    if mine == theirs || theirs == base {
        return mine.into();
    }
    if mine == base {
        return theirs.into();
    }
    let [b, m, h] = [base, mine, theirs].map(|t| format!("{t}\n"));
    let out = merge3(&lines(&b), &lines(&m), &lines(&h));
    out.strip_suffix('\n').map(str::to_owned).unwrap_or(out)
}
static ATTACHMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\]\(att:([0-9a-f]{24})").expect("attachment"));
pub fn attachment_ids(markdown: &str) -> Vec<&str> {
    let mut ids = vec![];
    for c in ATTACHMENT.captures_iter(markdown) {
        if let Some(id) = c.get(1).map(|m| m.as_str()).filter(|id| !ids.contains(id)) {
            ids.push(id);
        }
    }
    ids
}
/// Fields that say nothing about the record itself, or are worked out from the rest.
fn skipped(key: &str) -> bool {
    key.starts_with('_') || matches!(key, "id" | "created_at" | "updated_at" | "attachments")
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|s| s.as_str().map_or_else(|| s.to_string(), str::to_owned))
        .collect()
}
/// `mine` with what changed between `base` and `theirs` brought in; where both changed one setting, `mine` counts.
pub fn merge_record(base: &Doc, mine: &Doc, theirs: &Doc) -> Doc {
    let mut out = mine.clone();
    let of = |d: &Doc, key: &str| d.get(key).cloned().unwrap_or(Value::Null);
    let keys: BTreeSet<&String> = mine.keys().chain(theirs.keys()).collect();
    for key in keys {
        let (b, m, h) = (of(base, key), of(mine, key), of(theirs, key));
        if skipped(key) || h == b || m == h {
            continue;
        }
        if m == b {
            // A field the other side no longer has goes here too.
            match theirs.get(key) {
                Some(v) => drop(out.insert(key.clone(), v.clone())),
                None => drop(out.remove(key)),
            }
        } else if key == "content" {
            let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
            out.insert(
                key.clone(),
                merge_text(&text(&b), &text(&m), &text(&h)).into(),
            );
        } else if key == "tags" {
            let (was, now, other) = (strings(&b), strings(&m), strings(&h));
            let mut all: Vec<&String> = now
                .iter()
                .filter(|x| other.contains(x) || !was.contains(x))
                .collect();
            all.extend(
                other
                    .iter()
                    .filter(|x| !was.contains(x) && !now.contains(x)),
            );
            out.insert(key.clone(), json!(all));
        }
    }
    let ids = out
        .get("content")
        .and_then(Value::as_str)
        .map(|c| json!(attachment_ids(c)));
    if let Some(ids) = ids {
        out.insert("attachments".into(), ids);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What the web client answers to made-up edits; tests/merges.mts writes them.
    #[test]
    fn same_as_the_web_client() {
        let cases: Vec<[String; 4]> =
            serde_json::from_str(include_str!("../tests/merges.json")).unwrap();
        assert!(cases.len() > 900);
        for [base, mine, theirs, merged] in cases {
            assert_eq!(
                merge_text(&base, &mine, &theirs),
                merged,
                "{base:?} {mine:?} {theirs:?}"
            );
        }
    }
    #[test]
    fn records() {
        let doc = |v: Value| v.as_object().unwrap().clone();
        let base = doc(
            json!({"id": "a", "title": "x", "tags": ["a", "b"], "is_done": false, "content": "bir", "old": 1}),
        );
        let mine = doc(
            json!({"id": "a", "title": "y", "tags": ["a", "b", "c"], "is_done": false, "content": "bir iki", "old": 1}),
        );
        let theirs = doc(
            json!({"id": "a", "title": "z", "tags": ["b", "d"], "is_done": true, "content": "sıfır bir"}),
        );
        let out = merge_record(&base, &mine, &theirs);
        assert_eq!(
            Value::Object(out),
            json!({"id": "a", "title": "y", "tags": ["b", "c", "d"], "is_done": true, "content": "sıfır bir iki", "attachments": []})
        );
    }
}
