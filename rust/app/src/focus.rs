//! The focus timer: focus, a short break, and a long one after every few sessions. Phases end at a time of the clock
//! instead of counting down, so a closed app still lands on the right moment (web/src/focus.ts, focus-timer.ts).
use crate::{
    language::{self, t, with, with_two},
    notes::title_of,
    plan::{
        dates::{add, iso, parse, today},
        items::{is_mine, is_todo, on, words},
    },
    platform,
    session::Account,
    ui::{Choice, Field, Icon, icon},
};
use chrono::{DateTime, Local, NaiveDate};
use dioxus::prelude::*;
use reminote_client::Doc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{collections::BTreeMap, time::Duration};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    #[default]
    Focus,
    Short,
    Long,
}
impl Phase {
    fn label(self) -> String {
        t(match self {
            Self::Focus => "focus.phase_focus",
            Self::Short => "focus.phase_short",
            Self::Long => "focus.phase_long",
        })
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    #[default]
    Idle,
    Running,
    Paused,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    id: String,
    coll: String,
    title: String,
}
/// As the shared calculation (rust/core) reads and writes it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct State {
    phase: Phase,
    status: Status,
    /// Focus sessions since the last long break.
    round: u64,
    /// Milliseconds, here and below.
    ends_at: Option<f64>,
    left: Option<f64>,
    total: Option<f64>,
    started_at: Option<f64>,
    task: Option<Task>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    focus: u32,
    short: u32,
    long: u32,
    every: u32,
    auto_start: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            focus: 25,
            short: 5,
            long: 15,
            every: 4,
            auto_start: false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Finished {
    phase: Phase,
    started_at: f64,
    ended_at: f64,
    minutes: f64,
}
impl State {
    fn length(&self, s: &Settings) -> f64 {
        let minutes = match self.phase {
            Phase::Focus => s.focus,
            Phase::Short => s.short,
            Phase::Long => s.long,
        };
        // Changed settings do not move a phase that has begun.
        self.total
            .filter(|_| self.status != Status::Idle)
            .unwrap_or(f64::from(minutes) * 60_000.)
    }
    fn left(&self, s: &Settings, now: f64) -> f64 {
        match self.status {
            Status::Idle => self.length(s),
            Status::Running => (self.ends_at.unwrap_or(now) - now).max(0.),
            Status::Paused => self.left.unwrap_or(0.),
        }
    }
    fn toggle(mut self, s: &Settings, now: f64) -> Self {
        match self.status {
            Status::Running => {
                self.left = Some(self.left(s, now));
                self.ends_at = None;
                self.status = Status::Paused;
            }
            Status::Paused => {
                self.ends_at = Some(now + self.left.unwrap_or(0.));
                self.left = None;
                self.status = Status::Running;
            }
            Status::Idle => {
                let total = self.length(s);
                (self.total, self.ends_at, self.started_at) =
                    (Some(total), Some(now + total), Some(now));
                self.status = Status::Running;
            }
        }
        self
    }
    fn stopped(self) -> Self {
        Self {
            phase: self.phase,
            round: self.round,
            task: self.task,
            ..Self::default()
        }
    }
    /// Begins this phase again, or the whole cycle when nothing runs.
    fn reset(self) -> Self {
        if self.status == Status::Idle {
            Self {
                task: self.task,
                ..Self::default()
            }
        } else {
            self.stopped()
        }
    }
    /// Leaves this phase early; it is not recorded.
    fn skip(mut self, s: &Settings) -> Self {
        (self.phase, self.round) = match self.phase {
            Phase::Focus if self.round + 1 >= u64::from(s.every) => (Phase::Long, self.round + 1),
            Phase::Focus => (Phase::Short, self.round + 1),
            Phase::Short => (Phase::Focus, self.round),
            Phase::Long => (Phase::Focus, 0),
        };
        self.stopped()
    }
    fn advance(self, s: &Settings, now: f64) -> (Self, Vec<Finished>) {
        if self.status != Status::Running || self.ends_at.is_none_or(|e| e > now) {
            return (self, vec![]);
        }
        let done = reminote_core::advance(&json!({"state": self, "settings": s, "now": now}));
        let read = |mut v: serde_json::Value| {
            Some((
                serde_json::from_value(v["state"].take()).ok()?,
                serde_json::from_value(v["finished"].take()).ok()?,
            ))
        };
        done.and_then(read).unwrap_or((self.stopped(), vec![]))
    }
}
/// "24:59", or "1:02:03" past an hour; a second that has begun counts as a whole one.
fn clock(ms: f64) -> String {
    let all = (ms / 1000.).ceil().max(0.) as u64;
    let (h, m, s) = (all / 3600, all % 3600 / 60, all % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}
fn now() -> f64 {
    Local::now().timestamp_millis() as f64
}
/// The timer of the whole window; it goes on behind every screen.
#[derive(Clone, Copy)]
pub struct Timer {
    state: Signal<State>,
    settings: Signal<Settings>,
    now: Signal<f64>,
}
impl Timer {
    pub fn new() -> Self {
        let kept = |name: &str| platform::kept(name).unwrap_or_default();
        Self {
            state: Signal::new(serde_json::from_str(&kept("focus-state")).unwrap_or_default()),
            settings: Signal::new(
                serde_json::from_str(&kept("focus-settings")).unwrap_or_default(),
            ),
            now: Signal::new(now()),
        }
    }
    fn set(mut self, state: State) {
        platform::keep("focus-state", &json!(state).to_string());
        self.now.set(now());
        self.state.set(state);
    }
    fn change(self, to: impl FnOnce(State, &Settings) -> State) {
        // Read before it is set: both at once is not allowed.
        let next = to(self.state.peek().clone(), &self.settings.peek());
        self.set(next);
    }
    /// Ends the phases that are over, records them and says so.
    pub async fn run(mut self, account: Account) {
        loop {
            platform::sleep(Duration::from_secs(1)).await;
            // Until the account's records are open a finished phase waits.
            if self.state.peek().status != Status::Running || !account.client().is_ready() {
                continue;
            }
            self.now.set(now());
            let (next, finished) = self
                .state
                .peek()
                .clone()
                .advance(&self.settings.peek(), now());
            let Some(last) = finished.last() else {
                continue;
            };
            for f in finished.iter().filter(|f| f.phase == Phase::Focus) {
                // Named after its beginning, so that another window saving the same session makes no second one.
                let mut record = json!({"id": format!("focus-{}", f.started_at), "started_at": DateTime::from_timestamp_millis(f.started_at as i64).map(|d| iso(d.into())), "minutes": f.minutes, "kind": "focus"});
                if let Some(task) = &next.task {
                    (record["task_id"], record["task_coll"], record["task_title"]) =
                        (json!(task.id), json!(task.coll), json!(task.title));
                }
                account.put("focus", record.as_object().cloned().unwrap_or_default());
            }
            // One noticed late (the app was closed) is recorded, but not announced.
            if now() - last.ended_at < 300_000. {
                let title = t(if last.phase == Phase::Focus {
                    "focus.focus_done"
                } else {
                    "focus.break_done"
                });
                let body = with(
                    if next.status == Status::Running {
                        "focus.next_started"
                    } else {
                        "focus.next_up"
                    },
                    next.phase.label(),
                );
                platform::notify(&title, &body);
                account.say(format!("{title} · {body}"));
            }
            self.set(next);
        }
    }
}
/// The running time, at the top of every screen.
#[component]
pub fn Pill(onopen: EventHandler<()>) -> Element {
    let timer = use_context::<Timer>();
    let state = (timer.state)();
    if state.status == Status::Idle {
        return rsx! {};
    }
    let text = clock(state.left(&(timer.settings)(), (timer.now)()));
    let class = if state.status == Status::Paused {
        "focus-pill paused"
    } else {
        "focus-pill"
    };
    rsx! { button { class: "{class}", title: with("focus.pill_label", state.phase.label()), onclick: move |_| onopen(()), Icon { d: icon::TIMER } span { "{text}" } } }
}
/// Minutes of focus and sessions for each of the last seven days, the oldest first.
fn week(records: &[Doc], today: NaiveDate) -> Vec<(NaiveDate, f64, usize)> {
    let mut days: BTreeMap<NaiveDate, (f64, usize)> =
        (0..7).map(|n| (add(today, n - 6), (0., 0))).collect();
    for r in records {
        let minutes = r.get("minutes").and_then(serde_json::Value::as_f64);
        if let Some((at, minutes)) = parse(words(r, "started_at")).zip(minutes)
            && let Some(day) = days.get_mut(&at.date_naive())
        {
            day.0 += minutes;
            day.1 += 1;
        }
    }
    days.into_iter().map(|(d, (m, n))| (d, m, n)).collect()
}
#[component]
pub fn Focus() -> Element {
    let account = use_context::<Account>();
    let timer = use_context::<Timer>();
    let mut setting = use_signal(|| false);
    let (state, settings, now) = ((timer.state)(), (timer.settings)(), (timer.now)());
    let client = account.records();
    let me = client.uid().unwrap_or_default();
    let mut tasks: Vec<(String, String)> = vec![(String::new(), t("focus.no_task"))];
    tasks.extend(
        client
            .records("notes")
            .iter()
            .filter(|n| is_todo(n) && !on(n, "is_done"))
            .map(|n| (format!("notes/{}", words(n, "id")), title_of(n))),
    );
    tasks.extend(
        client
            .records("plans")
            .iter()
            .filter(|c| words(c, "type") == "card" && !on(c, "done") && is_mine(c, &me))
            .map(|c| {
                (
                    format!("plans/{}", words(c, "id")),
                    words(c, "title").to_owned(),
                )
            }),
    );
    let task = state
        .task
        .as_ref()
        .map(|t| format!("{}/{}", t.coll, t.id))
        .unwrap_or_default();
    if let Some(now) = state
        .task
        .as_ref()
        .filter(|_| !tasks.iter().any(|t| t.0 == task))
    {
        tasks.push((task.clone(), now.title.clone()));
    }
    let names = tasks.clone();
    let choose = move |chosen: String| {
        let title = names
            .iter()
            .find(|t| t.0 == chosen)
            .map(|t| t.1.clone())
            .unwrap_or_default();
        let task = chosen.split_once('/').map(|(coll, id)| Task {
            id: id.into(),
            coll: coll.into(),
            title,
        });
        timer.change(|s, _| State { task, ..s });
    };
    let mut records = client.records("focus");
    records.sort_by(|a, b| words(b, "started_at").cmp(words(a, "started_at")));
    let days = week(&records, today());
    let (minutes, sessions) = days.last().map_or((0., 0), |d| (d.1, d.2));
    let most = days.iter().map(|d| d.1).fold(1., f64::max);
    let all: f64 = days.iter().map(|d| d.1).sum();
    let length = |m: f64| crate::plan::card::duration(m);
    let (left, total) = (state.left(&settings, now), state.length(&settings));
    let bar = 289.03 * (1. - left / total).clamp(0., 1.);
    let circle = "M50 4a46 46 0 0 1 0 92a46 46 0 0 1 0-92";
    let (label, sign) = match state.status {
        Status::Running => ("focus.pause", icon::PAUSE),
        Status::Paused => ("focus.resume", icon::PLAY),
        Status::Idle => ("focus.start", icon::PLAY),
    };
    let under = match state
        .ends_at
        .and_then(|e| DateTime::from_timestamp_millis(e as i64))
    {
        Some(at) if state.status == Status::Running => with(
            "focus.ends_at",
            language::time(DateTime::<Local>::from(at).time()),
        ),
        _ if state.status == Status::Paused => t("focus.paused"),
        _ => state.phase.label(),
    };
    rsx! {
        div { class: "focus-layout",
            section { class: "focus-timer-card",
                div { class: "seg focus-phases", role: "group", aria_label: t("focus.phase"), for p in [Phase::Focus, Phase::Short, Phase::Long] { span { class: if p == state.phase { "on" }, {p.label()} } } }
                div { class: if state.phase == Phase::Focus { "focus-ring" } else { "focus-ring phase-short" },
                    svg { class: "rest", view_box: "0 0 100 100", width: "280", height: "280", fill: "none", stroke: "currentColor", stroke_width: "4", "aria-hidden": "true", path { d: circle } }
                    if bar > 0.5 { svg { class: "full", view_box: "0 0 100 100", width: "280", height: "280", fill: "none", stroke: "currentColor", stroke_width: "4", stroke_linecap: "round", "aria-hidden": "true", path { d: circle, stroke_dasharray: "{bar:.1} 300" } } }
                    div { class: "ring-center", span { class: "ring-time", role: "timer", {clock(left)} } span { class: "ring-sub", "{under}" } }
                }
                div { class: "focus-dots", title: with_two("focus.cycle", state.round, settings.every),
                    for n in 0..u64::from(settings.every) { span { key: "{n}", class: if n < state.round { "done" } else if n == state.round && state.phase == Phase::Focus { "now" } } }
                }
                div { class: "focus-controls",
                    button { class: "icon-btn round", aria_label: t("focus.reset"), title: t("focus.reset"), onclick: move |_| timer.change(|s, _| s.reset()), Icon { d: icon::RESET } }
                    button { class: "btn primary focus-main", onclick: move |_| timer.change(|s, settings| s.toggle(settings, self::now())), Icon { d: sign } {t(label)} }
                    button { class: "icon-btn round", aria_label: t("focus.skip"), title: t("focus.skip"), onclick: move |_| timer.change(|s, settings| s.skip(settings)), Icon { d: icon::SKIP } }
                }
                Choice { label: t("focus.task"), value: task, options: tasks, onchoose: choose }
            }
            div { class: "focus-side",
                div { class: "stats",
                    div { class: "stat", div { class: "k", {t("focus.today")} } div { class: "v", {length(minutes)} } }
                    div { class: "stat", div { class: "k", {t("focus.sessions_today")} } div { class: "v", "{sessions}" } }
                    div { class: "stat", div { class: "k", {t("focus.last_7_days")} } div { class: "v", {length(all)} } }
                }
                section { class: "focus-panel", h3 { class: "section-title", {t("focus.last_7_days")} }
                    div { class: "focus-week", for (d, m, _) in days { div { key: "{d}", class: if d == today() { "today" }, title: length(m), div { class: "column-bar", span { style: "height:{(m / most * 100.).round()}%" } } small { {language::weekday(d)} } } } }
                }
                section { class: "focus-panel", h3 { class: "section-title", {t("focus.recent")} }
                    ul { class: "focus-recent",
                        if records.is_empty() { li { class: "none", {t("focus.no_sessions")} } }
                        for r in records.iter().take(8) {
                            li { key: "{words(r, \"id\")}", span { class: "when", {parse(words(r, "started_at")).map(|d| format!("{} {}", language::short_day(d.date_naive()), language::time(d.time()))).unwrap_or_default()} }
                                span { class: "what", {words(r, "task_title")} } span { class: "mins", {length(r.get("minutes").and_then(serde_json::Value::as_f64).unwrap_or_default())} }
                            }
                        }
                    }
                }
                section { class: "focus-panel",
                    button { class: "link", aria_expanded: setting(), onclick: move |_| setting.toggle(), {t("focus.settings")} }
                    if setting() { Setup {} }
                }
            }
        }
    }
}
#[component]
fn Setup() -> Element {
    let mut timer = use_context::<Timer>();
    let s = (timer.settings)();
    let (focus, short, long, every) = (
        use_signal(|| s.focus.to_string()),
        use_signal(|| s.short.to_string()),
        use_signal(|| s.long.to_string()),
        use_signal(|| s.every.to_string()),
    );
    let read = |text: Signal<String>, most: u32| {
        text()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=most).contains(n))
    };
    let values = [
        read(focus, 180),
        read(short, 60),
        read(long, 120),
        read(every, 12),
    ];
    use_effect(move || {
        if let [Some(focus), Some(short), Some(long), Some(every)] = [
            read(focus, 180),
            read(short, 60),
            read(long, 120),
            read(every, 12),
        ] {
            let next = Settings {
                focus,
                short,
                long,
                every,
                ..*timer.settings.peek()
            };
            if next != *timer.settings.peek() {
                platform::keep("focus-settings", &json!(next).to_string());
                timer.settings.set(next);
            }
        }
    });
    rsx! {
        div { class: "fields wide",
            Field { label: t("focus.focus_minutes"), value: focus, bad: values[0].is_none() }
            Field { label: t("focus.short_minutes"), value: short, bad: values[1].is_none() }
            Field { label: t("focus.long_minutes"), value: long, bad: values[2].is_none() }
            Field { label: t("focus.long_every"), value: every, bad: values[3].is_none() }
        }
        label { class: "check-row", input { r#type: "checkbox", checked: s.auto_start, oninput: move |_| {
            let next = Settings { auto_start: !s.auto_start, ..*timer.settings.peek() };
            platform::keep("focus-settings", &json!(next).to_string());
            timer.settings.set(next);
        } } {t("focus.auto_start")} }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_cycle() {
        let s = Settings {
            auto_start: true,
            every: 2,
            ..Settings::default()
        };
        let minute = 60_000.;
        let state = State::default().toggle(&s, 0.);
        assert_eq!(
            (state.left(&s, 10. * minute), state.ends_at),
            (15. * minute, Some(25. * minute))
        );
        let paused = state.clone().toggle(&s, 10. * minute);
        assert_eq!(paused.toggle(&s, 30. * minute).ends_at, Some(45. * minute));
        let (next, done) = state.clone().advance(&s, 25. * minute + 1000.);
        assert_eq!(
            (
                next.phase,
                next.status,
                next.round,
                next.ends_at,
                done.len()
            ),
            (Phase::Short, Status::Running, 1, Some(30. * minute), 1)
        );
        assert_eq!((done[0].minutes, done[0].started_at), (25., 0.));
        assert_eq!(state.clone().skip(&s).skip(&s).skip(&s).phase, Phase::Long);
        assert_eq!(state.reset().status, Status::Idle);
        assert_eq!(
            [clock(0.), clock(61_001.), clock(3_600_000.)],
            ["00:00", "01:02", "1:00:00"]
        );
    }
}
