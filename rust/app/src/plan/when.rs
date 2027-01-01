//! Reads a day and time out of a task's title, in Turkish and English: "yarın 9'da dişçi", "cuma akşamı",
//! "3 gün sonra", "15 ocak 14:30", "next monday at 5pm". The rules are those of web/src/when.ts.
use super::dates::{add, add_months, local};
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeDelta};
use fancy_regex::Regex;
use std::sync::LazyLock;

const WEEKDAYS: [&[&str]; 7] = [
    &["pazar", "sunday"],
    &["pazartesi", "monday"],
    &["salı", "tuesday"],
    &["çarşamba", "wednesday"],
    &["perşembe", "thursday"],
    &["cuma", "friday"],
    &["cumartesi", "saturday"],
];
const MONTHS: [&[&str]; 12] = [
    &["ocak", "january", "jan"],
    &["şubat", "february", "feb"],
    &["mart", "march", "mar"],
    &["nisan", "april", "apr"],
    &["mayıs", "may"],
    &["haziran", "june", "jun"],
    &["temmuz", "july", "jul"],
    &["ağustos", "august", "aug"],
    &["eylül", "september", "sep"],
    &["ekim", "october", "oct"],
    &["kasım", "november", "nov"],
    &["aralık", "december", "dec"],
];
const PARTS: [(&[&str], u32); 6] = [
    (&["sabah", "morning"], 9),
    (&["öğle", "öğlen", "noon"], 12),
    (&["öğleden sonra", "afternoon"], 15),
    (&["akşam", "evening"], 19),
    (&["tonight"], 20),
    (&["gece"], 22),
];
fn place(names: &[&[&str]], name: &str) -> Option<u32> {
    names
        .iter()
        .position(|n| n.contains(&name))
        .map(|i| i as u32)
}
/// Every name, the longest first.
fn one_of(names: &[&[&str]]) -> String {
    let mut all: Vec<&str> = names.iter().flat_map(|n| n.iter().copied()).collect();
    all.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
    all.join("|")
}
/// Turkish case endings: "yarına", "cumaya", "ocak'ta", "9'da".
const END: &str = "(?:['’]?(?:[yn]?[ae]|[dt][ae]))?";
struct Patterns {
    after: Regex,
    day: Regex,
    weekday: Regex,
    next_week: Regex,
    date: Regex,
    numeric: Regex,
    part: Regex,
    clock: Regex,
    written: Regex,
    english_in: Regex,
}
static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    let plain = |body: &str| Regex::new(body).expect("a pattern of ours");
    let re = |body: String| {
        plain(&format!(
            r"(?<![\p{{L}}\p{{N}}])(?:{body})(?![\p{{L}}\p{{N}}])"
        ))
    };
    let (days, months) = (one_of(&WEEKDAYS), one_of(&MONTHS));
    Patterns {
        after: re(format!(r"([0-9]{{1,3}}) (dakika|dk|saat|gün|hafta|ay) sonra{END}|in ([0-9]{{1,3}}) (minutes?|hours?|days?|weeks?|months?)")),
        day: re(format!("bugün{END}|today|öbür gün{END}|yarın{END}|tomorrow")),
        weekday: re(format!("(?:(haftaya|gelecek|önümüzdeki|next)(?: hafta)? |bu |on |this )?({days})(?: günü{END}|{END})")),
        next_week: re("haftaya|gelecek hafta|next week".into()),
        date: re(format!(
            r"([0-9]{{1,2}})(?:st|nd|rd|th)? ({months}){END}(?: ([0-9]{{4}}))?|({months}) ([0-9]{{1,2}})(?:st|nd|rd|th)?(?:,? ([0-9]{{4}}))?"
        )),
        numeric: re(format!(r"([0-9]{{1,2}})[./]([0-9]{{1,2}})[./]([0-9]{{4}}){END}")),
        part: re("(sabah|öğleden sonra|öğlen|öğle|akşam|gece|morning|noon|afternoon|evening|tonight)(?:ları|leri|ı|i|a|e|ya|ye|in|ın)?".into()),
        clock: re(format!(
            r"(?:saat |at )?([0-9]{{1,2}}):([0-9]{{2}})(?: ?(am|pm))?{END}|(?:saat |at )([0-9]{{1,2}})(?:\.([0-9]{{2}}))?(?: ?(am|pm))?{END}|([0-9]{{1,2}}) ?(am|pm)|([0-9]{{1,2}})(?:\.([0-9]{{2}}))?['’][dt][ae]"
        )),
        written: plain("^(saat |at )?0?[0-9]:"),
        english_in: plain(r"(?<!\p{L})ı(?=n [0-9])"),
    }
});

