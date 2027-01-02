//! What is made of the things a model saw in a photo of a fridge (web/src/fridge-detection.ts).
use super::food;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

/// What the model is asked for, and what that is called and where it belongs here.
#[rustfmt::skip]
const PRODUCTS: [(&str, &str, &str); 49] = [
    ("milk carton", "Süt", "dairy"), ("milk bottle", "Süt", "dairy"), ("yogurt cup", "Yoğurt", "dairy"),
    ("cheese", "Peynir", "dairy"), ("butter", "Tereyağı", "dairy"), ("egg carton", "Yumurta", "eggs"),
    ("eggs", "Yumurta", "eggs"), ("ketchup bottle", "Ketçap", "sauces"), ("mayonnaise jar", "Mayonez", "sauces"),
    ("jar of pickles", "Turşu", "deli"), ("jar of olives", "Zeytin", "deli"), ("jar of jam", "Reçel", "deli"),
    ("water bottle", "Su", "beverages"), ("bottle of orange juice", "Portakal suyu", "beverages"), ("bottle of fruit juice", "Meyve suyu", "beverages"),
    ("soda can", "Gazlı içecek", "beverages"), ("bread", "Ekmek", "bakery"), ("chicken meat", "Tavuk", "meat"),
    ("sausages", "Sosis", "deli"), ("fish", "Balık", "seafood"), ("tomato", "Domates", "produce"),
    ("cherry tomatoes", "Çeri domates", "produce"), ("cucumber", "Salatalık", "produce"), ("carrot", "Havuç", "produce"),
    ("bell pepper", "Biber", "produce"), ("lettuce", "Marul", "produce"), ("spinach", "Ispanak", "produce"),
    ("zucchini", "Kabak", "produce"), ("eggplant", "Patlıcan", "produce"), ("cabbage", "Lahana", "produce"),
    ("broccoli", "Brokoli", "produce"), ("cauliflower", "Karnabahar", "produce"), ("onion", "Soğan", "produce"),
    ("mushroom", "Mantar", "produce"), ("celery", "Kereviz", "produce"), ("corn", "Mısır", "produce"),
    ("apple", "Elma", "fruits"), ("orange fruit", "Portakal", "fruits"), ("pear", "Armut", "fruits"),
    ("lime fruit", "Misket limonu", "fruits"), ("grapefruit", "Greyfurt", "fruits"), ("lemon", "Limon", "fruits"),
    ("banana", "Muz", "fruits"), ("strawberry", "Çilek", "fruits"), ("grapes", "Üzüm", "fruits"),
    ("blueberries", "Yaban mersini", "fruits"), ("avocado", "Avokado", "fruits"), ("watermelon", "Karpuz", "fruits"),
    ("pineapple", "Ananas", "fruits"),
];
/// How sure the model has to be.
const SURE: f64 = 0.22;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Region {
    pub xmin: f64,
    pub ymin: f64,
    pub xmax: f64,
    pub ymax: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub name: String,
    pub category: &'static str,
    pub region: Region,
}
/// One of each product that is not on the list yet, and one for each place in the photo. How many there are is left
/// to whoever looks at it.
pub fn suggestions(seen: &str, turkish: bool, before: &[String]) -> Vec<Suggestion> {
    let seen: Vec<Value> = serde_json::from_str(seen).unwrap_or_default();
    let known: Vec<(&str, &'static str, f64, &Value)> = seen
        .iter()
        .filter_map(|d| {
            let p = PRODUCTS.iter().find(|p| d["label"] == p.0)?;
            let name = if turkish { p.1 } else { p.0 };
            Some((name, p.2, d["score"].as_f64()?, &d["box"]))
        })
        .collect();
    let rows: Vec<Value> = known
        .iter()
        .enumerate()
        .map(|(i, k)| json!({"index": i, "key": food::key(k.0), "score": k.2, "region": k.3}))
        .collect();
    let before: Vec<String> = before.iter().map(|n| food::key(n)).collect();
    let asked = json!(["suggestions", [rows, before, SURE]]).to_string();
    let kept = reminote_core::run(asked.as_bytes()).unwrap_or_default();
    let kept: Vec<(usize, Region)> = serde_json::from_slice(&kept).unwrap_or_default();
    kept.into_iter()
        .filter_map(|(i, region)| {
            let k = known.get(i)?;
            Some(Suggestion {
                name: k.0.into(),
                category: k.1,
                region,
            })
        })
        .collect()
}
/// Whether each of the chosen names was chosen twice.
pub fn twice(names: &[(String, bool)]) -> Vec<bool> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (name, _) in names.iter().filter(|n| n.1) {
        *counts.entry(food::key(name)).or_default() += 1;
    }
    let many =
        |(name, on): &(String, bool)| *on && counts.get(&food::key(name)).is_some_and(|n| *n > 1);
    names.iter().map(many).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_was_seen() {
        let at = |x: f64| json!({"xmin": x, "ymin": 0.1, "xmax": x + 0.1, "ymax": 0.3});
        let seen = json!([
            {"label": "milk carton", "score": 0.5, "box": at(0.)},
            {"label": "milk bottle", "score": 0.9, "box": at(0.3)},
            {"label": "cheese", "score": 0.4, "box": at(0.31)},
            {"label": "banana", "score": 0.3, "box": at(0.6)},
            {"label": "apple", "score": 0.1, "box": at(0.8)},
            {"label": "a car", "score": 0.9, "box": at(0.8)},
        ]);
        let found = suggestions(&seen.to_string(), true, &[]);
        let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Süt", "Muz"]);
        assert_eq!(found[0].region.xmin, 0.3);
        let more = suggestions(&seen.to_string(), true, &["süt".into()]);
        assert_eq!(more.len(), 1);
        assert!(suggestions("no", true, &[]).is_empty());
    }
    #[test]
    fn chosen_twice() {
        let n = |name: &str, on| (name.to_owned(), on);
        assert_eq!(
            twice(&[
                n("Süt", true),
                n("süt ", true),
                n("Muz", true),
                n("Muz", false)
            ]),
            [true, true, false, false]
        );
    }
}
