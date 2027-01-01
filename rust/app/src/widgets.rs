//! Small tools for the home screen: clocks, converters, rates, a picture, links. What they remember stays on this device
//! (web/src/widgets-handy.ts, widgets-time.ts, widgets-more.ts).
use crate::{
    amounts::{days_away, number, percent},
    home::{GROUPS, Screen, Tab},
    language::{self, either, t, with, with_two},
    markdown::Markdown,
    notes::title_of,
    pictures::{PICTURES, mime},
    plan::{
        dates::{add, add_months, month_grid, start_of_week, today},
        editor::Open,
        items::{is_special, is_todo, words},
    },
    platform,
    session::Account,
    sky,
    start::{AddLine, Nothing, use_minute},
    sums::{UNITS, calculate, convert, kind_of},
    ui::{Choice, Icon, Line, icon},
    weather::{CITY, NoCity},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use chrono::{Datelike, Local, NaiveDate, TimeDelta, Timelike, Utc};
use chrono_tz::{TZ_VARIANTS, Tz};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{io::Cursor, time::Duration};

fn kept<T: DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_str(&platform::kept(name)?).ok()
}
fn keep(name: &str, value: &impl Serialize) {
    platform::keep(name, &serde_json::to_string(value).unwrap_or_default());
}
fn now() -> i64 {
    Utc::now().timestamp_millis()
}
/// Draws again this often.
fn use_beat(every: u64) -> Signal<i64> {
    let mut at = use_signal(now);
    use_future(move || async move {
        loop {
            platform::sleep(Duration::from_millis(every)).await;
            at.set(now());
        }
    });
    at
}
#[component]
pub fn Calculator() -> Element {
    let mut sum = use_signal(String::new);
    let point = if number(1.1, 1, 1).contains(',') {
        ","
    } else {
        "."
    };
    let keys = [
        "C", "(", ")", "÷", "7", "8", "9", "×", "4", "5", "6", "−", "1", "2", "3", "+", "0", point,
        "%", "=",
    ];
    let result = calculate(&sum())
        .filter(|_| sum().contains(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',')));
    // Without separators, so that it can be worked on.
    let mut finish = move |()| {
        if let Some(n) = calculate(&sum()) {
            sum.set(n.to_string().replace('.', point).replace('-', "−"))
        }
    };
    rsx! {
        div { class: "w-calc",
            Line { value: sum(), hint: "0", oninput: move |v: String| sum.set(v.chars().take(120).collect()), onenter: finish }
            output { {result.map(|n| format!("= {}", number(n, 0, 10))).unwrap_or_default()} }
            div { for k in keys { button { key: "{k}", r#type: "button", class: if k == "=" { "primary" } else if "0123456789.,".contains(k) { "" } else { "op" }, onclick: move |_| match k { "C" => sum.set(String::new()), "=" => finish(()), _ => sum.write().push_str(k) }, "{k}" } } }
        }
    }
}
/// Two values that follow each other.
#[component]
fn Converter(
    lists: (Vec<String>, Vec<String>),
    from: String,
    to: String,
    onchange: EventHandler<(String, String)>,
    result: Callback<f64, Option<f64>>,
) -> Element {
    let mut amount = use_signal(|| "1".to_owned());
    let out = calculate(&amount()).and_then(|n| result.call(n));
    let pairs = |list: Vec<String>| list.into_iter().map(|u| (u.clone(), u)).collect::<Vec<_>>();
    let (a, b) = (from.clone(), to.clone());
    rsx! {
        div { class: "convert",
            Line { value: amount(), hint: "1", oninput: move |v| amount.set(v) }
            Choice { label: String::new(), value: from.clone(), options: pairs(lists.0), onchoose: move |f| onchange((f, b.clone())) }
            output { class: "grow", {out.map_or_else(|| "—".into(), |n| number(n, 0, if n.abs() < 1. { 6 } else { 3 }))} }
            Choice { label: String::new(), value: to.clone(), options: pairs(lists.1), onchoose: move |to| onchange((a.clone(), to)) }
        }
        button { class: "btn small", r#type: "button", onclick: move |_| onchange((to.clone(), from.clone())), Icon { d: icon::REPEAT } {t("widgets.yer_degistir")} }
    }
}
#[component]
pub fn Units() -> Element {
    let mut pair = use_signal(|| {
        kept::<(String, String)>("units")
            .filter(|p| convert(1., &p.0, &p.1).is_some())
            .unwrap_or_else(|| ("km".into(), "mi".into()))
    });
    let (from, to) = pair();
    let all = UNITS
        .iter()
        .flat_map(|k| k.iter().map(|u| u.0.to_owned()))
        .collect();
    let same: Vec<String> = kind_of(&from)
        .unwrap_or_default()
        .iter()
        .map(|u| u.0.to_owned())
        .collect();
    let change = move |(from, to): (String, String)| {
        let kind = kind_of(&from).unwrap_or_default();
        let to = if kind.iter().any(|u| u.0 == to) {
            to
        } else {
            kind.iter()
                .find(|u| u.0 != from)
                .map(|u| u.0.to_owned())
                .unwrap_or_default()
        };
        pair.set((from, to));
        keep("units", &*pair.peek());
    };
    rsx! { Converter { lists: (all, same), from, to, onchange: change, result: move |n| { let p = pair(); convert(n, &p.0, &p.1) } } }
}

// Rates of the European Central Bank and others, through frankfurter.dev; nothing about the user is sent.

const CURRENCIES: [&str; 14] = [
    "TRY", "USD", "EUR", "GBP", "CHF", "JPY", "CNY", "INR", "BRL", "IDR", "CAD", "AUD", "SEK",
    "PLN",
];
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Rates {
    at: i64,
    date: String,
    eur: std::collections::BTreeMap<String, f64>,
}
static RATES: GlobalSignal<Option<Rates>> = Signal::global(|| kept("rates"));
impl Rates {
    fn of(&self, from: &str, to: &str) -> Option<f64> {
        Some(self.eur.get(to)? / self.eur.get(from)?)
    }
    async fn load(account: Account) -> Option<Self> {
        let quotes: Vec<&str> = CURRENCIES.into_iter().filter(|c| *c != "EUR").collect();
        let text = account
            .client()
            .page(&format!(
                "https://api.frankfurter.dev/v2/rates?base=EUR&quotes={}",
                quotes.join(",")
            ))
            .await
            .ok()?;
        let rows: Vec<Value> = serde_json::from_str(&text).ok()?;
        let date = rows.first()?["date"].as_str()?.to_owned();
        let quoted = rows.iter().filter_map(|r| {
            Some((
                r["quote"].as_str()?.to_owned(),
                r["rate"].as_f64().filter(|r| *r > 0.)?,
            ))
        });
        Some(Self {
            at: now(),
            date,
            eur: quoted.chain([("EUR".to_owned(), 1.)]).collect(),
        })
    }
}
/// True when there are none and none can be had.
fn use_rates() -> Signal<bool> {
    let account = use_context::<Account>();
    let mut failed = use_signal(|| false);
    use_future(move || async move {
        loop {
            if RATES
                .peek()
                .as_ref()
                .is_none_or(|r| now() - r.at > 3 * 3_600_000)
            {
                let fresh = Rates::load(account).await;
                failed.set(fresh.is_none());
                if let Some(r) = fresh {
                    keep("rates", &r);
                    *RATES.write() = Some(r);
                }
            }
            platform::sleep(Duration::from_secs(900)).await;
        }
    });
    failed
}
fn home_currency() -> &'static str {
    match language::current() {
        "tr" => "TRY",
        "en" => "USD",
        "zh-CN" => "CNY",
        "hi" | "mr" | "bn" => "INR",
        "pt" => "BRL",
        "id" => "IDR",
        _ => "EUR",
    }
}
#[component]
fn Source(date: String) -> Element {
    let day = date
        .parse::<NaiveDate>()
        .map(language::short_day)
        .unwrap_or_default();
    rsx! { p { class: "w-source", span { "{day}" } a { href: "https://frankfurter.dev/", target: "_blank", rel: "noopener", "Frankfurter" } } }
}
#[component]
pub fn Exchange() -> Element {
    let failed = use_rates();
    let mut pair = use_signal(|| {
        kept::<(String, String)>("exchange").unwrap_or_else(|| {
            (
                if home_currency() == "USD" {
                    "EUR"
                } else {
                    "USD"
                }
                .into(),
                home_currency().into(),
            )
        })
    });
    let (from, to) = pair();
    let all: Vec<String> = CURRENCIES.iter().map(|c| (*c).to_owned()).collect();
    let Some(r) = RATES() else {
        let why = if failed() {
            "weather.alinamadi"
        } else {
            "admin.yukleniyor"
        };
        return rsx! { Nothing { key_of: why } };
    };
    rsx! {
        Converter { lists: (all.clone(), all), from, to, onchange: move |p| { pair.set(p); keep("exchange", &*pair.peek()) }, result: move |n| { let p = pair(); RATES().and_then(|r| Some(n * r.of(&p.0, &p.1)?)) } }
        Source { date: r.date }
    }
}
#[component]
pub fn RateList() -> Element {
    let failed = use_rates();
    let mut base = use_signal(|| {
        kept::<String>("rates-base")
            .filter(|b| CURRENCIES.contains(&b.as_str()))
            .unwrap_or_else(|| home_currency().into())
    });
    let Some(r) = RATES() else {
        let why = if failed() {
            "weather.alinamadi"
        } else {
            "admin.yukleniyor"
        };
        return rsx! { Nothing { key_of: why } };
    };
    let rows: Vec<(&str, f64)> = ["USD", "EUR", "GBP", "CHF", "TRY"]
        .into_iter()
        .filter(|c| *c != base())
        .take(4)
        .filter_map(|c| Some((c, r.of(c, &base())?)))
        .collect();
    rsx! {
        ul { class: "w-list w-rates", for (c, n) in rows { li { key: "{c}", b { "{c}" } span { class: "grow" } strong { {number(n, 0, if n < 10. { 4 } else { 2 })} " {base}" } } } }
        Choice { label: t("expenses.para_birimi"), value: base(), options: CURRENCIES.iter().map(|c| ((*c).to_owned(), (*c).to_owned())).collect::<Vec<_>>(), onchoose: move |b: String| { keep("rates-base", &b); base.set(b) } }
        Source { date: r.date }
    }
}

// Clocks

#[component]
pub fn Analog() -> Element {
    let _ = use_beat(1000)();
    let at = Local::now();
    let (s, m) = (
        f64::from(at.second()),
        f64::from(at.minute()) + f64::from(at.second()) / 60.,
    );
    let h = f64::from(at.hour() % 12) + m / 60.;
    let hand = |turn: f64, from: i32, to: i32, width: &'static str, color: &'static str| rsx! { line { x1: "0", y1: "{from}", x2: "0", y2: "{to}", stroke: color, stroke_width: width, stroke_linecap: "round", transform: "rotate({turn})" } };
    rsx! {
        svg { class: "w-analog", view_box: "-50 -50 100 100", width: "190", height: "190", role: "img", "aria-label": language::time(at.time()),
            circle { r: "49", fill: "none", stroke: "#8894ad", stroke_width: "1" }
            for i in 0..12 { line { key: "{i}", x1: "0", y1: "-46", x2: "0", y2: if i % 3 == 0 { "-40" } else { "-43" }, stroke: "#8894ad", stroke_width: "1.4", transform: "rotate({i * 30})" } }
            {hand(h * 30., 5, -25, "4", "#5570dd")} {hand(m * 6., 6, -37, "2.6", "#5570dd")} {hand(s * 6., 9, -40, "1.2", "#e8674a")}
            circle { r: "2.6", fill: "#e8674a" }
        }
    }
}
fn city(zone: Tz) -> String {
    zone.name()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .replace('_', " ")
}
fn find_zone(text: &str) -> Option<Tz> {
    let plain = |s: &str| s.to_lowercase().replace('ı', "i").replace('\u{307}', "");
    let text = plain(text.trim());
    let named = || {
        TZ_VARIANTS
            .iter()
            .filter(|z| z.name().contains('/') && !z.name().starts_with("Etc/"))
            .copied()
    };
    if text.len() < 2 {
        None
    } else {
        named()
            .find(|z| plain(&city(*z)) == text)
            .or_else(|| named().find(|z| plain(&city(*z)).starts_with(&text)))
    }
}
#[component]
pub fn WorldClock() -> Element {
    let account = use_context::<Account>();
    let at = use_minute()();
    let mut zones = use_signal(|| {
        kept::<Vec<String>>("zones").unwrap_or_else(|| {
            ["Europe/London", "America/New_York", "Asia/Tokyo"]
                .map(str::to_owned)
                .into()
        })
    });
    let rows: Vec<(String, String, String, bool, i64)> = zones()
        .into_iter()
        .filter_map(|name| {
            let zone: Tz = name.parse().ok()?;
            let there = at.with_timezone(&zone);
            Some((
                name,
                city(zone),
                language::time(there.time()),
                (7..19).contains(&there.hour()),
                (there.date_naive() - at.date_naive()).num_days(),
            ))
        })
        .collect();
    let mut set = move |list: Vec<String>| {
        keep("zones", &list);
        zones.set(list);
    };
    rsx! {
        ul { class: "w-list w-zones",
            for (name, city, time, day, away) in rows {
                li { key: "{name}", span { class: if day { "sky sky-clear" } else { "sky night" }, Icon { d: if day { icon::SUN } else { icon::MOON } } }
                    span { class: "grow", "{city}" if away != 0 { small { {days_away(away)} } } } b { "{time}" }
                    button { class: "icon-btn", aria_label: format!("{}: {city}", t("home.kaldir")), onclick: move |_| set(zones().into_iter().filter(|z| *z != name).collect()), Icon { d: icon::CLOSE } }
                }
            }
        }
        AddLine { hint: format!("{} (Paris, Seoul…)", t("weather.sehir")), onadd: move |text: String| match find_zone(&text) {
            Some(z) => { let mut list = zones(); list.retain(|x| x != z.name()); list.push(z.name().into()); if list.len() > 8 { list.remove(0); } set(list) }
            None => account.say(t("weather.sehir_yok")),
        } }
    }
}
fn clock(ms: i64, tenths: bool) -> String {
    let s = ms.max(0) / 1000;
    let hours = if s >= 3600 {
        format!("{}:", s / 3600)
    } else {
        String::new()
    };
    let rest = if tenths {
        format!(".{}", ms.max(0) / 100 % 10)
    } else {
        String::new()
    };
    format!("{hours}{:02}:{:02}{rest}", s / 60 % 60, s % 60)
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Countdown {
    minutes: i64,
    left: Option<i64>,
    end: Option<i64>,
    over: bool,
}
/// Of the home screen only while it is shown; a longer one is the focus timer's work.
#[component]
pub fn Timer() -> Element {
    let account = use_context::<Account>();
    let beat = use_beat(500)();
    let mut state = use_signal(|| {
        kept::<Countdown>("timer").unwrap_or(Countdown {
            minutes: 5,
            left: None,
            end: None,
            over: false,
        })
    });
    let mut set = move |c: Countdown| {
        keep("timer", &c);
        state.set(c);
    };
    let c = state();
    use_effect(move || {
        let _ = beat;
    });
    let left = c.end.map_or_else(
        || c.left.unwrap_or(c.minutes * 60_000),
        |e| e - beat.max(now()),
    );
    let done = c.end.is_some() && left <= 0;
    use_effect(use_reactive!(|done| if done {
        let c = *state.peek();
        set(Countdown {
            end: None,
            left: None,
            over: true,
            ..c
        });
        platform::notify(&t("widgets.zamanlayici"), &t("widgets.sure_doldu"));
        account.say(t("widgets.sure_doldu"));
    }));
    let toggle = move |_| {
        let c = state();
        set(match c.end {
            Some(e) => Countdown {
                left: Some((e - now()).max(1)),
                end: None,
                ..c
            },
            None => Countdown {
                end: Some(now() + c.left.unwrap_or(c.minutes * 60_000)),
                left: None,
                over: false,
                ..c
            },
        });
    };
    rsx! {
        div { class: if c.over { "w-timer over" } else { "w-timer" }, strong { role: "timer", {clock(left + 999, false)} } if c.over { p { role: "status", {t("widgets.sure_doldu")} } } }
        div { class: "w-chips", for m in [1, 3, 5, 10, 15, 30] { button { key: "{m}", class: if m == c.minutes { "chip on" } else { "chip" }, onclick: move |_| set(Countdown { minutes: m, left: None, end: Some(now() + m * 60_000), over: false }), {with("tasks.dk", m)} } } }
        div { class: "w-buttons",
            button { class: "btn primary", onclick: toggle, {t(if c.end.is_some() { "focus.pause" } else if c.left.is_some() { "focus.resume" } else { "focus.start" })} }
            button { class: "btn", onclick: move |_| set(Countdown { left: None, end: None, over: false, ..state() }), {t("focus.reset")} }
        }
    }
}
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Watch {
    from: Option<i64>,
    before: i64,
    laps: Vec<i64>,
}
impl Watch {
    fn total(&self) -> i64 {
        self.before + self.from.map_or(0, |f| (now() - f).max(0))
    }
}
#[component]
pub fn Stopwatch() -> Element {
    let _ = use_beat(100)();
    let mut state = use_signal(|| kept::<Watch>("stopwatch").unwrap_or_default());
    let mut set = move |w: Watch| {
        keep("stopwatch", &w);
        state.set(w);
    };
    let w = state();
    let laps: Vec<(usize, i64, i64)> = w
        .laps
        .iter()
        .enumerate()
        .map(|(i, at)| (i + 1, at - if i > 0 { w.laps[i - 1] } else { 0 }, *at))
        .rev()
        .collect();
    let toggle = move |_| {
        let w = state();
        set(if w.from.is_some() {
            Watch {
                from: None,
                before: w.total(),
                ..w
            }
        } else {
            Watch {
                from: Some(now()),
                ..w
            }
        });
    };
    rsx! {
        div { class: "w-timer", strong { role: "timer", {clock(w.total(), true)} } }
        div { class: "w-buttons",
            button { class: "btn primary", onclick: toggle, {t(if w.from.is_some() { "focus.pause" } else if w.before > 0 { "focus.resume" } else { "focus.start" })} }
            button { class: "btn", disabled: w.from.is_none(), onclick: move |_| { let mut w = state(); w.laps.push(w.total()); set(w) }, {t("widgets.tur")} }
            button { class: "btn", onclick: move |_| set(Watch::default()), {t("focus.reset")} }
        }
        ol { class: "w-list w-laps", for (i, lap, at) in laps { li { key: "{i}", small { "{i}" } span { class: "grow", {clock(lap, true)} } b { {clock(at, true)} } } } }
    }
}

// The sky

#[component]
pub fn Sun() -> Element {
    let at = use_minute()();
    let Some(city) = CITY() else {
        return rsx! { NoCity {} };
    };
    let day = at.date_naive();
    let (now, before) = (
        sky::sun(day, city.lat, city.lon, -0.833),
        sky::sun(add(day, -1), city.lat, city.lon, -0.833),
    );
    let share = match now.times {
        Some((rise, set)) => {
            (at - rise).num_seconds() as f64 / (set - rise).num_seconds().max(1) as f64
        }
        None if now.length > 0 => 0.5,
        None => -1.,
    };
    let angle = std::f64::consts::PI * (1. - share.clamp(0., 1.));
    let (x, y) = (100. + 84. * angle.cos(), 92. - 76. * angle.sin());
    let change = now.length - before.length;
    let time = |t: Option<chrono::DateTime<Local>>| {
        t.map_or_else(|| "—".into(), |t| language::time(t.time()))
    };
    rsx! {
        svg { view_box: "0 0 200 104", width: "220", height: "114", class: "sun-arc", "aria-hidden": "true",
            path { d: "M16 92A84 76 0 0 1 184 92", fill: "none", stroke: "#c9d2e6", stroke_width: "3" }
            line { x1: "4", x2: "196", y1: "92", y2: "92", stroke: "#c9d2e6", stroke_width: "1.5" }
            if (0. ..=1.).contains(&share) { circle { cx: "{x:.1}", cy: "{y:.1}", r: "8", fill: "#f0a529" } }
        }
        div { class: "w-sun-times",
            span { b { {time(now.times.map(|t| t.0))} } small { {t("weather.gun_dogumu")} } }
            span { class: "mid", b { {with_two("tasks.sa_dk", now.length / 60, now.length % 60)} } small { {t("weather.gunduz")} if change != 0 { {format!(" · {}{}", if change > 0 { "+" } else { "−" }, with("tasks.dk", change.abs()))} } } }
            span { b { {time(now.times.map(|t| t.1))} } small { {t("weather.gun_batimi")} } }
        }
    }
}
#[component]
pub fn Golden() -> Element {
    let at = use_minute()();
    let Some(city) = CITY() else {
        return rsx! { NoCity {} };
    };
    let of = |height: f64| sky::sun(at.date_naive(), city.lat, city.lon, height).times;
    let (Some(blue), Some(edge), Some(gold)) = (of(-6.), of(-4.), of(6.)) else {
        return rsx! { Nothing { key_of: "widgets.yaklasan_bir_sey_yok" } };
    };
    let rows = [
        ("blue", "widgets.mavi_saat", blue.0, edge.0),
        ("gold", "widgets.altin_saat", edge.0, gold.0),
        ("gold", "widgets.altin_saat", gold.1, edge.1),
        ("blue", "widgets.mavi_saat", edge.1, blue.1),
    ];
    rsx! { ul { class: "w-list w-golden", for (i, (kind, name, from, to)) in rows.into_iter().enumerate() { li { key: "{i}", class: if (from..to).contains(&at) { "now" }, i { class: kind } span { class: "grow", {t(name)} } b { {language::time(from.time())} " – " {language::time(to.time())} } } } } }
}
#[component]
pub fn Moon() -> Element {
    let at = use_minute()();
    let m = sky::moon(at.to_utc());
    let name = [
        "yeni_ay",
        "hilal",
        "ilk_dordun",
        "siskin_ay",
        "dolunay",
        "siskin_ay",
        "son_dordun",
        "hilal",
    ][m.phase];
    let south = CITY().is_some_and(|c| c.lat < 0.);
    rsx! {
        div { class: "w-moon",
            svg { view_box: "-1.1 -1.1 2.2 2.2", width: "90", height: "90", "aria-hidden": "true", circle { r: "1", fill: "#26324a" } path { d: m.path(south), fill: "#f3ead0" } }
            div { b { {t(&format!("moon.{name}"))} } span { {with("moon.aydinlik", (m.lit * 100.).round())} }
                small { {t("moon.dolunay")} ": " {language::short_day(m.next_full)} } small { {t("moon.yeni_ay")} ": " {language::short_day(m.next_new)} } }
        }
    }
}

// The rest

#[component]
pub fn Breathe() -> Element {
    let mut from = use_signal(|| None::<i64>);
    let beat = use_beat(200)();
    // Four counts in, four held, six out.
    let at = from().map(|f| (beat - f).max(0) as f64 / 1000. % 14.);
    let (word, size) = match at {
        None => ("", 64.),
        Some(a) if a < 4. => ("widgets.nefes_al", 64. + 76. * a / 4.),
        Some(a) if a < 8. => ("widgets.nefes_tut", 140.),
        Some(a) => ("widgets.nefes_ver", 140. - 76. * (a - 8.) / 6.),
    };
    rsx! {
        div { class: "breathe", div { style: "width:{size:.0}px;height:{size:.0}px", b { role: "status", if !word.is_empty() { {t(word)} } } } }
        button { class: "btn primary", onclick: move |_| { let on = from.peek().is_some(); from.set((!on).then(now)) }, {t(if from().is_some() { "tasks.durdur" } else { "focus.start" })} }
    }
}
fn link(text: &str) -> Option<url::Url> {
    let text = text.trim();
    let url = url::Url::parse(text)
        .or_else(|_| url::Url::parse(&format!("https://{text}")))
        .ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url
            .host_str()
            .is_some_and(|h| h.contains('.') || h == "localhost"))
    .then_some(url)
}
#[component]
pub fn Bookmarks() -> Element {
    let account = use_context::<Account>();
    let mut marks = use_signal(|| kept::<Vec<String>>("bookmarks").unwrap_or_default());
    let mut set = move |list: Vec<String>| {
        keep("bookmarks", &list);
        marks.set(list);
    };
    let rows: Vec<(String, url::Url)> = marks()
        .into_iter()
        .filter_map(|m| Some((m.clone(), link(&m)?)))
        .collect();
    rsx! {
        ul { class: "w-list", for (m, url) in rows { li { key: "{m}",
            a { href: "{url}", target: "_blank", rel: "noopener noreferrer", Icon { d: icon::GLOBE } span { {url.host_str().unwrap_or_default().trim_start_matches("www.")} } small { {url.path().trim_end_matches('/')} } }
            button { class: "icon-btn", aria_label: t("home.kaldir"), onclick: move |_| set(marks().into_iter().filter(|x| *x != m).collect()), Icon { d: icon::CLOSE } }
        } } }
        AddLine { hint: t("widgets.baglanti_ekle"), onadd: move |text: String| match link(&text) {
            Some(url) => { let mut list = marks(); list.retain(|m| *m != url.as_str()); list.push(url.into()); set(list) }
            None => account.say(t("recipes.gecerli_bir_https_baglantisi_girin")),
        } }
    }
}
/// A picture small enough to be remembered with the other settings.
fn small(name: &str, bytes: &[u8]) -> Option<String> {
    let picture =
        image::load_from_memory_with_format(bytes, image::ImageFormat::from_mime_type(mime(name))?)
            .or_else(|_| image::load_from_memory(bytes))
            .ok()?;
    let mut out = Cursor::new(vec![]);
    picture
        .thumbnail(900.min(picture.width()), 900.min(picture.height()))
        .into_rgb8()
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        BASE64_STANDARD.encode(out.into_inner())
    ))
}
#[component]
pub fn Photo() -> Element {
    let account = use_context::<Account>();
    let mut shown = use_signal(|| platform::kept("photo").filter(|p| p.starts_with("data:image/")));
    let pick = move |_| async move {
        let Some((name, bytes)) = platform::pick(&PICTURES, false).await.pop() else {
            return;
        };
        match small(&name, &bytes) {
            Some(p) => {
                platform::keep("photo", &p);
                shown.set(Some(p));
            }
            None => account.say(t("widgets.fotograf_acilamadi")),
        }
    };
    rsx! {
        if let Some(src) = shown() { img { class: "framed", src, alt: "" } } else { div { class: "w-empty", p { {t("widgets.fotograf_ipucu")} } } }
        div { class: "w-buttons", button { class: "btn small", onclick: pick, Icon { d: icon::IMAGE } {t("scan.choose")} }
            if shown().is_some() { button { class: "btn small", onclick: move |_| { platform::forget("photo"); shown.set(None) }, {t("home.kaldir")} } } }
    }
}
/// Every screen, a press away.
#[component]
pub fn Links() -> Element {
    let mut screen = use_context::<Screen>();
    let all = GROUPS.iter().flat_map(|g| g.2).filter(|t| t.0 != Tab::Home);
    rsx! { div { class: "w-chips", for (tab, d, label) in all { button { key: "{label}", class: "chip", onclick: move |_| screen.tab.set(*tab), Icon { d: *d } " " {t(label)} } } } }
}
/// This month; a dot where something is due.
#[component]
pub fn Month() -> Element {
    let mut screen = use_context::<Screen>();
    let items = crate::start::all_items(use_context::<Account>());
    let mut shown = use_signal(today);
    let (month, first) = (shown(), language::week_start());
    rsx! {
        div { class: "w-month-head", button { class: "icon-btn", aria_label: t("calendar.onceki"), onclick: move |_| shown.set(add_months(month, -1, 1)), "‹" } b { {language::month(month)} } button { class: "icon-btn", aria_label: t("calendar.sonraki"), onclick: move |_| shown.set(add_months(month, 1, 1)), "›" } }
        div { class: "w-month",
            for n in 0..7 { small { {language::weekday(add(start_of_week(month, first), n))} } }
            for d in month_grid(month, first) {
                a { key: "{d}", role: "button", tabindex: "0", class: if d == today() { "today" } else if d.month() != month.month() { "out" }, onclick: move |_| screen.tab.set(Tab::Calendar),
                    "{d.day()}" if items.iter().any(|i| i.due.is_some_and(|at| at.date_naive() == d)) { i { i {} } } }
            }
        }
    }
}
/// One note, always in sight.
#[component]
pub fn OneNote() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut chosen = use_signal(|| platform::kept("onenote"));
    let client = account.records();
    let options: Vec<(String, String)> = client
        .records("notes")
        .iter()
        .filter(|n| !is_todo(n) && !is_special(n))
        .map(|n| (words(n, "id").to_owned(), title_of(n)))
        .collect();
    if options.is_empty() {
        return rsx! { Nothing { key_of: "notes.henuz_not_yok_ekle_ile_ekleyin" } };
    }
    let note = chosen().and_then(|id| client.record("notes", &id));
    rsx! {
        if let Some(n) = &note {
            button { class: "link w-pick", onclick: { let id = words(n, "id").to_owned(); move |_| screen.editor.set(Some(Open::Note(id.clone()))) }, b { {title_of(n)} } }
            div { class: "one-note", Markdown { text: words(n, "content"), pictures: true } }
        } else { p { class: "muted", {t("widgets.not_sec_ipucu")} } }
        Choice { label: t("widgets.not_sec"), value: chosen().unwrap_or_default(), options, onchoose: move |id: String| { platform::keep("onenote", &id); chosen.set(Some(id)) } }
    }
}
/// How much of the year, the month, the week and the day has gone.
#[component]
pub fn Year() -> Element {
    let at = use_minute()();
    let day = at.date_naive();
    let minutes = f64::from(at.hour() * 60 + at.minute()) / 1440.;
    let since =
        |from: NaiveDate, days: i64| ((day - from).num_days() as f64 + minutes) / days as f64;
    let first = day.with_day(1).unwrap_or(day);
    let (year, next) = (day.with_ordinal(1).unwrap_or(day), add_months(first, 1, 1));
    let days = if day.leap_year() { 366 } else { 365 };
    let rows = [
        (day.year().to_string(), since(year, days)),
        (
            language::month_name(day),
            since(first, (next - first).num_days()),
        ),
        (language::weekday_name(day), minutes),
    ];
    rsx! {
        ul { class: "w-list", for (name, share) in rows { li { key: "{name}", span { class: "grow", "{name}" } crate::plan::boards::Bar { percent: (share * 100.) as usize } small { {percent((share * 100.).floor() as i64)} } } } }
        p { class: "muted", {days_away((year + TimeDelta::days(days) - day).num_days())} " · {day.year() + 1}" }
    }
}
#[component]
pub fn Battery() -> Element {
    let mut now = use_signal(|| None::<Option<(f64, bool, Option<u64>)>>);
    use_future(move || async move {
        loop {
            now.set(Some(platform::battery().await));
            platform::sleep(Duration::from_secs(60)).await;
        }
    });
    let Some(known) = now() else { return rsx! {} };
    let Some((level, charging, left)) = known else {
        return rsx! { div { class: "w-empty", p { {either("Bu cihazda pil yok ya da bilgisi alınamıyor.", "This device has no battery, or does not tell.")} } } };
    };
    let left = left
        .filter(|s| *s > 0 && level < 1.)
        .map(|s| with_two("tasks.sa_dk", s / 3600, s / 60 % 60));
    let about = [
        (charging && level < 1.).then(|| t("widgets.sarj_oluyor")),
        left,
    ];
    let about = about.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let share = (level * 100.).round() as i64;
    rsx! {
        div { class: if level <= 0.2 && !charging { "w-battery low" } else { "w-battery" },
            div { class: "cell", "aria-hidden": "true", span { width: "{share}%" } }
            div { strong { {crate::amounts::percent(share)} } small { "{about}" } }
        }
    }
}
#[component]
pub fn Computer() -> Element {
    let mut now = use_signal(Vec::<(String, f64, String)>::new);
    use_future(move || async move {
        let size = |bytes: u64| number(bytes as f64 / 1_073_741_824., 0, 1);
        let of = |(used, all): (u64, u64)| {
            let share = used as f64 / all.max(1) as f64 * 100.;
            (share, format!("{} / {} GB", size(used), size(all)))
        };
        loop {
            if let Some(s) = platform::stats().await {
                let mut rows = vec![(
                    t("widgets.islemci"),
                    s.processor,
                    crate::amounts::percent(s.processor.round() as i64),
                )];
                let mut add = |name: &str, what| {
                    let (share, text) = of(what);
                    rows.push((t(name), share, text));
                };
                add("widgets.bellek", s.memory);
                if s.disk.1 > 0 {
                    add("widgets.disk", s.disk);
                }
                now.set(rows);
            }
            platform::sleep(Duration::from_secs(4)).await;
        }
    });
    rsx! {
        ul { class: "w-system",
            for (name, share, text) in now() { li { key: "{name}", span { "{name}" } b { "{text}" } div { class: if share > 90. { "bar hot" } else { "bar" }, span { width: "{share.clamp(1., 100.):.0}%" } } } }
        }
    }
}
#[component]
pub fn Desktop() -> Element {
    let account = use_context::<Account>();
    let mut list = use_signal(platform::on_desktop);
    use_future(move || async move {
        loop {
            platform::sleep(Duration::from_secs(10)).await;
            let now = platform::on_desktop();
            if now != *list.peek() {
                list.set(now);
            }
        }
    });
    match list() {
        None => {
            rsx! { Nothing { key_of: "widgets.masaustu_okunamadi" } }
        }
        Some(l) if l.is_empty() => {
            rsx! { Nothing { key_of: "widgets.masaustu_bos" } }
        }
        Some(l) => rsx! {
            div { class: "w-files",
                for (i, item) in l.into_iter().enumerate() { button { key: "{i}", r#type: "button", title: "{item.name}", onclick: { let item = item.clone(); move |_| if let Err(e) = platform::open_on_desktop(&item) { account.say(e) } }, Icon { d: if item.is_folder { icon::FOLDER } else { icon::FILE } } span { "{item.name}" } } }
            }
        },
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_and_times() {
        assert_eq!(
            ["istanbul", "new york", "Par", "x", "yok böyle yer"]
                .map(|c| find_zone(c).map(|z| z.name())),
            [
                Some("Asia/Istanbul"),
                Some("America/New_York"),
                Some("America/Paramaribo"),
                None,
                None
            ]
        );
        assert_eq!(
            [
                clock(65_400, false),
                clock(65_400, true),
                clock(3_661_000, false),
                clock(-5, false)
            ],
            ["01:05", "01:05.4", "1:01:01", "00:00"]
        );
        assert_eq!(
            ["ornek.com/a", "javascript:x", "yok", "http://localhost:80"]
                .map(|l| link(l).is_some()),
            [true, false, false, true]
        );
    }
    #[test]
    fn a_small_picture() {
        let mut big = Cursor::new(vec![]);
        image::RgbaImage::from_pixel(1800, 900, image::Rgba([1, 2, 3, 255]))
            .write_to(&mut big, image::ImageFormat::Png)
            .unwrap();
        let data = small("a.png", big.get_ref()).unwrap();
        let back = image::load_from_memory(
            &BASE64_STANDARD
                .decode(data.split_once(',').unwrap().1)
                .unwrap(),
        )
        .unwrap();
        assert_eq!((back.width(), back.height()), (900, 450));
        assert!(small("a.png", b"yok").is_none());
    }
}
