use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Baby {
    pub name: String,
    pub look: [usize; 5],
    pub ready: bool,
    pub clothes: [usize; 9],
    pub decor: [usize; 7],
    pub owned: u64,
    pub stock: [u32; 6],
    pub coins: u32,
    pub best: [u32; 4],
    pub last: f64,
    pub days: f64,
    pub needs: [f32; 9],
    pub digestion: Vec<(f64, f32)>,
    pub burp: bool,
    pub asleep: bool,
    pub sick: u8,
    pub hospital: f64,
    pub diary: Vec<(u32, usize)>,
    pub sleep_until: f64,
}
impl Default for Baby {
    fn default() -> Self {
        Self {
            name: "Deniz".into(),
            look: [0; 5],
            ready: false,
            clothes: [1, 0, 0, 0, 1, 0, 0, 0, 0],
            decor: [0; 7],
            owned: 0,
            stock: [10, 3, 3, 3, 3, 2],
            coins: 60,
            best: [0; 4],
            last: 0.,
            days: 0.,
            needs: [0.48, 0.55, 0.8, 0.85, 0.8, 0.7, 0.8, 1., 1.],
            digestion: vec![],
            burp: false,
            asleep: false,
            sick: 0,
            hospital: 0.,
            diary: vec![],
            sleep_until: 0.,
        }
    }
}
pub const MIN: [usize; 6] = [0, 2, 2, 2, 2, 3];
impl Baby {
    pub fn stage(&self) -> usize {
        [3., 7., 14., 28.].partition_point(|d| *d <= self.days)
    }
    pub fn size(&self) -> (f64, f64) {
        let a = (self.days / 7.).min(6.);
        (3.4 + 3.8 * a.sqrt(), 50. + 17. * a.sqrt())
    }
    pub fn temp(&self) -> i32 {
        [22, 18, 26, 20][self.decor[3]]
    }
    pub fn advance(&mut self, to: f64, offset: i32) {
        if self.last == 0. {
            self.last = to;
        }
        if to <= self.last {
            return;
        }
        // Simulate the most recent week in at most 2016 slices.
        let skip = (to - self.last - 604800.).max(0.);
        self.days += skip / 86400.;
        self.last += skip;
        while self.last < to {
            let dt = (to - self.last).min(300.);
            self.last = (self.last + dt).min(to);
            self.days += dt / 86400.;
            let h = dt as f32 / 3600.;
            for (id, d) in [2., 8., 14., 19.].into_iter().enumerate() {
                if self.days >= d && !self.diary.iter().any(|x| x.1 == id) {
                    self.diary.push((d as u32, id))
                }
            }
            if self.hospital > 0. {
                if self.last >= self.hospital {
                    self.hospital = 0.;
                    self.sick = 0;
                    self.needs = [0.95; 9];
                    self.burp = false;
                    self.sleep_until = 0.;
                    self.asleep = false;
                }
                continue;
            }
            let s = self.stage();
            let hour = (self.last + offset as f64).rem_euclid(86400.) / 3600.;
            let night = !(7.0..21.0).contains(&hour);
            let warmth = self.temp() + self.clothes[..6].iter().filter(|v| **v > 0).count() as i32;
            let n = &mut self.needs;
            if self.asleep
                && self.last >= self.sleep_until
                && (n[2] >= 0.99 || n[0] < 0.12)
                && (s < 2 || !night || n[0] < 0.12)
            {
                self.asleep = false
            }
            if !self.asleep && (n[2] < 0.04 || (s >= 2 && night && n[2] < 0.7)) {
                self.asleep = true
            }
            let rate = if self.asleep && s >= 2 { 0.32 } else { 1. };
            n[0] -= h * rate / (4.4 + s as f32 * 0.55);
            n[1] -= h * rate / 5.;
            n[2] += h * if self.asleep {
                if s < 2 { 0.38 } else { 0.14 }
            } else {
                -1. / (1.5 + s as f32 * 2.4)
            };
            self.digestion.retain(|(time, v)| {
                if *time <= self.last {
                    n[4] -= v;
                    false
                } else {
                    true
                }
            });
            n[3] -= h * (if n[4] < 0.2 { 0.18 } else { 0.045 });
            n[5] -= h * rate / 10.;
            n[6] -= h * rate / 12.;
            n[7] = 1. - (warmth - 24).abs() as f32 * 0.14 - if self.burp { 0.32 } else { 0. };
            let distress = n[..8].iter().filter(|x| **x < 0.16).count();
            n[8] += h * if distress > 0 {
                -0.065 * distress as f32
            } else if self.sick > 0 {
                -0.035
            } else {
                0.07
            };
            for v in n.iter_mut() {
                *v = v.clamp(0., 1.)
            }
            if n[8] < 0.55 && self.sick == 0 {
                self.sick = if warmth < 23 { 1 } else { 2 }
            }
            if n[8] <= 0.05 {
                self.hospital = self.last + 10800.;
                self.digestion.clear()
            }
        }
    }
    pub fn rock(&mut self) {
        self.asleep = true;
        self.sleep_until = self.last + 900.;
    }
    pub fn playable(&self) -> bool {
        !self.asleep && self.sick == 0 && self.hospital == 0. && self.needs[2] > 0.15
    }
    pub fn reward(&mut self, g: usize, score: u32) {
        self.best[g] = self.best[g].max(score);
        self.coins += score;
        for (i, d) in [(5, 0.35), (2, -0.09), (0, -0.06)] {
            self.needs[i] = (self.needs[i] + d).clamp(0., 1.)
        }
    }
    pub fn feed(&mut self, i: usize) -> std::result::Result<bool, usize> {
        if self.stage() < MIN[i] {
            return Err(if i == 5 { 1 } else { 0 });
        }
        if self.stock[i] == 0 {
            return Err(2);
        }
        if self.needs[0] > 0.88 && (i != 0 || self.needs[1] > 0.75) {
            return Err(3);
        }
        if self.burp {
            return Err(4);
        }
        self.stock[i] -= 1;
        let liked = i != 3;
        let amount = if liked { 0.8 } else { 0.35 };
        self.needs[0] = (self.needs[0] + amount).min(1.);
        self.needs[1] = (self.needs[1] + if i == 0 { 1. } else { 0.3 }).min(1.);
        self.burp = i == 0 && self.stage() < 3;
        self.digestion.push((self.last + 2700., amount * 0.56));
        if i == 2 {
            self.needs[5] = 1.
        }
        self.coins += 2;
        Ok(liked)
    }
    pub fn care(&mut self, i: usize) {
        if i == 9 && self.sick > 0 {
            self.sick = 0;
            self.needs[8] = 0.8;
            return;
        }
        if i == 1 {
            if self.burp {
                self.coins += 1
            }
            self.burp = false
        }
        let k = match i {
            2 | 4 | 5 => 3,
            3 => 4,
            _ => 6,
        };
        if self.needs[k] < 0.75 {
            self.coins += 2
        }
        self.needs[k] = if matches!(i, 4 | 5) {
            (self.needs[k] + 0.12).min(1.)
        } else {
            1.
        };
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn baby() -> Baby {
        Baby {
            last: 100.,
            ..Default::default()
        }
    }
    #[test]
    fn milk() {
        let mut b = baby();
        assert_eq!(b.feed(5), Err(1));
        assert!(b.feed(0).is_ok() && b.burp);
        assert_eq!(b.feed(0), Err(3));
        b.care(1);
        assert!(!b.burp);
        b.advance(2701., 0);
        assert_eq!(b.needs[4], 0.8);
        b.advance(3000., 0);
        assert!(b.needs[4] < 0.5)
    }
    #[test]
    fn time() {
        let mut b = baby();
        b.advance(30., 0);
        assert_eq!(b.last, 100.);
        b.advance(1e9, 0);
        assert_eq!(b.diary.len(), 4);
        assert_eq!(b.stage(), 4);
        assert!(b.needs.iter().all(|v| (0.0..=1.).contains(v)))
    }
    #[test]
    fn recovery() {
        let mut b = baby();
        b.needs = [0.; 9];
        b.advance(400., 0);
        assert!(!b.playable());
        b.advance(11200., 0);
        assert!(b.playable());
    }
    #[test]
    fn sleep() {
        let mut b = baby();
        b.needs[2] = 1.;
        b.rock();
        b.advance(200., 0);
        assert!(b.asleep && !b.playable());
        b.advance(1100., 0);
        assert!(!b.asleep);
        b.days = 30.;
        b.needs[2] = 0.5;
        b.advance(1400., 0);
        assert!(b.asleep);
    }
    #[test]
    fn meals() {
        let mut b = baby();
        assert_eq!(b.feed(2), Err(0));
        b.days = 7.;
        assert_eq!(b.feed(5), Err(1));
        assert_eq!(b.stock[5], 2);
        b.days = 14.;
        assert_eq!(b.feed(5), Ok(true));
        assert_eq!(b.stock[5], 1)
    }
    #[test]
    fn fever_and_cold() {
        for (lamp, illness) in [(0, 2), (1, 1)] {
            let mut b = baby();
            b.decor[3] = lamp;
            b.needs[8] = 0.5;
            b.advance(101., 0);
            assert_eq!(b.sick, illness);
            assert!(!b.playable());
            b.care(9);
            assert!(b.playable())
        }
    }
    #[test]
    fn save() {
        let mut b: Baby = serde_json::from_str("{}").unwrap();
        b.reward(2, 8);
        let c: Baby = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert_eq!(c.best[2], 8)
    }
}
