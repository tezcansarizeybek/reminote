//! Counted days: the time since or until a date in years, months and days, and the next round number worth
//! celebrating (web/src/elapsed.ts). All in local time.
use crate::plan::dates::{add, add_months, local};
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};

/// "2027-01-01" or "2027-01-01T09:30"
pub fn read(text: &str) -> Option<NaiveDateTime> {
    match text.split_once('T') {
        Some((day, time)) => Some(
            day.parse::<NaiveDate>()
                .ok()?
                .and_time(NaiveTime::parse_from_str(time.get(..5)?, "%H:%M").ok()?),
        ),
        None => Some(text.parse::<NaiveDate>().ok()?.into()),
    }
}
/// Keeps the day of the month but never spills over: 31 January and a month is 28 (29) February.
fn months_on(at: NaiveDateTime, months: i32) -> NaiveDateTime {
    add_months(at.date(), months, at.day()).and_time(at.time())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub years: i64,
    pub months: i64,
    pub days: i64,
    pub hours: i64,
    pub minutes: i64,
    pub seconds: i64,
    pub all_days: i64,
}
/// The gap between two moments in calendar units, in any order.
pub fn span(a: NaiveDateTime, b: NaiveDateTime) -> Span {
    let (from, to) = if a <= b { (a, b) } else { (b, a) };
    let whole_days = |from: NaiveDateTime| {
        (to.date() - from.date()).num_days() - i64::from(to.time() < from.time())
    };
    let mut months = (to.year() - from.year()) * 12 + to.month() as i32 - from.month() as i32;
    if months_on(from, months) > to {
        months -= 1;
    }
    let anchor = months_on(from, months);
    let days = whole_days(anchor);
    // By the clock, so that a change to summer time counts.
    let rest = (local(to) - local(anchor + TimeDelta::days(days)))
        .num_seconds()
        .max(0);
    Span {
        years: i64::from(months / 12),
        months: i64::from(months % 12),
        days,
        hours: rest / 3600,
        minutes: rest % 3600 / 60,
        seconds: rest % 60,
        all_days: whole_days(from),
    }
}
/// Days before months before years when two fall on the same day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Days,
    Months,
    Years,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Milestone {
    pub kind: Kind,
    pub n: i32,
    pub day: NaiveDate,
    pub away: i64,
}
/// The next one of what began at `start`, from `now` on: a round number of days, an anniversary, or a month in the
/// first year.
pub fn next_milestone(start: NaiveDate, now: NaiveDate) -> Option<Milestone> {
    let days = [100, 500, 1000, 5000, 10000].map(|n| (Kind::Days, n, add(start, n.into())));
    let months = (1..12).map(|n| (Kind::Months, n, add_months(start, n, start.day())));
    let first = (now.year() - start.year()).max(1);
    let years =
        (first..=first + 1).map(|n| (Kind::Years, n, add_months(start, n * 12, start.day())));
    let all = days
        .into_iter()
        .chain(months)
        .chain(years)
        .map(|(kind, n, day)| Milestone {
            kind,
            n,
            day,
            away: (day - now).num_days(),
        });
    all.filter(|m| m.away >= 0).min_by_key(|m| (m.away, m.kind))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remind {
    Never,
    /// Days before the day itself or a milestone.
    Before(i64),
    Daily,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alert {
    Daily,
    Day,
    Milestone(Milestone),
}
/// When a counter rings: before the day it counts down to and, once that has passed, before each milestone; or every
/// day at `time` for the coming week.
pub fn alerts(
    start: NaiveDate,
    remind: Remind,
    time: NaiveTime,
    now: DateTime<Local>,
) -> Vec<(DateTime<Local>, Alert)> {
    let on = |day: NaiveDate| local(day.and_time(time));
    let before = match remind {
        Remind::Never => return vec![],
        Remind::Daily => {
            return (0..8)
                .map(|n| (on(add(now.date_naive(), n)), Alert::Daily))
                .collect();
        }
        Remind::Before(days) => days,
    };
    // Ones from the last two days stay listed: they may have been put off until tomorrow.
    let since = now - TimeDelta::days(2);
    let mut all = vec![(on(add(start, -before)), Alert::Day)];
    let mut from = start.max(since.date_naive());
    for _ in 0..4 {
        let Some(m) = next_milestone(start, from) else {
            break;
        };
        all.push((
            on(add(m.day, -before)),
            Alert::Milestone(Milestone { away: before, ..m }),
        ));
        from = add(m.day, 1);
    }
    all.retain(|a| a.0 >= since);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    #[test]
    fn same_as_the_web_client() {
        let cases: Value = serde_json::from_str(include_str!("../../tests/house.json")).unwrap();
        for c in cases["spans"].as_array().unwrap() {
            let at = |key: &str| read(c[key].as_str().unwrap()).unwrap();
            let s = span(at("from"), at("to"));
            assert_eq!(
                json!([s.years, s.months, s.days, s.hours, s.minutes, s.all_days]),
                c["span"],
                "{c}"
            );
            let m = next_milestone(at("from").date(), at("to").date())
                .map(|m| json!([format!("{:?}", m.kind).to_lowercase(), m.n, m.away]));
            assert_eq!(m.unwrap_or(Value::Null), c["next"], "{c}");
        }
        for c in cases["alerts"].as_array().unwrap() {
            let remind = match &c["remind"] {
                Value::Null => Remind::Never,
                Value::String(_) => Remind::Daily,
                n => Remind::Before(n.as_i64().unwrap()),
            };
            let now = local(read(c["now"].as_str().unwrap()).unwrap());
            let found = alerts(
                read(c["date"].as_str().unwrap()).unwrap().date(),
                remind,
                NaiveTime::from_hms_opt(8, 30, 0).unwrap(),
                now,
            );
            assert_eq!(
                json!(
                    found
                        .iter()
                        .map(|a| a.0.format("%Y-%m-%d %H:%M").to_string())
                        .collect::<Vec<_>>()
                ),
                c["at"],
                "{c}"
            );
        }
        assert_eq!(
            [read("2027-02-30"), read("x"), read("2027-01-01T25:00")],
            [None; 3]
        );
    }
}
