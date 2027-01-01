//! Products: what they are called, how much of them, and which aisle they are in (web/src/food.ts).
use crate::{amounts, language::t};
use chrono::{Local, NaiveDate};
use fancy_regex::Regex;
use std::sync::LazyLock;

/// Category and its name, in the order of the aisles.
pub const AISLES: [(&str, &str); 21] = [
    ("produce", "food.meyve_ve_sebze"),
    ("fruits", "food.meyve"),
    ("bakery", "food.firin"),
    ("dairy", "food.sut_urunleri"),
    ("eggs", "food.yumurta"),
    ("deli", "food.sarkuteri_ve_kahvaltilik"),
    ("meat", "food.et"),
    ("seafood", "food.deniz_urunleri"),
    ("grains", "food.bakliyat_ve_tahil"),
    ("pantry", "food.kiler"),
    ("spices", "food.baharat"),
    ("sauces", "food.sos_ve_salca"),
    ("snacks", "food.atistirmalik_ve_kuruyemis"),
    ("sweets", "food.tatli_ve_sekerleme"),
    ("frozen", "food.dondurulmus"),
    ("beverages", "food.icecekler"),
    ("household", "food.temizlik_ve_ev"),
    ("personalCare", "food.kisisel_bakim"),
    ("baby", "food.bebek"),
    ("pet", "food.evcil_hayvan"),
    ("other", "food.diger"),
];
pub const UNITS: [&str; 14] = [
    "pcs",
    "g",
    "kg",
    "ml",
    "l",
    "paket",
    "kutu",
    "şişe",
    "demet",
    "dilim",
    "su bardağı",
    "yemek kaşığı",
    "çay kaşığı",
    "tutam",
];
/// What is written for a unit, and the unit.
const WRITTEN: [(&str, &[&str]); 16] = [
    ("pcs", &["adet", "tane", "pc", "pcs", "piece", "pieces"]),
    ("g", &["g", "gr", "gram"]),
    ("kg", &["kg", "kilo", "kilogram"]),
    ("ml", &["ml"]),
    ("l", &["l", "lt", "litre", "liter"]),
    ("paket", &["paket"]),
    ("kutu", &["kutu"]),
    ("şişe", &["şişe"]),
    ("demet", &["demet"]),
    ("dilim", &["dilim"]),
    ("tutam", &["tutam"]),
    (
        "su bardağı",
        &["su bardağı", "su bardak", "bardak", "cup", "cups"],
    ),
    ("çay bardağı", &["çay bardağı"]),
    (
        "yemek kaşığı",
        &["yemek kaşığı", "tbsp", "tblsp", "tablespoon"],
    ),
    ("tatlı kaşığı", &["tatlı kaşığı"]),
    ("çay kaşığı", &["çay kaşığı", "tsp", "teaspoon"]),
];
const CLOVE: (&str, &[&str]) = ("diş", &["clove", "diş"]);

