//! What the calculator and the unit converter work out (web/src/widget-math.ts).

/// The value of a sum like 2+3×(4−1)%, when it is one.
pub fn calculate(text: &str) -> Option<f64> {
    struct Sum {
        rest: Vec<char>,
        at: usize,
        deep: u8,
    }
    impl Sum {
        fn peek(&self) -> Option<char> {
            self.rest.get(self.at).copied()
        }
        fn take(&mut self, what: &[char]) -> Option<char> {
            let found = self.peek().filter(|c| what.contains(c));
            self.at += usize::from(found.is_some());
            found
        }
        fn part(&mut self) -> Option<f64> {
            self.deep = self.deep.checked_add(1).filter(|d| *d < 100)?;
            let n = self.signed();
            self.deep -= 1;
            n
        }
        fn signed(&mut self) -> Option<f64> {
            if self.take(&['-', '−']).is_some() {
                return Some(-self.part()?);
            }
            if self.take(&['+']).is_some() {
                return self.part();
            }
            let mut n = if self.take(&['(']).is_some() {
                let n = self.sum()?;
                // One left open at the end is closed by itself.
                if self.take(&[')']).is_none() && self.at < self.rest.len() {
                    return None;
                }
                n
            } else {
                let digits: String = self.rest[self.at..]
                    .iter()
                    .take_while(|c| c.is_ascii_digit() || **c == '.')
                    .collect();
                self.at += digits.len();
                digits.parse().ok()?
            };
            while self.take(&['%']).is_some() {
                n /= 100.;
            }
            Some(n)
        }
        fn product(&mut self) -> Option<f64> {
            let mut n = self.part()?;
            while let Some(op) = self.take(&['*', '×', '/', '÷']) {
                let by = self.part()?;
                n = if matches!(op, '*' | '×') {
                    n * by
                } else {
                    n / by
                };
            }
            Some(n)
        }
        fn sum(&mut self) -> Option<f64> {
            let mut n = self.product()?;
            while let Some(op) = self.take(&['+', '-', '−']) {
                let by = self.product()?;
                n = if op == '+' { n + by } else { n - by };
            }
            Some(n)
        }
    }
    let mut s = Sum {
        rest: text
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| if c == ',' { '.' } else { c })
            .collect(),
        at: 0,
        deep: 0,
    };
    let n = s.sum().filter(|n| n.is_finite() && s.at == s.rest.len())?;
    // 0.1 + 0.2 is 0.3 here.
    format!("{n:.11e}").parse().ok()
}
/// Kinds of units that turn into each other, and how much of the first one each is.
pub const UNITS: [&[(&str, f64)]; 7] = [
    &[
        ("km", 1000.),
        ("m", 1.),
        ("cm", 0.01),
        ("mm", 0.001),
        ("mi", 1609.344),
        ("yd", 0.9144),
        ("ft", 0.3048),
        ("in", 0.0254),
    ],
    &[
        ("kg", 1.),
        ("g", 0.001),
        ("lb", 0.453_592_37),
        ("oz", 0.028_349_523_125),
        ("st", 6.350_293_18),
    ],
    &[("°C", 1.), ("°F", 1.)],
    &[
        ("L", 1.),
        ("mL", 0.001),
        ("gal", 3.785_411_784),
        ("fl oz", 0.029_573_529_562_5),
    ],
    &[
        ("ha", 10_000.),
        ("m²", 1.),
        ("km²", 1_000_000.),
        ("ac", 4_046.856_422_4),
    ],
    &[("km/h", 1.), ("mph", 1.609_344), ("m/s", 3.6)],
    &[
        ("MB", 1.),
        ("kB", 0.001),
        ("GB", 1000.),
        ("TB", 1_000_000.),
        ("Mb", 0.125),
    ],
];
pub fn kind_of(unit: &str) -> Option<&'static [(&'static str, f64)]> {
    UNITS
        .iter()
        .find(|k| k.iter().any(|u| u.0 == unit))
        .copied()
}
pub fn convert(n: f64, from: &str, to: &str) -> Option<f64> {
    let of = |unit: &str| kind_of(from)?.iter().find(|u| u.0 == unit).map(|u| u.1);
    match (from, to) {
        ("°C", "°F") => Some(n * 1.8 + 32.),
        ("°F", "°C") => Some((n - 32.) / 1.8),
        _ => Some(n * of(from)? / of(to)?),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sums() {
        let all = [
            "2+3×(4−1)",
            "0,1 + 0.2",
            "200*18%",
            "-(2+3",
            "10/4",
            "1/0",
            "2+",
            "(1))",
            "a",
            "",
            "--3",
            "50%%",
        ]
        .map(calculate);
        assert_eq!(
            all,
            [
                Some(11.),
                Some(0.3),
                Some(36.),
                Some(-5.),
                Some(2.5),
                None,
                None,
                None,
                None,
                None,
                Some(3.),
                Some(0.005)
            ]
        );
        assert_eq!(calculate(&"(".repeat(5000)), None);
    }
    #[test]
    fn units() {
        assert_eq!(convert(1., "km", "m"), Some(1000.));
        assert_eq!(
            [
                convert(100., "°C", "°F"),
                convert(32., "°F", "°C"),
                convert(5., "°C", "°C")
            ],
            [Some(212.), Some(0.), Some(5.)]
        );
        assert!(
            (convert(1., "mi", "km").unwrap() - 1.609_344).abs() < 1e-9
                && convert(1., "km", "kg").is_none()
        );
    }
}
