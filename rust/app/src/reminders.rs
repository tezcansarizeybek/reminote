//! Reminders while the app is open: to-dos and my cards ring at their time, as a notification of the system and as
//! a card in the corner that stays until it is answered or put off. Putting off is kept in the account, so every
//! device waits. The rules are those of web/src/reminders.ts and snooze.ts. A phone is told what rings in the next
//! days, and does that by itself while the app is closed.
use crate::{
    home::{Screen, Tab},
    house::{
        counters,
        habit::Habit,
        money::{paused, rules},
        recurring,
    },
    language::{self, t, with},
    plan::{
        dates::{add, local},
        editor::{Open, reminds},
        items::{all_day, due, is_mine, is_todo, on, words},
    },
    platform,
    session::Account,
    ui::{Icon, icon},
};
use chrono::{DateTime, Local, NaiveTime, TimeDelta};
use dioxus::prelude::*;
use reminote_client::{Client, Doc, Place};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

/// Reminders missed while the app was closed still show if they are this recent.
const CATCH_UP: i64 = 12 * 3_600_000;
/// Remembered as rung.
const KEPT: usize = 500;
/// How far ahead the phone is told, and of how many. Every time the app is opened it starts from that day.
const AHEAD: (i64, usize) = (14, 100);

#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    /// Stands for this task at this time; the web client makes the same.
    key: String,
    /// The same without having been put off.
    root: String,
    at: i64,
    title: String,
    body: String,
    to: Goal,
}
/// What a reminder opens.
#[derive(Clone, Debug, PartialEq)]
enum Goal {
    Editor(Open),
    Tab(Tab),
}
fn reminders(
    notes: &[Doc],
    plans: &[Doc],
    house: Vec<Reminder>,
    snoozed: &HashMap<String, i64>,
    me: &str,
) -> Vec<Reminder> {
    let make = |d: &Doc, sign: &str, open: Open, place: &str| {
        let (due, before) = (due(d)?, reminds(d)?);
        let at = due.timestamp_millis() - before * 60_000;
        let key = format!("{sign}:{}@{at}", words(d, "id"));
        let day = language::short_day(due.date_naive());
        let time = if all_day(d) {
            day
        } else {
            format!("{day} {}", language::time(due.time()))
        };
        let title = Some(words(d, "title"))
            .filter(|t| !t.is_empty())
            .map_or_else(|| t("notes.gorev"), str::to_owned);
        Some(Reminder {
            root: key.clone(),
            key,
            at,
            title,
            body: format!("{place}{time}"),
            to: Goal::Editor(open),
        })
    };
    let todos = notes
        .iter()
        .filter(|n| is_todo(n) && !on(n, "is_done"))
        .filter_map(|n| make(n, "n", Open::Task(words(n, "id").into()), ""));
    let cards = plans
        .iter()
        .filter(|c| words(c, "type") == "card" && !on(c, "done") && is_mine(c, me))
        .filter_map(|c| {
            let board = plans
                .iter()
                .find(|b| words(b, "id") == words(c, "board_id"));
            let place = board
                .map(|b| format!("{} · ", words(b, "title")))
                .unwrap_or_default();
            make(c, "c", Open::Card(words(c, "id").into()), &place)
        });
    let mut all: Vec<Reminder> = todos.chain(cards).chain(house).collect();
    let again: Vec<Reminder> = all
        .iter()
        .filter_map(|r| {
            let at = *snoozed.get(&r.key)?;
            Some(Reminder {
                key: format!("z:{}@{at}", r.key),
                at,
                ..r.clone()
            })
        })
        .collect();
    all.extend(again);
    all
}
/// Habits of today, payments to come and counted days, under the names the web client gives them.
fn of_the_house(
    now: DateTime<Local>,
    habits: Vec<Doc>,
    expenses: &[Doc],
    counters: &[Doc],
) -> Vec<Reminder> {
    let make = |key: String, at: i64, title: String, body: String, tab: Tab| Reminder {
        root: key.clone(),
        key,
        at,
        title,
        body,
        to: Goal::Tab(tab),
    };
    let mut all = vec![];
    for h in habits.into_iter().map(Habit) {
        let times = h.rings().len();
        let title = format!("{} {}", words(&h.0, "emoji"), words(&h.0, "name"))
            .trim()
            .to_owned();
        for (i, minute) in h.open_rings(now) {
            let at = local(
                now.date_naive().and_time(NaiveTime::default()) + TimeDelta::minutes(minute.into()),
            )
            .timestamp_millis();
            let (mut key, mut body) = (
                format!("habit:{}:{}", words(&h.0, "id"), now.date_naive()),
                t("habits.hatirlatma"),
            );
            if times > 1 {
                key += &format!(":{i}");
                body += &format!(" · {}/{times}", i + 1);
            }
            all.push(make(key, at, title.clone(), body, Tab::Habits));
        }
    }
    for r in rules(expenses).iter().filter(|r| !paused(r)) {
        if let (Some(at), Some(next)) = (recurring::remind_time(r), recurring::next(r)) {
            let at = at.timestamp_millis();
            let body = format!(
                "{} · {}",
                recurring::price_text(r),
                language::plain_day(next.date_naive())
            );
            all.push(make(
                format!("e:{}@{at}", words(r, "id")),
                at,
                recurring::name(r),
                body,
                Tab::Expenses,
            ));
        }
    }
    for (at, key, title, body) in counters.iter().flat_map(|c| counters::rings(c, now)) {
        all.push(make(key, at.timestamp_millis(), title, body, Tab::Counters));
    }
    all
}
/// When each put off reminder rings again.
fn put_off(client: &Client) -> HashMap<String, i64> {
    client
        .records("snoozes")
        .iter()
        .filter_map(|s| Some((words(s, "key").to_owned(), s.get("until")?.as_i64()?)))
        .collect()
}
/// What is there to ring on that day, as it looks at that moment.
fn all_at(
    now: DateTime<Local>,
    client: &Client,
    snoozed: &HashMap<String, i64>,
    me: &str,
) -> Vec<Reminder> {
    reminders(
        &client.records("notes"),
        &client.records("plans"),
        of_the_house(
            now,
            client.records("habits"),
            &client.records("expenses"),
            &client.records("counters"),
        ),
        snoozed,
        me,
    )
}
/// What rings after `now`, the soonest first and each once. What was put off rings only when that is over.
fn ahead(
    now: i64,
    days: impl Iterator<Item = Vec<Reminder>>,
    snoozed: &HashMap<String, i64>,
) -> Vec<Reminder> {
    let mut seen = HashSet::new();
    let mut all: Vec<Reminder> = days
        .flatten()
        .filter(|r| r.at > now && (r.key.starts_with("z:") || !snoozed.contains_key(&r.key)))
        .filter(|r| seen.insert(r.key.clone()))
        .collect();
    all.sort_by_key(|r| r.at);
    all.truncate(AHEAD.1);
    all
}
/// Tells the phone.
fn tell_ahead(client: &Client, me: &str) {
    let now = Local::now();
    let snoozed = put_off(client);
    let days = (0..AHEAD.0).map(|n| {
        let day = match n {
            0 => now,
            n => local(add(now.date_naive(), n).and_time(NaiveTime::default())),
        };
        all_at(day, client, &snoozed, me)
    });
    let list: Vec<Value> = ahead(now.timestamp_millis(), days, &snoozed)
        .iter()
        .map(|r| json!({"at": r.at, "title": r.title, "body": r.body}))
        .collect();
    platform::ring_ahead(&json!(list).to_string());
}
#[derive(Clone, Copy, PartialEq)]
enum Later {
    Minutes,
    Hour,
    Tomorrow,
}
impl Later {
    fn label(self) -> String {
        match self {
            Self::Minutes => with("tasks.dk", 10),
            Self::Hour => with("tasks.sa", 1),
            Self::Tomorrow => t("tasks.yarin"),
        }
    }
    /// Tomorrow is nine in the morning.
    fn until(self) -> chrono::DateTime<Local> {
        let now = Local::now();
        match self {
            Self::Minutes => now + TimeDelta::minutes(10),
            Self::Hour => now + TimeDelta::hours(1),
            Self::Tomorrow => local(
                add(now.date_naive(), 1)
                    .and_time(NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default()),
            ),
        }
    }
}
/// A record id for a reminder; putting the same one off again changes the same record.
fn snooze_id(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(128)
        .collect()
}
/// Kept apart for each account on this device.
fn store(uid: &str) -> String {
    format!("fired-{uid}")
}
/// What rang and was not answered yet.
#[component]
pub fn Reminders() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let uid = use_hook(|| account.client().uid().unwrap_or_default());
    let mut fired = use_signal(|| -> Vec<String> {
        platform::kept(&store(&uid))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    });
    let mut shown = use_signal(Vec::<Reminder>::new);
    let look = {
        let uid = uid.clone();
        move || {
            let client = account.client();
            if !client.is_ready() {
                return;
            }
            let now = Local::now().timestamp_millis();
            let snoozed = put_off(&client);
            let all = all_at(Local::now(), &client, &snoozed, &uid);
            // Done, deleted, moved or put off elsewhere meanwhile: its card goes too.
            let stays = |r: &Reminder| {
                all.iter().any(|a| a.key == r.key)
                    && snoozed.get(&r.root).is_none_or(|until| *until <= now)
            };
            if shown.peek().iter().any(|r| !stays(r)) {
                shown.write().retain(stays);
            }
            for r in all.iter().filter(|r| r.at <= now && r.at > now - CATCH_UP) {
                if fired.peek().contains(&r.key) {
                    continue;
                }
                fired.write().push(r.key.clone());
                // Put off before this device knew of it: it rings when that is over.
                if !r.key.starts_with("z:") && snoozed.contains_key(&r.key) {
                    continue;
                }
                platform::notify(&r.title, &r.body);
                shown.write().retain(|s| s.root != r.root);
                shown.write().push(r.clone());
            }
            let keep = fired.peek().len().saturating_sub(KEPT);
            fired.write().drain(..keep);
            platform::keep(&store(&uid), &fired.peek().join("\n"));
        }
    };
    use_effect({
        let uid = uid.clone();
        move || {
            // With every change of the records
            let client = account.records();
            if platform::RINGS_AHEAD && client.is_ready() {
                tell_ahead(&client, &uid);
            }
        }
    });
    use_future(move || {
        let mut look = look.clone();
        async move {
            loop {
                look();
                platform::sleep(Duration::from_secs(10)).await;
            }
        }
    });
    let mut later = move |r: &Reminder, how: Later| {
        let (until, id) = (how.until(), snooze_id(&r.root));
        let mut record = account.client().record("snoozes", &id).unwrap_or_default();
        for (key, value) in [
            ("id", json!(id)),
            ("key", json!(r.root)),
            ("until", json!(until.timestamp_millis())),
        ] {
            record.insert(key.into(), value);
        }
        account.save("snoozes", record, &Place::Private);
        shown.write().retain(|s| s.root != r.root);
        account.say(with(
            "reminders.ertelendi",
            format!(
                "{} {}",
                language::short_day(until.date_naive()),
                language::time(until.time())
            ),
        ));
    };
    let list = shown();
    rsx! {
        if !list.is_empty() {
            div { id: "reminders", role: "region", aria_label: t("tasks.hatirlatici"),
                for r in list {
                    section { key: "{r.key}", class: "reminder-card", role: "alert",
                        button { class: "link", onclick: { let r = r.clone(); move |_| { match &r.to { Goal::Editor(open) => screen.editor.set(Some(open.clone())), Goal::Tab(tab) => screen.tab.set(*tab) } shown.write().retain(|s| s.root != r.root) } },
                            b { "{r.title}" } small { "{r.body}" }
                        }
                        button { class: "icon-btn", aria_label: t("create.kapat"), onclick: { let root = r.root.clone(); move |_| shown.write().retain(|s| s.root != root) }, Icon { d: icon::CLOSE } }
                        footer { {t("reminders.ertele")}
                            // A habit, or a counter that rings daily, asks again tomorrow by itself.
                            for how in [Later::Minutes, Later::Hour, Later::Tomorrow].into_iter().filter(|how| *how != Later::Tomorrow || !(r.root.starts_with("habit:") || r.root.contains(":daily:"))) {
                                button { class: "btn small", onclick: { let r = r.clone(); move |_| later(&r, how) }, {how.label()} }
                            }
                        }
                    }
                }
            }
        }
    }
}
/// Browsers ask before they let a page notify.
#[component]
pub fn AskToNotify() -> Element {
    let mut may = use_signal(platform::may_ask_to_notify);
    rsx! {
        if may() {
            div { class: "banner", Icon { d: icon::BELL } span { {t("tasks.bildirim_aciklama")} }
                button { class: "btn primary", onclick: move |_| async move { platform::ask_to_notify().await; may.set(false) }, {t("tasks.bildirimleri_ac")} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::dates::iso;
    use dioxus::core::ScopeId;
    fn doc(v: Value) -> Doc {
        v.as_object().unwrap().clone()
    }
    #[test]
    fn what_rings() {
        VirtualDom::new(|| rsx! {}).in_scope(ScopeId::ROOT, || {
            let at = Local::now();
            let due = iso(at);
            let notes = [
                doc(json!({"id": "a", "kind": "todo", "title": "a", "due_at": due})),
                doc(json!({"id": "b", "kind": "todo", "due_at": due, "remind": 30})),
                doc(json!({"id": "quiet", "kind": "todo", "due_at": due, "remind": null})),
                doc(json!({"id": "done", "kind": "todo", "due_at": due, "is_done": true})),
            ];
            let plans = [
                doc(json!({"id": "B", "type": "board", "title": "Ev"})),
                doc(json!({"id": "c", "type": "card", "board_id": "B", "due_at": due})),
                doc(json!({"id": "theirs", "type": "card", "board_id": "B", "due_at": due, "assignee": "x"})),
            ];
            let ms = at.timestamp_millis();
            let put_off = HashMap::from([(format!("n:a@{ms}"), ms + 600_000)]);
            let all = reminders(&notes, &plans, vec![], &put_off, "me");
            let keys: Vec<_> = all.iter().map(|r| (r.key.clone(), r.at)).collect();
            assert_eq!(keys, [
                (format!("n:a@{ms}"), ms),
                (format!("n:b@{}", ms - 1_800_000), ms - 1_800_000),
                (format!("c:c@{ms}"), ms),
                (format!("z:n:a@{ms}@{}", ms + 600_000), ms + 600_000),
            ]);
            assert!(all[2].body.starts_with("Ev · "));
            assert_eq!(all[3].root, all[0].key);
            assert_eq!(snooze_id("n:a b@1"), "n-a-b-1");
            // Two days that both know of them: each once, the soonest first, and "a" only when it was put off to.
            let days = [all.clone(), all.clone()];
            let next: Vec<_> = ahead(ms - 1, days.into_iter(), &put_off)
                .into_iter()
                .map(|r| r.key)
                .collect();
            assert_eq!(next, [all[2].key.clone(), all[3].key.clone()]);
        });
    }
}
