//! Where the sun and the moon stand, worked out here so that it needs no network (web/src/sky.ts).
use chrono::{DateTime, Local, NaiveDate, TimeDelta, TimeZone, Utc};
use std::f64::consts::PI;

const DAY: f64 = 86_400_000.;
/// Noon of the first day of 2000, in milliseconds.
const J2000: f64 = 946_728_000_000.;

fn moment(ms: f64) -> DateTime<Local> {
    Local
        .timestamp_millis_opt(ms as i64)
        .single()
        .unwrap_or_default()
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// None where it does not rise or set that day.
    pub times: Option<(DateTime<Local>, DateTime<Local>)>,
    /// Minutes between the two.
    pub length: i64,
}
/// When the sun stands at this height (in degrees), within about a minute. Its rim shows at -0.833.
pub fn sun(day: NaiveDate, lat: f64, lon: f64, height: f64) -> Sun {
    let noon = day
        .and_hms_opt(12, 0, 0)
        .unwrap_or_default()
        .and_utc()
        .timestamp_millis() as f64;
    let n = ((noon - J2000) / DAY).round() - lon / 360.;
    let anomaly = (357.5291 + 0.985_600_28 * n).to_radians();
    let center =
        1.9148 * anomaly.sin() + 0.02 * (2. * anomaly).sin() + 0.0003 * (3. * anomaly).sin();
    let ecliptic = anomaly + (center + 180. + 102.9372).to_radians();
    let transit = J2000 + (n + 0.0053 * anomaly.sin() - 0.0069 * (2. * ecliptic).sin()) * DAY;
    let tilt = (ecliptic.sin() * 23.4397_f64.to_radians().sin()).asin();
    let lat = lat.to_radians();
    let cos = (height.to_radians().sin() - lat.sin() * tilt.sin()) / (lat.cos() * tilt.cos());
    if cos > 1. {
        return Sun {
            times: None,
            length: 0,
        };
    }
    if cos < -1. {
        return Sun {
            times: None,
            length: 1440,
        };
    }
    let half = cos.acos() / (2. * PI) * DAY;
    Sun {
        times: Some((moment(transit - half), moment(transit + half))),
        length: (2. * half / 60_000.).round() as i64,
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Moon {
    /// How much of the disc is lit, 0 to 1.
    pub lit: f64,
    /// 0 new, 2 first quarter, 4 full, 6 last quarter.
    pub phase: usize,
    pub waxing: bool,
    pub next_full: NaiveDate,
    pub next_new: NaiveDate,
}
/// Good to a few hours.
pub fn moon(now: DateTime<Utc>) -> Moon {
    const MONTH: f64 = 29.530_588_853;
    /// The new moon of January 6, 2000.
    const NEW: f64 = 947_182_440_000.;
    let age = ((now.timestamp_millis() as f64 - NEW) / DAY).rem_euclid(MONTH);
    let next = |at: f64| {
        (now + TimeDelta::milliseconds(((at - age).rem_euclid(MONTH) * DAY) as i64))
            .with_timezone(&Local)
            .date_naive()
    };
    Moon {
        lit: (1. - (age / MONTH * 2. * PI).cos()) / 2.,
        phase: (age / MONTH * 8.).round() as usize % 8,
        waxing: age < MONTH / 2.,
        next_full: next(MONTH / 2.),
        next_new: next(0.),
    }
}
impl Moon {
    /// The lit part in a disc of radius 1 at the origin; the southern sky sees it mirrored.
    pub fn path(&self, south: bool) -> String {
        let outer = i32::from(self.waxing != south);
        let inner = if self.lit > 0.5 { outer } else { 1 - outer };
        format!(
            "M0-1A1 1 0 0 {outer} 0 1A{:.3} 1 0 0 {inner} 0-1Z",
            (1. - 2. * self.lit).abs()
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_day_in_burdur() {
        let day = NaiveDate::from_ymd_opt(2027, 6, 21).unwrap();
        let s = sun(day, 37.72, 30.29, -0.833);
        let (rise, set) = s.times.unwrap();
        // 05:38 and 20:25 in Turkey
        let at = |h, m| Utc.with_ymd_and_hms(2027, 6, 21, h, m, 0).unwrap();
        assert!(
            (rise.to_utc() - at(2, 38)).num_minutes().abs() < 4
                && (set.to_utc() - at(17, 25)).num_minutes().abs() < 4,
            "{rise} {set}"
        );
        assert!((s.length - 887).abs() < 6, "{}", s.length);
        assert_eq!(
            (
                sun(day, 80., 0., -0.833).length,
                sun(day, -80., 0., -0.833).length
            ),
            (1440, 0)
        );
    }
    #[test]
    fn full_and_new() {
        // Full on January 22, 2027 (12:17 UTC), new on January 7 (20:24 UTC)
        let m = moon(Utc.with_ymd_and_hms(2027, 1, 22, 12, 0, 0).unwrap());
        assert!(m.lit > 0.99 && m.phase == 4, "{m:?}");
        let m = moon(Utc.with_ymd_and_hms(2027, 1, 7, 20, 0, 0).unwrap());
        assert!(m.lit < 0.01 && m.phase == 0, "{m:?}");
        let m = moon(Utc.with_ymd_and_hms(2027, 1, 15, 0, 0, 0).unwrap());
        assert!(
            m.waxing && m.phase == 2 && m.path(false).starts_with("M0-1A1 1 0 0 1 0 1"),
            "{m:?}"
        );
    }
}
