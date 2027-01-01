//! Days, repeats and the calendar's grid, by the rules of web/src/recurrence.ts and calendar-grid.ts.
use chrono::{
    DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone, Utc,
    Weekday,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    None,
    Daily,
    Weekdays,
    Weekly,
    Monthly,
    Yearly,
}
impl Repeat {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Daily,
        Self::Weekdays,
        Self::Weekly,
        Self::Monthly,
        Self::Yearly,
    ];
    /// As it is stored; anything unknown does not repeat.
    pub fn read(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|r| r.name() == name)
            .unwrap_or(Self::None)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Daily => "daily",
            Self::Weekdays => "weekdays",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }
}
pub fn parse(iso: &str) -> Option<DateTime<Local>> {
    Some(
        DateTime::parse_from_rfc3339(iso)
            .ok()?
            .with_timezone(&Local),
    )
}
pub fn iso(at: DateTime<Local>) -> String {
    at.with_timezone(&Utc)
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}
/// That time on this device's clock. One that is skipped when the clocks go forward comes as much later.
pub fn local(at: NaiveDateTime) -> DateTime<Local> {
    Local
        .from_local_datetime(&at)
        .earliest()
        .unwrap_or_else(|| {
            let before = Local
                .offset_from_utc_datetime(&(at - chrono::TimeDelta::days(1)))
                .fix();
            (at - before).and_utc().with_timezone(&Local)
        })
}
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}
pub fn add(day: NaiveDate, days: i64) -> NaiveDate {
    let count = Days::new(days.unsigned_abs());
    if days < 0 {
        day.checked_sub_days(count)
    } else {
        day.checked_add_days(count)
    }
    .unwrap_or(day)
}
fn last_day(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next.0, next.1, 1)
        .and_then(|d| d.pred_opt())
        .map_or(28, |d| d.day())
}
/// That day `months` on, or the month's last one when it is shorter.
pub fn add_months(from: NaiveDate, months: i32, day: u32) -> NaiveDate {
    let month = from.year() * 12 + from.month0() as i32 + months;
    let (year, month) = (month.div_euclid(12), month.rem_euclid(12) as u32 + 1);
    NaiveDate::from_ymd_opt(year, month, day.min(last_day(year, month))).unwrap_or(from)
}
/// The day of the month a monthly or yearly task belongs to. In a short month it falls on the last day;
/// `stored` (the note's `repeat_day`) remembers the real one, and counts only then.
pub fn repeat_day(due: NaiveDate, stored: Option<u32>) -> u32 {
    let last = last_day(due.year(), due.month());
    stored
        .filter(|d| due.day() == last && *d > last && *d <= 31)
        .unwrap_or(due.day())
}
fn weekend(d: NaiveDate) -> bool {
    matches!(d.weekday(), Weekday::Sat | Weekday::Sun)
}
/// The next due time after a repeating task is done: always in the future.
pub fn next_occurrence(
    due: DateTime<Local>,
    repeat: Repeat,
    now: DateTime<Local>,
    stored: Option<u32>,
) -> Option<DateTime<Local>> {
    let (mut day, time) = (due.date_naive(), due.time());
    let anchor = repeat_day(day, stored);
    for _ in 0..=5000 {
        day = match repeat {
            Repeat::None => return None,
            Repeat::Daily => add(day, 1),
            Repeat::Weekdays => (1..).map(|n| add(day, n)).find(|d| !weekend(*d))?,
            Repeat::Weekly => add(day, 7),
            Repeat::Monthly => add_months(day, 1, anchor),
            Repeat::Yearly => add_months(day, 12, anchor),
        };
        if local(day.and_time(time)) > now {
            break;
        }
    }
    Some(local(day.and_time(time)))
}
/// The next time a yearly day comes round (`from` counts), at nine. 29 February falls on the 28th in other years.
pub fn next_date(month: u32, day: u32, from: NaiveDate) -> Option<DateTime<Local>> {
    let on = |year| {
        NaiveDate::from_ymd_opt(
            year,
            month,
            if month == 2 {
                day.min(last_day(year, 2))
            } else {
                day
            },
        )
    };
    let found = (from.year()..from.year() + 2)
        .filter_map(on)
        .find(|d| *d >= from)?;
    Some(local(found.and_time(NaiveTime::from_hms_opt(9, 0, 0)?)))
}
/// Days in [from, to) on which an item falls. A repeating item counts from its due day onwards; yearly ones
/// (birthdays) also in earlier years, since they always point at the next time.
pub fn occurrences(
    due: NaiveDate,
    repeat: Repeat,
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<NaiveDate> {
    let seen = |d: &NaiveDate| *d >= from && *d < to;
    let every = |step: i64| {
        // Starts close to the visible range instead of walking from a due date years back.
        let gone = (from - due).num_days().max(0) / step * step;
        (0..)
            .map(move |n| add(due, gone + n * step))
            .take_while(move |d| *d < to)
    };
    match repeat {
        Repeat::None => Some(due).into_iter().filter(seen).collect(),
        Repeat::Yearly => (from.year()..=to.year())
            .map(|y| add_months(due, (y - due.year()) * 12, due.day()))
            .filter(seen)
            .collect(),
        Repeat::Monthly => (0..)
            .map(|n| add_months(due, n, due.day()))
            .take_while(|d| *d < to)
            .filter(seen)
            .collect(),
        Repeat::Weekly => every(7).filter(seen).collect(),
        Repeat::Daily => every(1).filter(seen).collect(),
        Repeat::Weekdays => every(1).filter(|d| seen(d) && !weekend(*d)).collect(),
    }
}
pub fn start_of_week(d: NaiveDate, first: Weekday) -> NaiveDate {
    d.week(first).first_day()
}
/// Six full weeks starting on the week that holds the 1st of the month.
pub fn month_grid(d: NaiveDate, first: Weekday) -> Vec<NaiveDate> {
    let start = start_of_week(add_months(d, 0, 1), first);
    (0..42).map(|n| add(start, n)).collect()
}
/// The same time of day on another day.
pub fn move_to(at: DateTime<Local>, day: NaiveDate) -> DateTime<Local> {
    local(day.and_time(at.time()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    /// What the web client's own code answers to the same questions (tests/dates.mts).
    #[test]
    fn same_as_the_web_client() {
        let cases: Value = serde_json::from_str(include_str!("../../tests/dates.json")).unwrap();
        // The answers depend on the clock of the place they were made in.
        let here = parse("2027-07-01T00:00:00.000Z").unwrap();
        if here.to_rfc3339() != cases["clock"] {
            return eprintln!("Needs TZ={}", cases["zone"]);
        }
        let day = |v: &Value| NaiveDate::parse_from_str(v.as_str().unwrap(), "%Y-%m-%d").unwrap();
        let keys = |v: Vec<NaiveDate>| v.iter().map(NaiveDate::to_string).collect::<Vec<_>>();
        for c in cases["next"].as_array().unwrap() {
            let (due, now) = (
                parse(c["due"].as_str().unwrap()).unwrap(),
                parse(c["now"].as_str().unwrap()).unwrap(),
            );
            let stored = c["day"].as_u64().map(|d| d as u32);
            let next = next_occurrence(
                due,
                Repeat::read(c["repeat"].as_str().unwrap()),
                now,
                stored,
            )
            .map(iso);
            assert_eq!(next.as_deref(), c["next"].as_str(), "{c}");
            assert_eq!(repeat_day(due.date_naive(), stored), c["repeat_day"], "{c}");
        }
        for c in cases["days"].as_array().unwrap() {
            let due = parse(c["due"].as_str().unwrap()).unwrap().date_naive();
            let found = occurrences(
                due,
                Repeat::read(c["repeat"].as_str().unwrap()),
                day(&c["from"]),
                day(&c["to"]),
            );
            assert_eq!(serde_json::json!(keys(found)), c["days"], "{c}");
        }
        for c in cases["grids"].as_array().unwrap() {
            let first = if c["first"] == 0 {
                Weekday::Sun
            } else if c["first"] == 1 {
                Weekday::Mon
            } else {
                Weekday::Sat
            };
            assert_eq!(
                serde_json::json!(keys(month_grid(day(&c["day"]), first))),
                c["days"],
                "{c}"
            );
        }
        for c in cases["moves"].as_array().unwrap() {
            assert_eq!(
                iso(move_to(
                    parse(c["due"].as_str().unwrap()).unwrap(),
                    day(&c["to"])
                )),
                c["at"],
                "{c}"
            );
        }
    }
    #[test]
    fn leap_days() {
        let on = |y, m, d| {
            next_date(2, 29, NaiveDate::from_ymd_opt(y, m, d).unwrap())
                .unwrap()
                .date_naive()
                .to_string()
        };
        assert_eq!(
            [on(2027, 1, 1), on(2027, 3, 1), on(2028, 2, 29)],
            ["2027-02-28", "2028-02-29", "2028-02-29"]
        );
        assert!(next_date(13, 1, today()).is_none());
    }
}
