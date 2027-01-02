//! Weather for the place the user picked. Open-Meteo gets that place's rounded coordinates and nothing else; the last
//! answer is kept on the device for when there is no network (web/src/weather.ts).
use crate::{
    amounts,
    language::{self, t, with},
    platform,
    session::Account,
    ui::{Icon, Line, Sheet, icon},
};
use chrono::NaiveDate;
use dioxus::{core::spawn_forever, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const FRESH: i64 = 30 * 60_000;
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct City {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Report {
    city: City,
    at: i64,
    answer: Value,
}
pub static CITY: GlobalSignal<Option<City>> =
    Signal::global(|| serde_json::from_str(&platform::kept("city")?).ok());
static REPORT: GlobalSignal<Option<Report>> =
    Signal::global(|| serde_json::from_str(&platform::kept("weather")?).ok());

fn degrees(v: &Value) -> String {
    let c = v.as_f64().unwrap_or(0.);
    let warm = if language::fahrenheit() {
        c * 1.8 + 32.
    } else {
        c
    };
    format!("{}°", amounts::number(warm.round() + 0., 0, 0))
}
/// The eight skies the WMO codes come down to: class, text, drawing.
fn sky(code: &Value, day: bool) -> (&'static str, &'static str, &'static str) {
    match code.as_u64().unwrap_or(3) {
        0 | 1 => (
            "clear",
            "weather.acik",
            if day { icon::SUN } else { icon::MOON },
        ),
        2 => (
            "partly",
            "weather.parcali_bulutlu",
            if day { icon::CLOUD_SUN } else { icon::MOON },
        ),
        3 => ("cloudy", "weather.bulutlu", icon::CLOUD),
        45 | 48 => ("fog", "weather.sisli", icon::FOG),
        51..=57 => ("drizzle", "weather.ciseleme", icon::DRIZZLE),
        71..=77 | 85 | 86 => ("snow", "weather.karli", icon::SNOW),
        95.. => ("storm", "weather.firtina", icon::STORM),
        _ => ("rain", "weather.yagmurlu", icon::RAIN),
    }
}
/// Asks again when what is kept is old. False when there is no answer.
async fn refresh(account: Account) -> bool {
    let Some(city) = CITY.peek().clone() else {
        return true;
    };
    let now = chrono::Utc::now().timestamp_millis();
    if REPORT
        .peek()
        .as_ref()
        .is_some_and(|r| r.city == city && now - r.at < FRESH && r.answer["hourly"].is_object())
    {
        return true;
    }
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&timezone=auto&forecast_days=6&current=temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m,relative_humidity_2m&hourly=temperature_2m,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max",
        city.lat, city.lon
    );
    let answer: Option<Value> = account
        .client()
        .page(&url)
        .await
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let Some(answer) = answer.filter(|a| a["current"].is_object()) else {
        return false;
    };
    let report = Report {
        city,
        at: now,
        answer,
    };
    platform::keep(
        "weather",
        &serde_json::to_string(&report).unwrap_or_default(),
    );
    *REPORT.write() = Some(report);
    true
}
/// Keeps the weather fresh while something shows it; true once it could not be had.
fn use_weather() -> Signal<bool> {
    let account = use_context::<Account>();
    let mut stale = use_signal(|| false);
    let mut look = use_future(move || async move {
        loop {
            stale.set(!refresh(account).await);
            platform::sleep(std::time::Duration::from_secs(600)).await;
        }
    });
    let mut first = use_hook(|| CopyValue::new(true));
    use_effect(move || {
        let _ = CITY();
        if !first.replace(false) {
            look.restart();
        }
    });
    stale
}
fn current() -> Option<(City, Value)> {
    let city = CITY()?;
    REPORT()
        .filter(|r| r.city == city)
        .map(|r| (city, r.answer))
}
/// Beside the clock: the sky now.
#[component]
pub fn Now() -> Element {
    use_weather();
    let Some((city, w)) = current() else {
        return rsx! {};
    };
    let now = &w["current"];
    let (class, label, d) = sky(&now["weather_code"], now["is_day"] != 0);
    rsx! { div { class: "w-clock-sky", span { class: "sky sky-{class}", Icon { d } } div { b { {degrees(&now["temperature_2m"])} } small { "{city.name} · " {t(label)} } } } }
}
/// Asks for the place, for what needs to know it.
#[component]
pub fn NoCity() -> Element {
    let mut picking = use_signal(|| false);
    rsx! {
        div { class: "w-empty", p { {t("weather.sehir_secin")} } button { class: "btn small", onclick: move |_| picking.set(true), Icon { d: icon::MAP_PIN } {t("weather.sehir_sec")} } }
        if picking() { PickCity { onclose: move |_| picking.set(false) } }
    }
}
#[component]
pub fn Weather() -> Element {
    let stale = use_weather();
    let mut picking = use_signal(|| false);
    let body = match (CITY(), current()) {
        (None, _) => {
            rsx! { div { class: "w-empty", p { {t("weather.sehir_secin")} } button { class: "btn small", onclick: move |_| picking.set(true), Icon { d: icon::MAP_PIN } {t("weather.sehir_sec")} } } }
        }
        (Some(city), None) => {
            rsx! { button { class: "w-place", onclick: move |_| picking.set(true), Icon { d: icon::MAP_PIN } "{city.name}" } div { class: "w-empty", p { {if stale() { t("weather.alinamadi") } else { "…".into() }} } } }
        }
        (_, Some((city, w))) => {
            let now = w["current"].clone();
            let (class, label, d) = sky(&now["weather_code"], now["is_day"] != 0);
            let daily = w["daily"].clone();
            let days: Vec<_> = (1..daily["time"].as_array().map_or(0, Vec::len))
                .filter_map(|i| {
                    let date: NaiveDate = daily["time"][i].as_str()?.parse().ok()?;
                    let rain = daily["precipitation_probability_max"][i]
                        .as_i64()
                        .filter(|r| *r >= 20)
                        .map(amounts::percent)
                        .unwrap_or_default();
                    Some((
                        language::weekday(date),
                        sky(&daily["weather_code"][i], true),
                        rain,
                        degrees(&daily["temperature_2m_min"][i]),
                        degrees(&daily["temperature_2m_max"][i]),
                    ))
                })
                .collect();
            rsx! {
                div { class: "w-now",
                    span { class: "sky sky-{class}", Icon { d } }
                    div { b { {degrees(&now["temperature_2m"])} } span { {t(label)} } }
                    div { class: "w-now-more", button { class: "w-place", onclick: move |_| picking.set(true), Icon { d: icon::MAP_PIN } "{city.name}" } small { {with("weather.hissedilen", degrees(&now["apparent_temperature"]))} } }
                }
                ul { class: "w-days plain",
                    for (day, (class, label, d), rain, low, high) in days { li { key: "{day}", span { "{day}" } span { class: "sky sky-{class}", title: t(label), Icon { d } } small { class: "w-rain", "{rain}" } small { "{low}" } b { "{high}" } } }
                }
                p { class: "w-source", span {} a { href: "https://open-meteo.com/", target: "_blank", rel: "noopener", "Open-Meteo" } }
            }
        }
    };
    rsx! { {body} if picking() { PickCity { onclose: move |_| picking.set(false) } } }
}
/// The next day, hour by hour: how warm, and how likely rain is.
#[component]
pub fn Hourly() -> Element {
    let stale = use_weather();
    if CITY().is_none() {
        return rsx! { NoCity {} };
    }
    let Some((city, w)) = current() else {
        return rsx! { div { class: "w-empty", p { {if stale() { t("weather.alinamadi") } else { "…".into() }} } } };
    };
    // Written in the city's own time, as is "current".
    let now = w["current"]["time"].as_str().unwrap_or_default();
    let now = now.get(..13).unwrap_or_default();
    let h = &w["hourly"];
    let hours: Vec<(String, f64, f64)> = h["time"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, at)| {
            let at = at.as_str()?;
            (at.get(..13)? >= now).then_some(())?;
            let rain = h["precipitation_probability"][i].as_f64().unwrap_or(0.);
            Some((
                at.get(11..16)?.to_owned(),
                h["temperature_2m"][i].as_f64()?,
                rain,
            ))
        })
        .take(24)
        .collect();
    if hours.len() < 2 {
        return rsx! { div { class: "w-empty", p { {t("weather.alinamadi")} } } };
    }
    let low = hours.iter().map(|h| h.1).fold(f64::MAX, f64::min);
    let range = (hours.iter().map(|h| h.1).fold(f64::MIN, f64::max) - low).max(1.);
    let x = |i: usize| 14. + i as f64 * 272. / (hours.len() - 1) as f64;
    let y = |t: f64| 62. - (t - low) / range * 40.;
    let line: Vec<String> = hours
        .iter()
        .enumerate()
        .map(|(i, h)| format!("{:.1} {:.1}", x(i), y(h.1)))
        .collect();
    let line = line.join("L");
    let said: Vec<String> = hours
        .iter()
        .step_by(3)
        .map(|h| {
            format!(
                "{} {} {}",
                h.0,
                degrees(&h.1.into()),
                amounts::percent(h.2 as i64)
            )
        })
        .collect();
    rsx! {
        svg { class: "w-graph", view_box: "0 0 300 130", role: "img", "aria-label": said.join(", "),
            for (i, h) in hours.iter().enumerate() { rect { key: "r{i}", x: "{x(i) - 4.5:.1}", width: "9", y: "{112. - h.2 * 0.36:.1}", height: "{h.2 * 0.36:.1}", rx: "2", fill: "#5aa9e6", fill_opacity: "0.35" } }
            path { class: "area", d: "M{line}V76H14Z", fill: "#3351c5", fill_opacity: "0.1", stroke: "none" }
            path { d: "M{line}", fill: "none", stroke: "#3351c5", stroke_width: "2" }
            for (i, h) in hours.iter().enumerate().step_by(3) { circle { key: "c{i}", cx: "{x(i):.1}", cy: "{y(h.1):.1}", r: "3", fill: "#3351c5" } }
        }
        div { class: "w-hour-row", for h in hours.iter().step_by(3) { span { key: "{h.0}", b { {degrees(&h.1.into())} } small { "{h.0}" } small { class: "w-rain", {if h.2 >= 20. { amounts::percent(h.2 as i64) } else { String::new() }} } } } }
        p { class: "w-source", span { "{city.name}" } a { href: "https://open-meteo.com/", target: "_blank", rel: "noopener", "Open-Meteo" } }
    }
}
#[component]
fn PickCity(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut name = use_signal(|| {
        CITY.peek()
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_default()
    });
    let mut found = use_signal(|| None::<Vec<(City, String)>>);
    let mut failed = use_signal(|| false);
    let search = move |()| {
        let asked: String =
            url::form_urlencoded::byte_serialize(name().trim().as_bytes()).collect();
        if asked.is_empty() {
            return;
        }
        spawn(async move {
            let url = format!(
                "https://geocoding-api.open-meteo.com/v1/search?name={asked}&count=6&language={}",
                &language::current()[..2]
            );
            let answer: Option<Value> = account
                .client()
                .page(&url)
                .await
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok());
            failed.set(answer.is_none());
            let near = |v: &Value| (v.as_f64().unwrap_or(0.) * 100.).round() / 100.;
            found.set(answer.map(|a| {
                a["results"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| {
                        let name = r["name"].as_str()?.to_owned();
                        let around: Vec<&str> = ["admin1", "country"]
                            .iter()
                            .filter_map(|k| r[k].as_str())
                            .filter(|x| !x.is_empty() && *x != name)
                            .collect();
                        Some((
                            City {
                                lat: near(&r["latitude"]),
                                lon: near(&r["longitude"]),
                                name,
                            },
                            around.join(", "),
                        ))
                    })
                    .collect()
            }));
        });
    };
    let choose = move |city: City| {
        platform::keep("city", &serde_json::to_string(&city).unwrap_or_default());
        *CITY.write() = Some(city);
        spawn_forever(async move {
            let _ = refresh(account).await;
        });
        onclose(());
    };
    rsx! {
        Sheet { title: t("weather.sehir_sec"), onclose,
            div { class: "invite-row", Line { value: name(), hint: t("weather.sehir"), oninput: move |v| name.set(v), onenter: search } button { class: "btn primary", onclick: move |_| search(()), {t("main.ara")} } }
            div { class: "found", role: "status",
                for (city, around) in found().unwrap_or_default() { button { key: "{city.lat} {city.lon}", class: "found-row", onclick: { let city = city.clone(); move |_| choose(city.clone()) }, Icon { d: icon::MAP_PIN } span { class: "grow", b { "{city.name}" } small { "{around}" } } } }
                if found().is_some_and(|f| f.is_empty()) { p { {t("weather.sehir_yok")} } }
                if failed() { p { class: "error", {t("weather.alinamadi")} } }
            }
            p { class: "hint", {t("weather.gizlilik")} }
        }
    }
}