/// A built-in category's name, or the user's own.
pub fn aisle(category: &str) -> String {
    let category = if category.is_empty() {
        "other"
    } else {
        category
    };
    AISLES
        .iter()
        .find(|a| a.0 == category)
        .map_or_else(|| category.into(), |a| t(a.1))
}
pub fn aisle_order(category: &str) -> usize {
    AISLES.iter().position(|a| a.0 == category).unwrap_or(99)
}
pub fn unit_label(unit: &str) -> String {
    t(match unit {
        "pcs" => "units.pcs",
        "paket" => "units.pack",
        "kutu" => "units.box",
        "şişe" => "units.bottle",
        "demet" => "units.bunch",
        "dilim" => "units.slice",
        "su bardağı" => "units.cup",
        "çay bardağı" => "units.teaGlass",
        "yemek kaşığı" => "units.tablespoon",
        "tatlı kaşığı" => "units.dessertSpoon",
        "çay kaşığı" => "units.teaspoon",
        "tutam" => "units.pinch",
        "diş" => "units.clove",
        other => return other.into(),
    })
}
/// "1,5 kg"
pub fn amount(quantity: Option<f64>, unit: &str) -> String {
    let parts = [
        quantity
            .map(|q| amounts::number(q, 0, 2))
            .unwrap_or_default(),
        unit_label(unit),
    ];
    parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
/// The same product has the same key: Turkish small letters, and nothing but letters and digits.
pub fn key(name: &str) -> String {
    let small: String = name
        .chars()
        .flat_map(|c| match c {
            'I' => vec!['ı'],
            'İ' => vec!['i'],
            c => c.to_lowercase().collect(),
        })
        .collect();
    small
        .split(|c: char| !c.is_alphabetic() && !c.is_numeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
fn pattern(body: &str) -> Regex {
    Regex::new(body).expect("a pattern of ours")
}
/// "1 1/2" and "1½"
static MIXED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^([0-9]+)(?:\s+([0-9]+)\s*/\s*([0-9]+)|\s*([½¼¾⅓⅔]))\s*"));
static RANGE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^([0-9]+(?:[.,][0-9]+)?)\s*[-–]\s*([0-9]+(?:[.,][0-9]+)?)(?![0-9/])\s*")
});
static PLAIN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)^([0-9]+(?:[.,][0-9]+)?(?:\s*/\s*[0-9]+)?|[½¼¾⅓⅔]|yarım|çeyrek)\s*")
});
static UNIT: LazyLock<Regex> = LazyLock::new(|| {
    let mut all: Vec<&str> = WRITTEN
        .iter()
        .chain([&CLOVE])
        .flat_map(|u| u.1.iter().copied())
        .collect();
    all.sort_by_key(|u| std::cmp::Reverse(u.chars().count()));
    pattern(&format!(r"(?i)^({})(?:dan|den|tan|ten)?\s+", all.join("|")))
});
fn fraction(text: &str) -> Option<f64> {
    Some(match text {
        "½" | "yarım" => 0.5,
        "¼" | "çeyrek" => 0.25,
        "¾" => 0.75,
        "⅓" => 1. / 3.,
        "⅔" => 2. / 3.,
        _ => return None,
    })
}
/// The smaller number of "2-3" at the beginning of a line.
pub fn range_start(text: &str) -> Option<f64> {
    let found = RANGE.captures(text.trim()).ok().flatten()?;
    found[1].replace(',', ".").parse().ok()
}
#[derive(Clone, Debug, PartialEq)]
pub struct Product {
    pub name: String,
    pub quantity: Option<f64>,
    pub unit: Option<String>,
}
/// "2 kg domates", "1,5 l süt", "yarım demet maydanoz"
pub fn read(text: &str) -> Product {
    let whole = text.trim();
    let (mut rest, mut quantity) = (whole, None);
    let number = |t: &str| t.replace(',', ".").parse::<f64>().ok();
    let found = |p: &Regex| p.captures(whole).ok().flatten();
    if let Some(m) = found(&MIXED) {
        let part = |i: usize| m.get(i).map(|g| g.as_str());
        let below = part(3).and_then(number);
        if part(4).is_some() || below.is_some_and(|b| b != 0.) {
            let more = part(4)
                .and_then(fraction)
                .or_else(|| Some(part(2).and_then(number)? / below?))
                .unwrap_or_default();
            quantity = part(1).and_then(number).map(|n| n + more);
            rest = &whole[m[0].len()..];
        }
    } else if let Some(m) = found(&RANGE) {
        // Of a range the larger one is kept.
        quantity = number(&m[2]);
        rest = &whole[m[0].len()..];
    } else if let Some(m) = found(&PLAIN) {
        let raw = m[1].to_lowercase();
        quantity = fraction(&raw).or_else(|| match raw.split_once('/') {
            Some((a, b)) => Some(number(a.trim())? / number(b.trim()).filter(|b| *b != 0.)?),
            None => number(&raw),
        });
        rest = &whole[m[0].len()..];
    }
    let mut unit = None;
    if quantity.is_some()
        && let Some(m) = UNIT.captures(rest).ok().flatten()
    {
        let written = m[1].to_lowercase();
        unit = WRITTEN
            .iter()
            .chain([&CLOVE])
            .find(|u| u.1.contains(&written.as_str()))
            .map(|u| u.0.to_owned());
        rest = &rest[m[0].len()..];
    }
    let name = if rest.trim().is_empty() {
        whole
    } else {
        rest.trim()
    };
    Product {
        name: name.into(),
        quantity,
        unit,
    }
}
/// "süt, 1 kg domates" is two products; the comma in "1,5 kg" is not a break.
pub fn split(text: &str) -> Vec<String> {
    static BREAK: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\n;]|(?<![0-9]),|,(?![0-9])"));
    BREAK
        .split(text)
        .flatten()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}
