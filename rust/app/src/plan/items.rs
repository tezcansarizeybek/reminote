//! What the agenda and the calendar list: to-dos, special days, and the cards and milestones of planning boards.
//! The rules are those of web/src/agenda.ts, notes.ts and occasions.ts.
use super::dates::{Repeat, iso, next_date, next_occurrence, parse, repeat_day, today};
use crate::language::{t, with};
use chrono::{DateTime, Local, NaiveDate, Timelike};
use reminote_client::{Doc, now};
use serde_json::{Value, json};
use std::{cmp::Ordering, collections::HashMap};

pub fn words<'a>(d: &'a Doc, key: &str) -> &'a str {
    d.get(key).and_then(Value::as_str).unwrap_or_default()
}
pub fn on(d: &Doc, key: &str) -> bool {
    d.get(key) == Some(&Value::Bool(true))
}
pub fn due(d: &Doc) -> Option<DateTime<Local>> {
    parse(words(d, "due_at"))
}
pub fn repeat(d: &Doc) -> Repeat {
    Repeat::read(words(d, "repeat"))
}
fn from_calendar(n: &Doc) -> bool {
    words(n, "source").starts_with("google:event:")
}
fn is_occasion(n: &Doc) -> bool {
    n.get("occasion").is_some_and(Value::is_object)
}
pub fn is_todo(n: &Doc) -> bool {
    words(n, "kind") == "todo"
}
/// Special days and calendar events are stored like to-dos, but they are days, not something to do.
pub fn is_special(n: &Doc) -> bool {
    is_todo(n) && (is_occasion(n) || from_calendar(n))
}
/// To-dos that belong to a whole day: birthdays and the like, and all-day calendar events.
pub fn all_day(n: &Doc) -> bool {
    if is_occasion(n) || on(n, "all_day") {
        return true;
    }
    // Events brought in before `all_day` was kept: they were put at 09:00 with a reminder at that time.
    from_calendar(n)
        && n.get("remind") == Some(&json!(0))
        && due(n).is_some_and(|d| (d.hour(), d.minute()) == (9, 0))
}
/// Planning items without a time of day are stored at noon.
pub fn noon(d: DateTime<Local>) -> bool {
    (d.hour(), d.minute()) == (12, 0)
}
pub fn overdue(due: DateTime<Local>, whole_day: bool) -> bool {
    if whole_day {
        due.date_naive() < today()
    } else {
        due < Local::now()
    }
}
/// The folder a note is in, by the name that is shown.
pub fn folder(n: &Doc) -> Option<String> {
    let special = || t("folders.ozel_gunler");
    match n.get("folder").and_then(Value::as_str).map(str::trim) {
        Some("@birthdays" | "@calendar") => Some(special()),
        Some("") => None,
        Some(name) => Some(name.into()),
        None => is_special(n).then(special),
    }
}

/// Those never placed by hand come first (the newest on top), then the others by their place.
pub fn by_position(a: &Doc, b: &Doc) -> Ordering {
    match (position(a), position(b)) {
        (None, None) => words(b, "updated_at").cmp(words(a, "updated_at")),
        (a, b) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
    }
}
pub fn position(d: &Doc) -> Option<f64> {
    d.get("position").and_then(Value::as_f64)
}
/// The account and address of everyone a card is given to; older cards carry one person in fields of their own.
pub fn assignees(card: &Doc) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    match card.get("assignees") {
        Some(Value::Array(list)) => list
            .iter()
            .filter(|m| m["uid"].is_string())
            .map(|m| (text(&m["uid"]), text(&m["email"])))
            .collect(),
        _ if words(card, "assignee").is_empty() => vec![],
        _ => vec![(
            words(card, "assignee").into(),
            words(card, "assignee_email").into(),
        )],
    }
}
/// Mine: given to me, or nobody's on a board of my own.
pub fn is_mine(card: &Doc, me: &str) -> bool {
    let people = assignees(card);
    if people.is_empty() {
        words(card, "_space").is_empty()
    } else {
        people.iter().any(|p| p.0 == me)
    }
}

// Finishing and moving on