/// What is left of the title: in small letters to look in, and as it was typed.
struct Title {
    small: String,
    typed: Vec<char>,
}
type Found = Vec<Option<String>>;
impl Title {
    /// Letter by letter, so that what is found can be cut out of the title.
    fn new(text: &str) -> Self {
        let small = |c: char| match c {
            'I' => 'ı',
            'İ' => 'i',
            c => {
                let mut small = c.to_lowercase();
                small.next().filter(|_| small.len() == 0).unwrap_or(c)
            }
        };
        let text: Vec<char> = text.chars().collect();
        let lower: String = text.iter().copied().map(small).collect();
        // "In 3 days": the Turkish small letter of I has no dot.
        let small = PATTERNS.english_in.replace_all(&lower, "i").into_owned();
        Self { small, typed: text }
    }
    fn take(&mut self, pattern: &Regex) -> Option<Found> {
        let found = pattern.captures(&self.small).ok()??;
        let all = found.get(0)?;
        let groups = (0..found.len())
            .map(|i| found.get(i).map(|g| g.as_str().to_owned()))
            .collect();
        let (from, length) = (
            self.small[..all.start()].chars().count(),
            all.as_str().chars().count(),
        );
        self.small = format!(
            "{}{}{}",
            &self.small[..all.start()],
            " ".repeat(length),
            &self.small[all.end()..]
        );
        self.typed[from..from + length].fill(' ');
        Some(groups)
    }
    fn rest(&self) -> String {
        let text: String = self.typed.iter().collect();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        text.trim_matches(|c: char| c.is_whitespace() || ",;:–-".contains(c))
            .to_owned()
    }
}
fn number(found: &Found, groups: &[usize]) -> Option<u32> {
    groups
        .iter()
        .find_map(|g| found.get(*g)?.as_ref())
        .and_then(|t| t.parse().ok())
}
fn word<'a>(found: &'a Found, groups: &[usize]) -> Option<&'a str> {
    groups.iter().find_map(|g| found.get(*g)?.as_deref())
}
/// When it is due, and the title without that.
pub fn parse_when(text: &str, now: DateTime<Local>) -> Option<(DateTime<Local>, String)> {
    let p = &*PATTERNS;
    let mut title = Title::new(text);
    let (today, clock_now): (NaiveDate, NaiveDateTime) = (now.date_naive(), now.naive_local());
    // A day that exists; without a year, the next time it comes.
    let dated = |day: u32, month: u32, year: Option<u32>| match year {
        Some(year) => NaiveDate::from_ymd_opt(year as i32, month, day),
        None => {
            let on = NaiveDate::from_ymd_opt(today.year(), month, day)?;
            if on < today {
                NaiveDate::from_ymd_opt(today.year() + 1, month, day)
            } else {
                Some(on)
            }
        }
    };
    let (mut day, mut same_day) = (None, false);
    if let Some(m) = title.take(&p.after) {
        let (n, unit) = (i64::from(number(&m, &[1, 3])?), word(&m, &[2, 4])?);
        let begins = |words: [&str; 2]| words.iter().any(|w| unit.starts_with(w));
        if begins(["dakika", "minute"]) || unit == "dk" {
            return Some((now + TimeDelta::minutes(n), title.rest()));
        }
        if begins(["saat", "hour"]) {
            return Some((now + TimeDelta::hours(n), title.rest()));
        }
        day = Some(if begins(["ay", "month"]) {
            add_months(today, n as i32, today.day())
        } else {
            add(today, if begins(["hafta", "week"]) { n * 7 } else { n })
        });
    }
    if day.is_none()
        && let Some(m) = title.take(&p.numeric)
    {
        day = Some(dated(
            number(&m, &[1])?,
            number(&m, &[2])?,
            number(&m, &[3]),
        )?);
    }
    if day.is_none()
        && let Some(m) = title.take(&p.date)
    {
        let month = place(&MONTHS, word(&m, &[2, 4])?)? + 1;
        day = Some(dated(number(&m, &[1, 5])?, month, number(&m, &[3, 6]))?);
    }
    if day.is_none()
        && let Some(m) = title.take(&p.day)
    {
        let name = word(&m, &[0])?;
        let days = if name.starts_with("bugün") || name.starts_with("today") {
            0
        } else if name.starts_with("öbür") {
            2
        } else {
            1
        };
        day = Some(add(today, days));
    }
    if day.is_none()
        && let Some(m) = title.take(&p.weekday)
    {
        let wanted = i64::from(place(&WEEKDAYS, word(&m, &[2])?)?);
        let now = i64::from(today.weekday().num_days_from_sunday());
        if word(&m, &[1]).is_some() {
            day = Some(add(today, 7 - (now + 6) % 7 + (wanted + 6) % 7));
        } else {
            let ahead = (wanted - now).rem_euclid(7);
            day = Some(add(today, ahead));
            same_day = ahead == 0;
        }
    }
    if day.is_none() && title.take(&p.next_week).is_some() {
        day = Some(add(today, 7));
    }
    let clock = title.take(&p.clock);
    let part = title.take(&p.part).and_then(|m| m.into_iter().nth(1)?);
    if day.is_none() && clock.is_none() && part.is_none() {
        return None;
    }
    let part = part
        .as_deref()
        .and_then(|name| PARTS.iter().find(|p| p.0.contains(&name)));
    let (mut hour, mut minute) = (part.map_or(9, |p| p.1), 0);
    if let Some(m) = &clock {
        hour = number(m, &[1, 4, 7, 9])?;
        minute = number(m, &[2, 5, 10]).unwrap_or(0);
        let half = word(m, &[3, 6, 8]);
        if hour > 23 || minute > 59 || (half.is_some() && !(1..=12).contains(&hour)) {
            return None;
        }
        let late = part.is_some_and(|p| p.1 >= 15);
        // "akşam 8'de"; and nobody plans the dentist for three at night. 03:00 written out means it.
        let written = p.written.is_match(word(m, &[0])?).unwrap_or(false);
        if let Some(half) = half {
            hour = hour % 12 + if half == "pm" { 12 } else { 0 };
        } else if hour < 12
            && ((late && hour > 0) || (part.is_none() && (1..=6).contains(&hour) && !written))
        {
            hour += 12;
        }
    }
    let mut due = day.unwrap_or(today).and_hms_opt(hour, minute, 0)?;
    if due <= clock_now && day.is_none() {
        due += TimeDelta::days(1);
    }
    if due <= clock_now && same_day {
        due += TimeDelta::days(7);
    }
    Some((local(due), title.rest()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    /// What the web client's own code makes of the same titles (tests/when.mts).
    #[test]
    fn same_as_the_web_client() {
        let cases: Value = serde_json::from_str(include_str!("../../tests/when.json")).unwrap();
        for c in cases.as_array().unwrap() {
            let at = NaiveDateTime::parse_from_str(c["now"].as_str().unwrap(), "%Y-%m-%dT%H:%M")
                .unwrap();
            let found = parse_when(c["text"].as_str().unwrap(), local(at));
            let due = found
                .as_ref()
                .map(|f| f.0.naive_local().format("%Y-%m-%dT%H:%M").to_string());
            assert_eq!(
                (due.as_deref(), found.as_ref().map(|f| f.1.as_str())),
                (c["due"].as_str(), c["rest"].as_str()),
                "{c}"
            );
        }
    }
}
