//! The agenda as a calendar file (iCalendar, RFC 5545) that Google, Apple and Outlook can read (web/src/ics.ts).
//! Only titles, times and boards go in, not the texts.
use super::{
    dates::Repeat,
    items::{Item, items, words},
};
use crate::{language::t, platform, session::Account};
use chrono::{DateTime, Datelike, Days, Local, TimeDelta, Timelike, Utc};
use dioxus::prelude::*;
use reminote_client::Doc;
use std::{collections::HashMap, fmt::Write};

struct Event<'a> {
    item: &'a Item,
    start: DateTime<Local>,
    /// How long it takes, and how long before it there is a ring.
    minutes: Option<i64>,
    remind: Option<i64>,
}
fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.replace("\r\n", "\n").chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\\' | ';' | ',' => out.extend(['\\', c]),
            c => out.push(c),
        }
    }
    out
}
/// Lines hold 75 bytes; longer ones go on after a line break and a space.
fn fold(line: &str, out: &mut String) {
    let mut room = 75;
    for c in line.chars() {
        if c.len_utf8() > room {
            out.push_str("\r\n ");
            room = 74;
        }
        out.push(c);
        room -= c.len_utf8();
    }
    out.push_str("\r\n");
}
fn rule(repeat: Repeat, at: DateTime<Local>) -> Option<String> {
    let date = at.day();
    Some(match repeat {
        Repeat::None => return None,
        // A month without that day has it on its last one, as in the app.
        Repeat::Monthly if date > 28 => {
            let days: Vec<String> = (28..=date).map(|d| d.to_string()).collect();
            format!("FREQ=MONTHLY;BYMONTHDAY={};BYSETPOS=-1", days.join(","))
        }
        Repeat::Yearly if (at.month(), date) == (2, 29) => {
            "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=28,29;BYSETPOS=-1".into()
        }
        Repeat::Daily => "FREQ=DAILY".into(),
        Repeat::Weekdays => "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".into(),
        Repeat::Weekly => "FREQ=WEEKLY".into(),
        Repeat::Monthly => "FREQ=MONTHLY".into(),
        Repeat::Yearly => "FREQ=YEARLY".into(),
    })
}
fn file(events: &[Event], now: DateTime<Utc>) -> String {
    let mut out = String::new();
    let mut line = |l: &str| fold(l, &mut out);
    for l in [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//Reminote//Agenda//TR",
        "CALSCALE:GREGORIAN",
        "METHOD:PUBLISH",
        "X-WR-CALNAME:Reminote",
    ] {
        line(l);
    }
    let utc = |d: DateTime<Utc>| d.format("%Y%m%dT%H%M%SZ").to_string();
    for e in events {
        let (item, start) = (e.item, e.start);
        let end = start + TimeDelta::minutes(e.minutes.filter(|m| *m > 0).unwrap_or(30));
        let repeats = rule(item.repeat, start);
        line("BEGIN:VEVENT");
        line(&format!("UID:{}@reminote", item.id));
        line(&format!("DTSTAMP:{}", utc(now)));
        line(&format!("SUMMARY:{}", text(&item.title)));
        if item.whole_day {
            let day = start.date_naive();
            line(&format!("DTSTART;VALUE=DATE:{}", day.format("%Y%m%d")));
            line(&format!(
                "DTEND;VALUE=DATE:{}",
                (day + Days::new(1)).format("%Y%m%d")
            ));
        } else if repeats.is_some() {
            // Without a zone a repeating event stays at nine on both sides of a clock change.
            line(&format!("DTSTART:{}", start.format("%Y%m%dT%H%M00")));
            line(&format!("DTEND:{}", end.format("%Y%m%dT%H%M00")));
        } else {
            line(&format!("DTSTART:{}", utc(start.to_utc())));
            line(&format!("DTEND:{}", utc(end.to_utc())));
        }
        if let Some(rule) = repeats {
            line(&format!("RRULE:{rule}"));
        }
        if !item.place.is_empty() {
            line(&format!("CATEGORIES:{}", text(&item.place)));
        }
        if item.whole_day {
            line("TRANSP:TRANSPARENT");
        }
        if let Some(remind) = e.remind {
            // A whole day starts at midnight, its reminder at the time of the record.
            let minute = i64::from(start.hour() * 60 + start.minute());
            let ahead = if item.whole_day {
                remind - minute
            } else {
                remind
            };
            let mut trigger = String::from("TRIGGER:");
            let sign = if ahead > 0 { "-" } else { "" };
            let _ = write!(trigger, "{sign}PT{}M", ahead.abs());
            line("BEGIN:VALARM");
            line("ACTION:DISPLAY");
            line(&format!("DESCRIPTION:{}", text(&item.title)));
            line(&trigger);
            line("END:VALARM");
        }
        line("END:VEVENT");
    }
    line("END:VCALENDAR");
    out
}
/// Writes what is open and has a date into a file the user keeps where they like.
pub fn export(account: Account) {
    let client = account.client();
    let (notes, plans) = (client.records("notes"), client.records("plans"));
    let all = items(&notes, &plans, &client.uid().unwrap_or_default(), false);
    let records: HashMap<&str, &Doc> = notes
        .iter()
        .chain(&plans)
        .map(|d| (words(d, "id"), d))
        .collect();
    let events: Vec<Event> = all
        .iter()
        .filter_map(|item| {
            let record = records.get(item.id.as_str())?;
            let number = |key: &str| record.get(key)?.as_f64().map(|n| n as i64);
            // Nothing said means at the time itself, null means never.
            let never = record.get("remind").is_some_and(serde_json::Value::is_null);
            Some(Event {
                item,
                start: item.due?,
                minutes: number("estimate_min"),
                remind: (!never).then(|| number("remind").unwrap_or(0)),
            })
        })
        .collect();
    if events.is_empty() {
        return account.say(t("agenda.aktarilacak_yok"));
    }
    let bytes = file(&events, Utc::now()).into_bytes();
    spawn(async move {
        match platform::offer("reminote-ajanda.ics", "text/calendar", bytes).await {
            Ok(true) => account.say(t("trash.dosya_kaydedildi")),
            Ok(false) => {}
            Err(_) => account.say(t("trash.disa_aktarilamadi")),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::dates::parse;
    use serde_json::json;

    #[test]
    fn a_calendar() {
        // The language is asked of the app that is running.
        VirtualDom::new(|| rsx! {}).in_scope(ScopeId::ROOT, written);
    }
    fn written() {
        let doc = |v: serde_json::Value| v.as_object().unwrap().clone();
        let notes = [
            doc(
                json!({"id": "a", "kind": "todo", "title": "Süt, ekmek; \\ al", "due_at": "2027-01-31T09:00:00Z", "repeat": "monthly"}),
            ),
            doc(
                json!({"id": "b", "kind": "todo", "title": "Ç".repeat(80), "due_at": "2027-01-31T09:00:00Z"}),
            ),
        ];
        let all = items(&notes, &[], "me", false);
        let start = parse("2027-01-31T09:00:00Z").unwrap();
        let of = |id: &str, remind| {
            let item = all.iter().find(|i| i.id == id).unwrap();
            Event {
                item,
                start,
                minutes: None,
                remind,
            }
        };
        let text = file(&[of("a", Some(10)), of("b", None)], start.to_utc());
        assert!(text.contains("SUMMARY:Süt\\, ekmek\\; \\\\ al\r\n"));
        assert!(text.contains("RRULE:FREQ=MONTHLY;BYMONTHDAY=28,29,30,31;BYSETPOS=-1\r\n"));
        assert!(text.contains("TRIGGER:-PT10M\r\n"));
        assert!(text.contains("DTSTART:20270131T090000Z\r\nDTEND:20270131T093000Z\r\n"));
        assert!(text.split("\r\n").all(|l| l.len() <= 75));
        assert!(text.replace("\r\n ", "").contains(&"Ç".repeat(80)));
        assert_eq!(text.matches("BEGIN:VALARM").count(), 1);
    }
}