/// Ticks a to-do or opens it again. Finishing a repeating one moves it to its next time instead, which is
/// returned as well.
pub fn complete(mut n: Doc, done: bool) -> (Doc, Option<DateTime<Local>>) {
    let moved = if done { advance(&mut n) } else { None };
    n.insert("is_done".into(), (done && moved.is_none()).into());
    (n, moved)
}
fn advance(n: &mut Doc) -> Option<DateTime<Local>> {
    let (at, repeat) = (due(n)?, repeat(n));
    // A birthday goes by its own day and says the new age.
    if repeat == Repeat::Yearly && is_occasion(n) {
        let today = today();
        // Ticked on (or before) its day: that day is done, so the search starts the day after.
        let from = if at.date_naive() >= today {
            at.date_naive().succ_opt()?
        } else {
            today
        };
        return place_occasion(n, from);
    }
    let stored = n
        .get("repeat_day")
        .and_then(Value::as_u64)
        .map(|d| d as u32);
    let next = next_occurrence(at, repeat, Local::now(), stored)?;
    n.insert("due_at".into(), iso(next).into());
    if matches!(repeat, Repeat::Monthly | Repeat::Yearly) {
        n.insert(
            "repeat_day".into(),
            repeat_day(at.date_naive(), stored).into(),
        );
    }
    Some(next)
}
/// Puts a special day on its next date from `from` on, and the age it will be in its title.
pub fn place_occasion(n: &mut Doc, from: NaiveDate) -> Option<DateTime<Local>> {
    let o = n.get("occasion")?.clone();
    let number = |key: &str| o[key].as_u64().map(|v| v as u32);
    let next = next_date(number("month")?, number("day")?, from)?;
    let birthday = o["type"] == "birthday";
    let sign = match o["type"].as_str() {
        Some("birthday") => "🎂",
        Some("anniversary") => "💍",
        _ => "⭐",
    };
    let year: i64 = next.format("%Y").to_string().parse().ok()?;
    let age = o["year"]
        .as_i64()
        .filter(|y| *y > 0)
        .map(|y| year - y)
        .filter(|a| *a > 0);
    let suffix = age.map(|a| {
        format!(
            " ({})",
            with(
                if birthday {
                    "occasions.yasina_giriyor"
                } else {
                    "occasions.yil"
                },
                a
            )
        )
    });
    let title = format!(
        "{sign} {}{}",
        o["name"].as_str().unwrap_or_default(),
        suffix.unwrap_or_default()
    );
    n.insert("title".into(), title.into());
    n.insert("due_at".into(), iso(next).into());
    Some(next)
}
/// Special days already past move on to next year, and calendar events that are over are done: the notes to save.
pub fn passed(notes: Vec<Doc>) -> Vec<Doc> {
    let today = today();
    let roll = |mut n: Doc| {
        let at = due(&n).filter(|d| is_special(&n) && d.date_naive() < today)?;
        if is_occasion(&n) {
            place_occasion(&mut n, today)?;
            n.insert("is_done".into(), false.into());
            return Some(n);
        }
        if on(&n, "is_done") {
            return None;
        }
        let stored = n
            .get("repeat_day")
            .and_then(Value::as_u64)
            .map(|d| d as u32);
        let start = super::dates::local(today.and_time(Default::default()))
            - chrono::TimeDelta::milliseconds(1);
        match next_occurrence(at, repeat(&n), start, stored) {
            Some(next) => n.insert("due_at".into(), iso(next).into()),
            None => n.insert("is_done".into(), true.into()),
        };
        Some(n)
    };
    notes.into_iter().filter_map(roll).collect()
}
/// Minutes spent so far, counting a running timer.
pub fn spent(p: &Doc) -> f64 {
    let running = parse(words(p, "timer_started"))
        .map_or(0., |d| (Local::now() - d).num_seconds().max(0) as f64 / 60.);
    p.get("spent_min")
        .and_then(Value::as_f64)
        .unwrap_or_default()
        + running
}
pub fn running(p: &Doc) -> bool {
    !words(p, "timer_started").is_empty()
}
pub fn toggle_timer(mut p: Doc) -> Doc {
    if running(&p) {
        p.insert("spent_min".into(), (spent(&p).round() as i64).into());
        p.insert("timer_started".into(), Value::Null);
    } else {
        p.insert("timer_started".into(), now().into());
    }
    p
}
/// Ticks a card or a milestone; a running timer stops with it.
pub fn plan_done(mut p: Doc, done: bool) -> Doc {
    if done && running(&p) {
        p = toggle_timer(p);
    }
    p.insert("done".into(), done.into());
    p.insert(
        "done_at".into(),
        if done { now().into() } else { Value::Null },
    );
    p
}

