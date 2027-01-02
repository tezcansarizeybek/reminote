//! Birthdays from Google's Contacts and events from its Calendar, only to be read and only once the user has picked
//! them (web/src/occasions.ts, google-events.ts).
use super::{
    dates::{Repeat, add, iso, local, next_occurrence, parse, today},
    editor::{new_task, repeat_label},
    items::{place_occasion, words},
};
use crate::{
    language::{self, t, with},
    platform,
    session::Account,
    ui::{Check, Sheet},
};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveTime};
use dioxus::prelude::*;
use reminote_client::{Client, Doc, Error};
use serde_json::{Value, json};
use std::collections::HashSet;

const CONTACTS: &str = "https://www.googleapis.com/auth/contacts.readonly";
const CALENDAR: &str = "https://www.googleapis.com/auth/calendar.readonly";
/// Pages of an answer that are asked for at most
const PAGES: usize = 10;

/// What a yearly day is about.
#[derive(Clone, Debug, PartialEq)]
struct Day {
    kind: &'static str,
    name: String,
    month: u32,
    day: u32,
    year: Option<i64>,
}
#[derive(Clone, Debug, PartialEq)]
enum What {
    Yearly(Day),
    Event {
        title: String,
        text: String,
        at: DateTime<Local>,
        whole_day: bool,
        repeat: Repeat,
        /// The day of the month a monthly or yearly one belongs to
        day: Option<u32>,
    },
}
#[derive(Clone, Debug, PartialEq)]
struct Found {
    key: String,
    what: What,
    /// The single days of it that an earlier version brought in, whose place it takes.
    replaces: Vec<String>,
}
impl Found {
    fn label(&self) -> String {
        match &self.what {
            What::Yearly(d) => {
                let sign = match d.kind {
                    "birthday" => "🎂",
                    "anniversary" => "💍",
                    _ => "⭐",
                };
                format!("{sign} {}", d.name)
            }
            What::Event { title, .. } => format!("📅 {title}"),
        }
    }
    fn detail(&self) -> String {
        match &self.what {
            What::Yearly(d) => {
                let year = d.year.map_or_else(String::new, |y| format!(".{y}"));
                format!("{:02}.{:02}{year}", d.day, d.month)
            }
            What::Event {
                at,
                whole_day,
                repeat,
                ..
            } => {
                let mut text = language::plain_day(at.date_naive());
                if !whole_day {
                    text = format!("{text} {}", language::time(at.time()));
                }
                if *repeat != Repeat::None {
                    text = format!("{text} · {}", repeat_label(*repeat));
                }
                text
            }
        }
    }
    fn note(&self) -> Doc {
        let mut n = new_task("");
        let mut set = |key: &str, value: Value| drop(n.insert(key.into(), value));
        set("source", json!(self.key));
        match &self.what {
            What::Yearly(d) => {
                let tag = if d.kind == "birthday" {
                    "occasions.etiket_dogum_gunu"
                } else {
                    "occasions.etiket_ozel_gun"
                };
                set("repeat", json!("yearly"));
                set("remind", json!(1440));
                set("tags", json!([t(tag)]));
                set(
                    "occasion",
                    json!({"type": d.kind, "name": d.name, "month": d.month, "day": d.day, "year": d.year}),
                );
                place_occasion(&mut n, today());
            }
            What::Event {
                title,
                text,
                at,
                whole_day,
                repeat,
                day,
            } => {
                set("title", json!(title));
                set("content", json!(text));
                set("due_at", json!(iso(*at)));
                set("repeat", json!(repeat.name()));
                if let Some(day) = day {
                    set("repeat_day", json!(day));
                }
                set("remind", json!(if *whole_day { 0 } else { 30 }));
                set("all_day", json!(whole_day));
            }
        }
        n
    }
}
fn is_whole_day(e: &Value) -> bool {
    !e["start"]["dateTime"].is_string()
}
/// When it (first) takes place; whole days are kept at nine.
fn start_of(e: &Value) -> Option<DateTime<Local>> {
    if let Some(at) = e["start"]["dateTime"].as_str() {
        return parse(at);
    }
    let day: NaiveDate = e["start"]["date"].as_str()?.parse().ok()?;
    Some(local(day.and_time(NaiveTime::from_hms_opt(9, 0, 0)?)))
}
/// The repeat that stands for a series here, or none when nothing does (every other week, the second Sunday of May,
/// a series with an end or with days left out): those come in as single days.
fn repeat_of(e: &Value) -> Option<Repeat> {
    let start = start_of(e)?;
    let [rule] = e["recurrence"].as_array()?.as_slice() else {
        return None;
    };
    let parts: Vec<(&str, &str)> = rule
        .as_str()?
        .strip_prefix("RRULE:")?
        .split(';')
        .map(|p| p.split_once('=').unwrap_or((p, "")))
        .collect();
    let of = |key: &str| parts.iter().find(|p| p.0 == key).map(|p| p.1);
    let known = ["FREQ", "WKST", "INTERVAL", "BYDAY", "BYMONTHDAY", "BYMONTH"];
    if parts.iter().any(|p| !known.contains(&p.0)) || of("INTERVAL").unwrap_or("1") != "1" {
        return None;
    }
    let (date, month) = (start.day().to_string(), start.month().to_string());
    let same_date =
        of("BYMONTHDAY").is_none_or(|d| d == date) && of("BYMONTH").is_none_or(|m| m == month);
    let by_day = of("BYDAY").map(|d| {
        let mut days: Vec<&str> = d.split(',').collect();
        days.sort_unstable();
        days
    });
    match (of("FREQ")?, by_day) {
        ("WEEKLY", None) => Some(Repeat::Weekly),
        ("WEEKLY", Some(days)) => {
            let week = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];
            if days == [week[start.weekday().num_days_from_sunday() as usize]] {
                Some(Repeat::Weekly)
            } else {
                (days == ["FR", "MO", "TH", "TU", "WE"]).then_some(Repeat::Weekdays)
            }
        }
        (_, Some(_)) => None,
        ("DAILY", None) => {
            (of("BYMONTH").is_none() && of("BYMONTHDAY").is_none()).then_some(Repeat::Daily)
        }
        ("MONTHLY", None) => (same_date && of("BYMONTH").is_none()).then_some(Repeat::Monthly),
        ("YEARLY", None) => same_date.then_some(Repeat::Yearly),
        _ => None,
    }
}
/// What a yearly day is about, from what Google says or else from its name.
fn kind_of(e: &Value) -> &'static str {
    match e["birthdayProperties"]["type"].as_str() {
        Some("birthday" | "self") => return "birthday",
        Some("anniversary") => return "anniversary",
        _ => {}
    }
    let name = e["summary"].as_str().unwrap_or_default().to_lowercase();
    let name: String = name.chars().filter(|c| *c != ' ').collect();
    let says = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if says(&["doğumgünü", "dogumgunu", "birthday", "geburtstag"]) {
        "birthday"
    } else if says(&["yıldönümü", "yildonumu", "anniversary"]) {
        "anniversary"
    } else {
        "other"
    }
}
/// A contact's birthday has the same key from Contacts and from Calendar.
fn key_of(e: &Value) -> String {
    let about = &e["birthdayProperties"];
    match about["contact"].as_str() {
        Some(contact) if about["type"].as_str().is_none_or(|t| t == "birthday") => {
            format!("google:{contact}")
        }
        _ => format!("google:event:{}", e["id"].as_str().unwrap_or_default()),
    }
}
fn people(list: &[Value]) -> Vec<Found> {
    let mut all = vec![];
    for p in list {
        let (Some(name), Some(id)) = (
            p["names"][0]["displayName"].as_str(),
            p["resourceName"].as_str(),
        ) else {
            continue;
        };
        let read = |date: &Value| {
            let number = |key: &str| date[key].as_u64().map(|n| n as u32).filter(|n| *n > 0);
            Some((number("month")?, number("day")?, date["year"].as_i64()))
        };
        let mut push = |key: String, kind, name: String, (month, day, year)| {
            let what = What::Yearly(Day {
                kind,
                name,
                month,
                day,
                year,
            });
            all.push(Found {
                key,
                what,
                replaces: vec![],
            });
        };
        for (i, e) in p["events"].as_array().into_iter().flatten().enumerate() {
            let Some(date) = read(&e["date"]) else {
                continue;
            };
            let kind = if e["type"] == "anniversary" {
                "anniversary"
            } else {
                "other"
            };
            let name = match e["formattedType"].as_str() {
                Some(what) if kind == "other" => format!("{name} · {what}"),
                _ => name.to_owned(),
            };
            let what = e["type"]
                .as_str()
                .map_or_else(|| i.to_string(), str::to_owned);
            push(
                format!("google:{id}:{what}:{}-{}", date.0, date.1),
                kind,
                name,
                date,
            );
        }
        let birthdays = p["birthdays"].as_array().into_iter().flatten();
        if let Some(date) = birthdays.filter_map(|b| read(&b["date"])).next() {
            push(format!("google:{id}"), "birthday", name.into(), date);
        }
    }
    all
}
/// Series come in once and repeat here; everything else as the single days of the next year.
fn events(series: &[Value], single: &[Value], notes: &[Doc]) -> Vec<Found> {
    let wanted = |e: &&Value| {
        e["status"] != "cancelled" && e["summary"].as_str().is_some_and(|s| !s.is_empty())
    };
    let now = local(today().and_time(NaiveTime::MIN));
    let title = |e: &Value| e["summary"].as_str().unwrap_or_default().to_owned();
    let text = |e: &Value| {
        let parts = ["location", "description"].map(|k| e[k].as_str().unwrap_or_default());
        let text = parts
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        text.chars().take(4000).collect::<String>()
    };
    let (mut all, mut known) = (vec![], HashSet::new());
    for e in series.iter().filter(wanted) {
        let (Some(first), Some(repeat), Some(id)) = (start_of(e), repeat_of(e), e["id"].as_str())
        else {
            continue;
        };
        known.insert(id);
        let days = format!("google:event:{id}_");
        let replaces = notes
            .iter()
            .filter(|n| words(n, "source").starts_with(&days));
        let replaces = replaces.map(|n| words(n, "id").to_owned()).collect();
        let whole_day = is_whole_day(e);
        let what = if repeat == Repeat::Yearly && whole_day {
            // The year of the first event is not always the year of birth, so no age is made up from it.
            What::Yearly(Day {
                kind: kind_of(e),
                name: title(e),
                month: first.month(),
                day: first.day(),
                year: None,
            })
        } else {
            let day = matches!(repeat, Repeat::Monthly | Repeat::Yearly).then(|| first.day());
            let next = if first >= now {
                Some(first)
            } else {
                next_occurrence(first, repeat, now - chrono::TimeDelta::milliseconds(1), day)
            };
            let Some(at) = next else { continue };
            What::Event {
                title: title(e),
                text: text(e),
                at,
                whole_day,
                repeat,
                day,
            }
        };
        all.push(Found {
            key: key_of(e),
            what,
            replaces,
        });
    }
    for e in single.iter().filter(wanted) {
        let (Some(at), Some(id)) = (start_of(e), e["id"].as_str()) else {
            continue;
        };
        if e["recurringEventId"]
            .as_str()
            .is_some_and(|s| known.contains(s))
        {
            continue;
        }
        let what = What::Event {
            title: title(e),
            text: text(e),
            at,
            whole_day: is_whole_day(e),
            repeat: Repeat::None,
            day: None,
        };
        all.push(Found {
            key: format!("google:event:{id}"),
            what,
            replaces: vec![],
        });
    }
    all
}
/// A question's whole answer, page after page.
async fn whole(client: &Client, token: &str, url: &str, key: &str) -> Result<Vec<Value>, Error> {
    let (mut all, mut next) = (vec![], String::new());
    for _ in 0..PAGES {
        let mut page = client.at_google(&format!("{url}{next}"), token).await?;
        if let Value::Array(list) = page[key].take() {
            all.extend(list);
        }
        match page["nextPageToken"].as_str() {
            Some(t) if !t.is_empty() => {
                let t: String = url::form_urlencoded::byte_serialize(t.as_bytes()).collect();
                next = format!("&pageToken={t}");
            }
            _ => break,
        }
    }
    Ok(all)
}
async fn look(
    account: Account,
    token: &str,
    contacts: bool,
    calendar: bool,
) -> Result<Vec<Found>, Error> {
    let client = account.client();
    let notes = client.records("notes");
    let mut found = vec![];
    if contacts {
        let url = "https://people.googleapis.com/v1/people/me/connections?personFields=names,birthdays,events&pageSize=1000";
        found.extend(people(&whole(&client, token, url, "connections").await?));
    }
    if calendar {
        let stamp = |d: NaiveDate| {
            local(d.and_time(NaiveTime::MIN))
                .to_utc()
                .format("%Y-%m-%dT%H:%M:%SZ")
                .to_string()
        };
        let (from, to) = (
            stamp(today()),
            stamp(
                today()
                    .checked_add_days(Days::new(365))
                    .unwrap_or_else(|| add(today(), 365)),
            ),
        );
        let url = "https://www.googleapis.com/calendar/v3/calendars/primary/events?maxResults=2500";
        let series = whole(
            &client,
            token,
            &format!("{url}&singleEvents=false&timeMin={from}"),
            "items",
        )
        .await?;
        let single =
            format!("{url}&singleEvents=true&orderBy=startTime&timeMin={from}&timeMax={to}");
        found.extend(events(
            &series,
            &whole(&client, token, &single, "items").await?,
            &notes,
        ));
    }
    // A contact's birthday is in Contacts and in Calendar; the first, with the year, counts.
    let mut have: HashSet<String> = notes
        .iter()
        .map(|n| words(n, "source").to_owned())
        .collect();
    found.retain(|f| have.insert(f.key.clone()));
    Ok(found)
}
/// Asks what to bring in, gets the leave from Google, then shows what was found to pick from.
#[component]
pub fn GoogleImport(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let (mut contacts, mut calendar) = (use_signal(|| true), use_signal(|| true));
    let mut busy = use_signal(|| false);
    let mut said = use_signal(String::new);
    let mut found = use_signal(Vec::<(Found, bool)>::new);
    let ask = move |_| async move {
        let wanted = [(contacts(), CONTACTS), (calendar(), CALENDAR)];
        let scopes: Vec<&str> = wanted.iter().filter(|s| s.0).map(|s| s.1).collect();
        busy.set(true);
        said.set(String::new());
        let text = match platform::google_token(&scopes.join(" ")).await {
            None => t("occasions.izin_verilmedi"),
            Some(token) => {
                said.set(t("admin.yukleniyor"));
                match look(account, &token, contacts(), calendar()).await {
                    Ok(list) if list.is_empty() => t("occasions.yeni_bir_sey_yok"),
                    Ok(list) => {
                        found.set(list.into_iter().map(|f| (f, true)).collect());
                        String::new()
                    }
                    Err(_) => t("occasions.google_hatasi"),
                }
            }
        };
        said.set(text);
        busy.set(false);
    };
    let keep = move |_| {
        let place = account.place("notes");
        let chosen: Vec<Found> = found
            .peek()
            .iter()
            .filter(|f| f.1)
            .map(|f| f.0.clone())
            .collect();
        let mut n = 0;
        for f in chosen {
            if account.put_in("notes", f.note(), place.clone()) {
                n += 1;
                for id in &f.replaces {
                    account.remove("notes", id);
                }
            }
        }
        account.say(with("occasions.aktarildi", n));
        onclose(());
    };
    let all = found.read().iter().all(|f| f.1);
    let none = !found.read().iter().any(|f| f.1);
    rsx! {
        Sheet { title: if found.read().is_empty() { t("occasions.googledan_aktar") } else { with("occasions.bulunanlar", found.read().len()) }, class: "wide-sheet", onclose,
            if found.read().is_empty() {
                p { class: "hint", {t("occasions.google_aciklama")} }
                Check { label: t("occasions.kisilerdeki_dogum_gunleri"), on: contacts(), disabled: busy(), onchange: move |v| contacts.set(v) }
                Check { label: t("occasions.takvim_etkinlikleri"), on: calendar(), disabled: busy(), onchange: move |v| calendar.set(v) }
                if !said().is_empty() { p { class: "hint", role: "status", "{said}" } }
                div { class: "row foot", span { class: "spacer" }
                    button { class: "btn", r#type: "button", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                    button { class: "btn primary", r#type: "button", disabled: busy() || !(contacts() || calendar()), onclick: ask, {t("occasions.devam")} }
                }
            } else {
                Check { label: t("fridge.tumu"), on: all, onchange: move |v| found.write().iter_mut().for_each(|f| f.1 = v) }
                div { class: "statement-list",
                    for (i, (f, on)) in found().into_iter().enumerate() {
                        div { key: "{f.key}", class: "statement-row",
                            label { class: "check-row", input { r#type: "checkbox", checked: on, oninput: move |e| found.write()[i].1 = e.checked() } span { class: "grow", {f.label()} } span { class: "muted", {f.detail()} } }
                        }
                    }
                }
                div { class: "row foot", span { class: "spacer" }
                    button { class: "btn", r#type: "button", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                    button { class: "btn primary", r#type: "button", disabled: none, onclick: keep, {t("occasions.aktar")} }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn series(rule: &str, start: Value) -> Value {
        json!({"id": "s", "summary": "x", "recurrence": [rule], "start": start})
    }
    #[test]
    fn repeats() {
        // A Tuesday
        let of = |rule: &str| {
            repeat_of(&series(
                &format!("RRULE:{rule}"),
                json!({"date": "2027-01-05"}),
            ))
        };
        assert_eq!(of("FREQ=DAILY"), Some(Repeat::Daily));
        assert_eq!(of("FREQ=WEEKLY;BYDAY=TU;WKST=MO"), Some(Repeat::Weekly));
        assert_eq!(
            of("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"),
            Some(Repeat::Weekdays)
        );
        assert_eq!(of("FREQ=MONTHLY;BYMONTHDAY=5"), Some(Repeat::Monthly));
        assert_eq!(of("FREQ=YEARLY"), Some(Repeat::Yearly));
        for rule in [
            "FREQ=WEEKLY;INTERVAL=2",
            "FREQ=WEEKLY;BYDAY=WE",
            "FREQ=MONTHLY;BYDAY=1TU",
            "FREQ=DAILY;COUNT=3",
            "FREQ=YEARLY;BYMONTH=5",
            "FREQ=HOURLY",
        ] {
            assert_eq!(of(rule), None, "{rule}");
        }
    }
    #[test]
    fn from_the_calendar() {
        let day = json!({"date": "2020-01-05"});
        let list = [
            json!({"id": "b", "summary": "Ayşe doğum günü", "recurrence": ["RRULE:FREQ=YEARLY"], "start": day}),
            json!({"id": "c", "summary": "Ali", "recurrence": ["RRULE:FREQ=YEARLY"], "start": day, "birthdayProperties": {"type": "birthday", "contact": "people/1"}}),
            json!({"id": "d", "summary": "Spor", "recurrence": ["RRULE:FREQ=DAILY"], "start": {"dateTime": "2020-01-05T18:00:00+03:00"}}),
            json!({"id": "gone", "summary": "x", "status": "cancelled", "start": day}),
        ];
        let single = [
            json!({"id": "d_1", "summary": "Spor", "recurringEventId": "d", "start": {"dateTime": "2030-01-05T18:00:00+03:00"}}),
            json!({"id": "one", "summary": "Diş", "location": "Merkez", "description": "Kontrol", "start": {"dateTime": "2030-01-05T18:00:00+03:00"}}),
        ];
        let old = json!({"id": "n1", "source": "google:event:d_20200106"});
        let found = events(&list, &single, &[old.as_object().unwrap().clone()]);
        let keys: Vec<&str> = found.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "google:event:b",
                "google:people/1",
                "google:event:d",
                "google:event:one"
            ]
        );
        assert!(
            matches!(&found[0].what, What::Yearly(d) if d.kind == "birthday" && d.year.is_none())
        );
        assert_eq!(found[2].replaces, ["n1"]);
        assert!(
            matches!(&found[2].what, What::Event { at, repeat: Repeat::Daily, .. } if *at >= local(today().and_time(NaiveTime::MIN)))
        );
        assert!(matches!(&found[3].what, What::Event { text, .. } if text == "Merkez\n\nKontrol"));
    }
    #[test]
    fn from_the_contacts() {
        let found = people(&[
            json!({"resourceName": "people/1", "names": [{"displayName": "Ali"}], "birthdays": [{}, {"date": {"month": 2, "day": 29, "year": 1990}}], "events": [{"type": "anniversary", "date": {"month": 5, "day": 1}}, {"formattedType": "Mezuniyet", "date": {"month": 6, "day": 2}}]}),
            json!({"resourceName": "people/2", "birthdays": [{"date": {"month": 1, "day": 1}}]}),
        ]);
        let said: Vec<_> = found
            .iter()
            .map(|f| (f.key.as_str(), f.label(), f.detail()))
            .collect();
        assert_eq!(
            said,
            [
                (
                    "google:people/1:anniversary:5-1",
                    "💍 Ali".into(),
                    "01.05".into()
                ),
                (
                    "google:people/1:1:6-2",
                    "⭐ Ali · Mezuniyet".into(),
                    "02.06".into()
                ),
                ("google:people/1", "🎂 Ali".into(), "29.02.1990".into()),
            ]
        );
    }
}
