// Shared calculations. No network, filesystem or platform clock.
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

#[derive(Copy, Clone, Serialize, Deserialize)]
struct Region {
    xmin: f64,
    ymin: f64,
    xmax: f64,
    ymax: f64,
}
impl Region {
    fn area(self) -> f64 {
        (self.xmax - self.xmin).max(0.) * (self.ymax - self.ymin).max(0.)
    }
    fn overlap(self, b: Self) -> f64 {
        let shared = Self {
            xmin: self.xmin.max(b.xmin),
            ymin: self.ymin.max(b.ymin),
            xmax: self.xmax.min(b.xmax),
            ymax: self.ymax.min(b.ymax),
        }
        .area();
        shared / (self.area() + b.area() - shared)
    }
}
#[derive(Deserialize)]
struct Candidate {
    score: f64,
    key: String,
    region: Region,
    index: usize,
}
fn detect(v: Value) -> Option<Value> {
    let (mut predictions, mut seen, min): (Vec<Candidate>, HashSet<String>, f64) =
        serde_json::from_value(v).ok()?;
    predictions.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut regions = Vec::new();
    let mut out = Vec::new();
    for item in predictions {
        if item.score < min {
            continue;
        }
        let p = item.region;
        let r = Region {
            xmin: p.xmin.max(0.),
            ymin: p.ymin.max(0.),
            xmax: p.xmax.min(1.),
            ymax: p.ymax.min(1.),
        };
        if r.area() <= 0. || regions.iter().any(|&other| r.overlap(other) > 0.45) {
            continue;
        }
        regions.push(r);
        if seen.insert(item.key) {
            out.push(json!([item.index, r]))
        }
    }
    Some(json!(out))
}

fn week(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}
/// Days (or weeks) in a row: `{today, done, schedule, times, days}` gives `{current, best}`.
pub fn streaks(v: &Value) -> Option<Value> {
    let today = v["today"].as_str()?.parse::<NaiveDate>().ok()?;
    let done = v["done"]
        .as_array()?
        .iter()
        .filter_map(|x| x.as_str()?.parse::<NaiveDate>().ok())
        .collect::<BTreeSet<_>>();
    let weekly = v["schedule"] == "weekly";
    let quota = v["times"].as_u64()? as usize;
    let mask = v["days"].as_u64()?;
    let (mut run, mut best) = (0, 0);
    if let Some(&first) = done.first() {
        let mut day = if weekly { week(first) } else { first };
        let end = if weekly { week(today) } else { today };
        if (end - day).num_days() > 800_000 {
            return None;
        }
        while day <= end {
            let hit = if weekly {
                done.range(day..day + Duration::days(7)).count() >= quota
            } else {
                done.contains(&day)
            };
            if hit {
                run += 1;
                best = best.max(run)
            } else if day != end
                && (weekly || (mask & (1 << day.weekday().num_days_from_sunday())) != 0)
            {
                run = 0
            }
            day += Duration::days(if weekly { 7 } else { 1 });
        }
    }
    Some(json!({"current":run,"best":best}))
}

/// Ends the focus phases that are over by `now`: `{state, settings, now}` gives `{finished, state}`.
pub fn advance(v: &Value) -> Option<Value> {
    let mut state = v["state"].clone();
    let settings = &v["settings"];
    let now = v["now"].as_f64()?;
    let mut finished = vec![];
    for _ in 0..50 {
        if state["status"] != "running" {
            break;
        }
        let ended = state["endsAt"].as_f64()?;
        if ended > now {
            break;
        }
        let phase = state["phase"].as_str()?;
        let total = state["total"]
            .as_f64()
            .unwrap_or(settings[phase].as_f64()? * 60000.);
        finished.push(json!({"phase":phase,"startedAt":state["startedAt"].as_f64().unwrap_or(ended-total),"endedAt":ended,"minutes":(total/60000.).round()}));
        let round = state["round"].as_u64()?;
        let (next, count) = match phase {
            "focus" => (
                if round + 1 >= settings["every"].as_u64()? {
                    "long"
                } else {
                    "short"
                },
                round + 1,
            ),
            "long" => ("focus", 0),
            "short" => ("focus", round),
            _ => return None,
        };
        state["phase"] = json!(next);
        state["round"] = json!(count);
        state["left"] = Value::Null;
        if settings["autoStart"] == true && now - ended < 90000. {
            let length = settings[next].as_f64()? * 60000.;
            state["startedAt"] = json!(ended);
            state["total"] = json!(length);
            state["endsAt"] = json!(ended + length);
        } else {
            state["status"] = json!("idle");
            for k in ["startedAt", "total", "endsAt"] {
                state[k] = Value::Null
            }
        }
    }
    Some(json!({"finished":finished,"state":state}))
}

#[unsafe(no_mangle)]
pub extern "C" fn budget_level(spent: f64, limit: f64) -> u32 {
    if limit <= 0. {
        0
    } else if spent / limit > 1. {
        2
    } else if spent / limit >= 0.8 {
        1
    } else {
        0
    }
}

pub fn run(input: &[u8]) -> Option<Vec<u8>> {
    let (op, v): (String, Value) = serde_json::from_slice(input).ok()?;
    let out = match op.as_str() {
        "suggestions" => detect(v)?,
        "streaks" => streaks(&v)?,
        "advance" => advance(&v)?,
        _ => return None,
    };
    serde_json::to_vec(&out).ok()
}

// Single synchronous call per JS realm. A failed conversion returns length 0.
// No guest-provided pointer is dereferenced in Rust.
#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::cell::RefCell;
    thread_local! {static BUFFER:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};}
    #[unsafe(no_mangle)]
    pub extern "C" fn reserve(len: usize) -> *mut u8 {
        BUFFER.with_borrow_mut(|b| {
            b.resize(len, 0);
            b.as_mut_ptr()
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn calculate() -> usize {
        BUFFER.with_borrow_mut(|b| {
            *b = super::run(b).unwrap_or_default();
            b.len()
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn result() -> *const u8 {
        BUFFER.with_borrow(|b| b.as_ptr())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits() {
        assert_eq!(budget_level(80., 100.), 1);
        assert_eq!(budget_level(105., 100.), 2);
        assert_eq!(budget_level(100., 0.), 0);
    }
    #[test]
    fn invalid_input() {
        assert!(run(b"invalid").is_none());
    }
    #[test]
    fn leap_day() {
        let result = streaks(
            &json!({"today":"2024-03-01","done":["2024-02-28","2024-02-29"],"days":127,"times":1}),
        )
        .unwrap();
        assert_eq!(result, json!({"current":2,"best":2}))
    }
}