const WORDS: [(&str, &str); 20] = [
    (
        "dairy",
        "süt|yoğurt|peynir|kaşar|tereyağ|krema|ayran|kefir|labne|lor",
    ),
    ("eggs", "yumurta"),
    (
        "meat",
        "kıyma|et|tavuk|but|göğüs|pirzola|kuşbaşı|hindi|köfte",
    ),
    ("deli", "sucuk|salam|sosis|pastırma|zeytin|jambon|reçel|bal"),
    ("seafood", "balık|somon|levrek|çupra|hamsi|karides|ton"),
    ("bakery", "ekmek|simit|poğaça|lavaş|yufka|pide|bazlama"),
    (
        "fruits",
        "elma|armut|muz|portakal|mandalina|çilek|üzüm|karpuz|kavun|kiraz|şeftali|limon|nar|kivi|ayva",
    ),
    (
        "produce",
        "domates|salatalık|biber|patlıcan|kabak|soğan|sarımsak|patates|havuç|marul|maydanoz|dereotu|roka|ıspanak|brokoli|karnabahar|fasulye|pırasa|lahana|mantar|nane",
    ),
    (
        "grains",
        "pirinç|bulgur|mercimek|nohut|makarna|erişte|un|yulaf|kuru fasulye|irmik",
    ),
    (
        "spices",
        "tuz|karabiber|pul biber|kimyon|kekik|tarçın|baharat|sumak",
    ),
    ("sauces", "salça|ketçap|mayonez|hardal|sos|sirke"),
    (
        "pantry",
        "yağ|zeytinyağı|şeker|konserve|maya|kabartma|nişasta|kakao",
    ),
    (
        "snacks",
        "cips|kuruyemiş|fındık|fıstık|ceviz|badem|kraker|bisküvi",
    ),
    ("sweets", "çikolata|şekerleme|lokum|gofret|dondurma|tatlı"),
    ("frozen", "dondurulmuş|donuk"),
    (
        "beverages",
        "su|maden suyu|soda|kola|meyve suyu|çay|kahve|gazoz",
    ),
    (
        "household",
        "deterjan|çamaşır|bulaşık|peçete|kağıt havlu|tuvalet kağıdı|çöp poşeti|sünger|yumuşatıcı|çamaşır suyu",
    ),
    (
        "personalCare",
        "şampuan|sabun|diş macunu|diş fırçası|deodorant|krem|tıraş",
    ),
    ("baby", "bebek|mama|bez"),
    ("pet", "kedi|köpek|kum"),
];
pub fn guess_aisle(name: &str) -> &'static str {
    let words = format!(" {} ", key(name));
    // The most specific word decides ("zeytinyağı" over "zeytin"), a whole word before the start of one.
    let mut best = ("other", 0);
    for (category, list) in WORDS {
        for w in list.split('|') {
            let long = w.chars().count() * 2;
            let fit = if words.contains(&format!(" {w} ")) {
                long + 1
            } else if words.contains(&format!(" {w}")) {
                long
            } else {
                0
            };
            if fit > best.1 {
                best = (category, fit);
            }
        }
    }
    best.0
}
type Amount = (Option<f64>, Option<String>);
/// Same unit, or g and kg, ml and l: the sum in the first unit; otherwise None.
pub fn add(a: &Amount, b: &Amount) -> Option<Amount> {
    let scale = |unit: &Option<String>| match unit.as_deref() {
        Some("kg") => Some(("g", 1000.)),
        Some("g") => Some(("g", 1.)),
        Some("l") => Some(("ml", 1000.)),
        Some("ml") => Some(("ml", 1.)),
        _ => None,
    };
    match (a.0, b.0) {
        (None, None) if a.1 == b.1 => Some((None, a.1.clone())),
        (Some(x), Some(y)) if a.1 == b.1 => Some((Some(x + y), a.1.clone())),
        (Some(x), Some(y)) => {
            let (from, to) = (scale(&a.1)?, scale(&b.1)?);
            (from.0 == to.0).then(|| {
                (
                    Some(((x * from.1 + y * to.1) / from.1 * 1000.).round() / 1000.),
                    a.1.clone(),
                )
            })
        }
        _ => None,
    }
}
/// Days until it expires, by this device's calendar.
pub fn days_left(iso: &str) -> Option<i64> {
    let day = match iso.parse::<NaiveDate>() {
        Ok(day) => day,
        Err(_) => crate::plan::dates::parse(iso)?.date_naive(),
    };
    Some((day - Local::now().date_naive()).num_days())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    /// What the web client's own code answers (tests/house.mts).
    #[test]
    fn same_as_the_web_client() {
        let cases: Value = serde_json::from_str(include_str!("../../tests/house.json")).unwrap();
        let unit = |v: &Value| v.as_str().map(str::to_owned);
        for c in cases["food"].as_array().unwrap() {
            let (text, product) = (c["text"].as_str().unwrap(), &c["read"]);
            let wanted = Product {
                name: product["name"].as_str().unwrap().into(),
                quantity: product["quantity"].as_f64(),
                unit: unit(&product["unit"]),
            };
            assert_eq!(read(text), wanted, "{text}");
            assert_eq!(guess_aisle(text), c["aisle"], "{text}");
            assert_eq!(key(text), c["key"], "{text}");
        }
        for c in cases["add"].as_array().unwrap() {
            let side = |v: &Value| (v[0].as_f64(), unit(&v[1]));
            let wanted = c["sum"]
                .as_object()
                .map(|s| (s["quantity"].as_f64(), unit(&s["unit"])));
            assert_eq!(add(&side(&c["a"]), &side(&c["b"])), wanted, "{c}");
        }
        assert_eq!(
            split("süt, 1,5 kg domates;ekmek\n, 2 yumurta,"),
            ["süt", "1,5 kg domates", "ekmek", "2 yumurta"]
        );
    }
}