// The list

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
    Todos,
    Occasions,
    Plans,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    /// The collection it is in.
    pub coll: &'static str,
    pub sort: Sort,
    pub milestone: bool,
    /// A birthday or the like follows its stored day and month, so it cannot be moved.
    pub fixed: bool,
    pub title: String,
    pub due: Option<DateTime<Local>>,
    /// Due on the day, not at a time of it.
    pub whole_day: bool,
    pub done: bool,
    pub place: String,
    pub repeat: Repeat,
    /// 0 is the most urgent.
    rank: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Late,
    Today,
    Tomorrow,
    Week,
    Later,
    Undated,
    Done,
}
impl Item {
    pub fn group(&self, now: DateTime<Local>) -> Group {
        let Some(due) = self.due.filter(|_| !self.done) else {
            return if self.done {
                Group::Done
            } else {
                Group::Undated
            };
        };
        match (due.date_naive() - now.date_naive()).num_days() {
            ..0 => Group::Late,
            0 if due < now && !self.whole_day => Group::Late,
            0 => Group::Today,
            1 => Group::Tomorrow,
            2..7 => Group::Week,
            _ => Group::Later,
        }
    }
    /// For the order within a day: minutes into it, before all of them without a time.
    pub fn minute(&self) -> i32 {
        self.due
            .filter(|_| !self.whole_day)
            .map_or(-1, |d| (d.hour() * 60 + d.minute()) as i32)
    }
    pub fn order(&self) -> (bool, i32, u8) {
        (self.done, self.minute(), self.rank)
    }
}
pub fn rank(priority: &str) -> u8 {
    match priority {
        "urgent" => 0,
        "high" => 1,
        "low" => 3,
        _ => 2,
    }
}
/// Everything with a place in the agenda, by time. Of the cards only mine, and those on my private boards that
/// are nobody's.
pub fn items(notes: &[Doc], plans: &[Doc], me: &str, done: bool) -> Vec<Item> {
    let boards: HashMap<&str, &Doc> = plans
        .iter()
        .filter(|p| words(p, "type") == "board")
        .map(|b| (words(b, "id"), b))
        .collect();
    let todos = notes
        .iter()
        .filter(|n| is_todo(n) && (done || !on(n, "is_done")))
        .map(|n| Item {
            id: words(n, "id").into(),
            coll: "notes",
            sort: if is_special(n) {
                Sort::Occasions
            } else {
                Sort::Todos
            },
            milestone: false,
            fixed: is_occasion(n),
            title: Some(words(n, "title").trim())
                .filter(|t| !t.is_empty())
                .map_or_else(|| t("notes.gorev"), str::to_owned),
            due: due(n),
            whole_day: all_day(n),
            done: on(n, "is_done"),
            place: folder(n).unwrap_or_else(|| t("notes.gorev")),
            repeat: repeat(n),
            rank: 2,
        });
    let of_plan = |p: &Doc| {
        let board = boards
            .get(words(p, "board_id"))
            .filter(|_| done || !on(p, "done"))?;
        let (milestone, at) = (words(p, "type") == "milestone", due(p));
        let mine = is_mine(p, me);
        if words(p, "type") == "board" || if milestone { at.is_none() } else { !mine } {
            return None;
        }
        Some(Item {
            id: words(p, "id").into(),
            coll: "plans",
            sort: Sort::Plans,
            milestone,
            fixed: false,
            title: words(p, "title").into(),
            due: at,
            whole_day: at.is_some_and(noon),
            done: on(p, "done"),
            place: words(board, "title").into(),
            repeat: Repeat::None,
            rank: if milestone {
                1
            } else {
                rank(words(p, "priority"))
            },
        })
    };
    let mut all: Vec<Item> = todos.chain(plans.iter().filter_map(of_plan)).collect();
    all.sort_by_key(|i| (i.due.is_none(), i.due, i.rank));
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::dates::{add, local};
    use dioxus::{core::ScopeId, prelude::*};
    fn doc(v: Value) -> Doc {
        v.as_object().unwrap().clone()
    }
    fn at(days: i64, hour: u32) -> String {
        iso(local(add(today(), days).and_hms_opt(hour, 0, 0).unwrap()))
    }
    #[test]
    fn a_repeating_one_moves_on() {
        let n = doc(
            json!({"kind": "todo", "due_at": at(-10, 9), "repeat": "weekly", "is_done": false, "color": "red"}),
        );
        let (next, moved) = complete(n.clone(), true);
        assert_eq!(
            (words(&next, "due_at"), &next["is_done"], &next["color"]),
            (at(4, 9).as_str(), &json!(false), &json!("red"))
        );
        assert!(moved.is_some());
        let mut once = n;
        once.insert("repeat".into(), "none".into());
        assert_eq!(complete(once.clone(), true).0["is_done"], true);
        assert_eq!(complete(once, false).0["is_done"], false);
    }
    #[test]
    fn past_days_move_on() {
        let day = add(today(), -3);
        let birthday = json!({"type": "other", "name": "Ada", "month": day.format("%-m").to_string().parse::<u32>().unwrap(), "day": day.format("%-d").to_string().parse::<u32>().unwrap(), "year": null});
        let rolled = passed(vec![
            doc(
                json!({"id": "b", "kind": "todo", "occasion": birthday, "due_at": at(-3, 9), "is_done": true}),
            ),
            doc(
                json!({"id": "e", "kind": "todo", "source": "google:event:1", "due_at": at(-1, 9)}),
            ),
            doc(
                json!({"id": "s", "kind": "todo", "source": "google:event:2", "due_at": at(-1, 9), "repeat": "daily"}),
            ),
            doc(json!({"id": "t", "kind": "todo", "due_at": at(-1, 9)})),
            doc(json!({"id": "f", "kind": "todo", "source": "google:event:3", "due_at": at(1, 9)})),
        ]);
        assert_eq!(
            rolled.iter().map(|n| words(n, "id")).collect::<Vec<_>>(),
            ["b", "e", "s"]
        );
        assert_eq!(
            (&rolled[0]["is_done"], words(&rolled[0], "title")),
            (&json!(false), "⭐ Ada")
        );
        assert!(due(&rolled[0]).unwrap().date_naive() > today());
        assert_eq!(
            (&rolled[1]["is_done"], words(&rolled[2], "due_at")),
            (&json!(true), at(0, 9).as_str())
        );
    }
    #[test]
    fn the_agenda() {
        // The language is asked of the app that is running.
        VirtualDom::new(|| rsx! {}).in_scope(ScopeId::ROOT, listed);
    }
    fn listed() {
        let notes = [
            doc(json!({"id": "late", "kind": "todo", "title": "", "due_at": at(-1, 9)})),
            doc(json!({"id": "none", "kind": "todo", "title": "x", "due_at": null})),
            doc(json!({"id": "note", "kind": "note", "due_at": at(0, 9)})),
            doc(json!({"id": "done", "kind": "todo", "is_done": true})),
        ];
        let plans = [
            doc(json!({"id": "own", "type": "board", "title": "Ev"})),
            doc(json!({"id": "shared", "type": "board", "title": "İş", "_space": "s1"})),
            doc(
                json!({"id": "c1", "type": "card", "board_id": "own", "title": "kart", "due_at": at(1, 12)}),
            ),
            doc(
                json!({"id": "c2", "type": "card", "board_id": "shared", "title": "kimsenin", "_space": "s1"}),
            ),
            doc(
                json!({"id": "c3", "type": "card", "board_id": "shared", "_space": "s1", "assignees": [{"uid": "me"}], "due_at": at(3, 15)}),
            ),
            doc(json!({"id": "c4", "type": "card", "board_id": "own", "assignee": "other"})),
            doc(
                json!({"id": "m1", "type": "milestone", "board_id": "shared", "due_at": at(9, 12)}),
            ),
            doc(json!({"id": "m2", "type": "milestone", "board_id": "own"})),
        ];
        let list = items(&notes, &plans, "me", false);
        let found: Vec<_> = list
            .iter()
            .map(|i| (i.id.as_str(), i.group(Local::now()), i.whole_day))
            .collect();
        use Group::*;
        assert_eq!(
            found,
            [
                ("late", Late, false),
                ("c1", Tomorrow, true),
                ("c3", Week, false),
                ("m1", Later, true),
                ("none", Undated, false)
            ]
        );
        assert_eq!(list[1].place, "Ev");
        assert_eq!(items(&notes, &[], "me", true).len(), 3);
    }
    #[test]
    fn a_ticked_card_stops_its_timer() {
        let p = plan_done(
            doc(
                json!({"spent_min": 5, "timer_started": iso(Local::now() - chrono::TimeDelta::minutes(10))}),
            ),
            true,
        );
        assert_eq!(
            (&p["spent_min"], &p["timer_started"], &p["done"]),
            (&json!(15), &Value::Null, &json!(true))
        );
    }
}
