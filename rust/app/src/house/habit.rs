//! Habits: which days they are due, streaks and how often they were kept (web/src/streaks.ts, daily-times.ts).
use crate::plan::{
    dates::{add, start_of_week},
    items::words,
};
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime, Timelike, Weekday};
use reminote_client::Doc;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    Daily,
    Weekdays,
    Weekly,
}
/// A habit's record, and what older or partial ones lack.
#[derive(Clone, Debug, PartialEq)]
pub struct Habit(pub Doc);

impl Habit {
    pub fn schedule(&self) -> Schedule {
        match words(&self.0, "schedule") {
            "weekdays" => Schedule::Weekdays,
            "weekly" => Schedule::Weekly,
            _ => Schedule::Daily,
        }
    }
    fn whole(&self, key: &str) -> Option<i64> {
        self.0
            .get(key)
            .and_then(Value::as_f64)
            .map(|n| n.round() as i64)
    }
    /// The count that makes a day done: 1 for a plain check, 8 for eight glasses.
    pub fn target(&self) -> i64 {
        self.whole("target").unwrap_or(1).max(1)
    }
    /// Days a week it should be done, for weekly ones.
    pub fn times(&self) -> i64 {
        self.whole("times").unwrap_or(3).clamp(1, 7)
    }
    /// Sunday is 0.
    pub fn days(&self) -> Vec<u32> {
        self.0
            .get("days")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|d| Some(d.as_u64()? as u32))
            .collect()
    }
    pub fn archived(&self) -> bool {
        self.0.get("archived") == Some(&Value::Bool(true))
    }
    pub fn count(&self, day: NaiveDate) -> i64 {
        self.0
            .get("done")
            .and_then(|d| d.get(day.to_string())?.as_f64())
            .map_or(0, |n| n as i64)
            .max(0)
    }
    pub fn is_done(&self, day: NaiveDate) -> bool {
        self.count(day) >= self.target()
    }
    /// Whether missing this day counts against it; weekly ones have no fixed days.
    pub fn is_scheduled(&self, day: NaiveDate) -> bool {
        match self.schedule() {
            Schedule::Daily => true,
            Schedule::Weekdays => self.days().contains(&day.weekday().num_days_from_sunday()),
            Schedule::Weekly => false,
        }
    }
    /// In today's list: scheduled days, and weekly ones until the week's share is done.
    pub fn is_due(&self, day: NaiveDate) -> bool {
        if self.schedule() != Schedule::Weekly {
            return self.is_scheduled(day);
        }
        let week = start_of_week(day, Weekday::Mon);
        self.is_done(day)
            || ((0..7).filter(|n| self.is_done(add(week, *n))).count() as i64) < self.times()
    }
    /// Days (weeks, for weekly ones) in a row: up to today, and the most ever.
    pub fn streaks(&self, today: NaiveDate) -> (i64, i64) {
        let mask = (0..7)
            .filter(|d| {
                self.schedule() == Schedule::Daily
                    || (self.schedule() == Schedule::Weekdays && self.days().contains(d))
            })
            .fold(0, |m, d| m | (1 << d));
        let days = self
            .0
            .get("done")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(d, _)| d.parse::<NaiveDate>().ok());
        let done: Vec<String> = days
            .filter(|d| self.is_done(*d))
            .map(|d| d.to_string())
            .collect();
        let schedule = if self.schedule() == Schedule::Weekly {
            "weekly"
        } else {
            "daily"
        };
        let found = reminote_core::streaks(
            &json!({"today": today.to_string(), "done": done, "schedule": schedule, "times": self.times(), "days": mask}),
        );
        found.map_or((0, 0), |f| {
            (
                f["current"].as_i64().unwrap_or(0),
                f["best"].as_i64().unwrap_or(0),
            )
        })
    }
    pub fn since(&self) -> Option<NaiveDate> {
        Some(crate::plan::dates::parse(words(&self.0, "created_at"))?.date_naive())
    }
    /// The share of the expected days kept over the last `span`, without those before it was made or today while
    /// it is still open. None with nothing expected yet.
    pub fn kept(&self, today: NaiveDate, span: i64) -> Option<f64> {
        let first = add(today, 1 - span);
        let from = self.since().map_or(first, |s| s.max(first));
        let to = if self.is_done(today) {
            today
        } else {
            add(today, -1)
        };
        if to < from {
            return self.is_done(today).then_some(1.);
        }
        let all = (to - from).num_days() + 1;
        let weekly = self.schedule() == Schedule::Weekly;
        let counted: Vec<NaiveDate> = (0..all)
            .map(|n| add(from, n))
            .filter(|d| weekly || self.is_scheduled(*d))
            .collect();
        let kept = counted.iter().filter(|d| self.is_done(**d)).count() as f64;
        let expected = if weekly {
            (self.times() * all) as f64 / 7.
        } else {
            counted.len() as f64
        };
        (expected > 0.).then(|| (kept / expected).min(1.))
    }
    /// The shade of a day, 0 to 4.
    pub fn level(&self, day: NaiveDate) -> i64 {
        ((self.count(day) * 4 + self.target() - 1) / self.target()).min(4)
    }
    /// With that count on that day.
    pub fn with_count(&self, day: NaiveDate, n: i64) -> Doc {
        let mut doc = self.0.clone();
        let mut done = doc
            .get("done")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if n > 0 {
            done.insert(day.to_string(), n.into());
        } else {
            done.remove(&day.to_string());
        }
        doc.insert("done".into(), done.into());
        doc
    }
    /// The day's reminder times, in minutes after midnight. With a last time there is one for each of its count.
    pub fn rings(&self) -> Vec<u32> {
        spread(
            words(&self.0, "remind_at"),
            words(&self.0, "remind_until"),
            self.target(),
        )
    }
    /// Which of them still matter at `now`: those not reached yet, and of the ones whose time has passed only the
    /// latest, so that opening the app in the evening does not ring six times.
    pub fn open_rings(&self, now: DateTime<Local>) -> Vec<(usize, u32)> {
        let (today, minute) = (now.date_naive(), now.hour() * 60 + now.minute());
        if self.archived() || !self.is_due(today) || self.is_done(today) {
            return vec![];
        }
        let times = self.rings();
        // The third reminder is for the third glass: drinking ahead of time keeps the next ones quiet.
        let reached = self.count(today) as usize * times.len() / self.target() as usize;
        let open: Vec<(usize, u32)> = times.into_iter().enumerate().skip(reached).collect();
        let latest = open.iter().rfind(|t| t.1 <= minute).copied();
        open.into_iter()
            .filter(|t| t.1 > minute || Some(*t) == latest)
            .collect()
    }
}
fn minutes(time: &str) -> Option<u32> {
    let at = NaiveTime::parse_from_str(time, "%H:%M").ok()?;
    Some(at.hour() * 60 + at.minute())
}
/// `count` moments from the first time to the last one, evenly apart; both ends ring.
pub fn spread(from: &str, until: &str, count: i64) -> Vec<u32> {
    // More than this in a day is noise.
    let n = count.clamp(1, 24) as u32;
    let Some(first) = minutes(from) else {
        return vec![];
    };
    let Some(last) = minutes(until).filter(|l| *l > first && n > 1) else {
        return vec![first];
    };
    let mut all: Vec<u32> = (0..n)
        .map(|i| {
            (f64::from(first) + f64::from((last - first) * i) / f64::from(n - 1)).round() as u32
        })
        .collect();
    all.dedup();
    all
}
pub fn clock(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_as_the_web_client() {
        let cases: Value = serde_json::from_str(include_str!("../../tests/house.json")).unwrap();
        for c in cases["habits"].as_array().unwrap() {
            let (h, today) = (
                Habit(c["habit"].as_object().unwrap().clone()),
                c["today"].as_str().unwrap().parse().unwrap(),
            );
            let (now, best) = h.streaks(today);
            let kept = h.kept(today, 30).map(|k| (k * 10_000.).round() as i64);
            let found = json!({"current": now, "best": best, "due": h.is_due(today), "level": h.level(today), "kept": kept});
            assert_eq!(found, c["answer"], "{c}");
        }
        for c in cases["rings"].as_array().unwrap() {
            assert_eq!(
                json!(spread(
                    c["from"].as_str().unwrap(),
                    c["until"].as_str().unwrap(),
                    c["count"].as_i64().unwrap()
                )),
                c["times"],
                "{c}"
            );
        }
    }
}
