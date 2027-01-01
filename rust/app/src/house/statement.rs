//! Receipts and bank statements as text: what was bought, for how much and when (web/src/expense-parser.ts), and the
//! text of a PDF.
use crate::{amounts, plan::dates::local};
use chrono::{DateTime, Local, NaiveDate, NaiveTime, TimeDelta};
use fancy_regex::{Captures, Regex};
use pdf_extract::{Document, MediaBox, OutputDev, OutputError, Transform, output_doc_page};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::LazyLock};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const DATE: &str =
    r"(?:(\d{4})[-./](\d{1,2})[-./](\d{1,2})|(\d{1,2})[-./](\d{1,2})[-./](\d{4}|\d{2}))(?!\d)";
const MONEY: &str = r"(?<![\d.,])([−-]?\s*(?:\d{1,3}(?:[.SP\u{a0}\u{202f}]\d{3})+,\d{2}|\d{1,3}(?:,\d{3})+\.\d{2}|\d+[.,]\d{2}))(?![\d.,])";

fn pattern(body: &str) -> Regex {
    Regex::new(body).expect("a part of a statement")
}
static ROW_DATE: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r#"^\s*"?{DATE}"#)));
static ANY_DATE: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\b{DATE}")));
static SPACED: LazyLock<Regex> = LazyLock::new(|| pattern(&MONEY.replace("SP", " ")));
/// Without plain spaces between thousands: "MIGROS 101 129,90" is shop 101 and 129,90.
static PLAIN: LazyLock<Regex> = LazyLock::new(|| pattern(&MONEY.replace("SP", "")));
static CURRENCY: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\b(?:TRY|TL|USD|EUR|GBP|CHF|JPY|CAD|AUD)\b|[₺€$£]"));
static ACCOUNT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\bTR(?:[\s-]*\d){24}\b|(?<!\d)\d(?:[\s-]*\d){11,}(?!\d)"));

fn fold(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if matches!(c, 'I' | 'İ' | 'ı') {
                vec!['i']
            } else {
                c.to_lowercase().collect()
            }
        })
        .collect::<String>()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect()
}
fn has(part: &Regex, text: &str) -> bool {
    part.is_match(text).unwrap_or(false)
}
fn lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect()
}
/// Where an amount is, and what it says.
#[derive(Clone, Copy)]
struct Price {
    from: usize,
    to: usize,
    value: f64,
}
fn amounts(text: &str, spaced: bool) -> Vec<Price> {
    let part: &Regex = if spaced { &SPACED } else { &PLAIN };
    part.captures_iter(text)
        .flatten()
        .filter_map(|c| {
            let found = c.get(1)?;
            let raw: String = found
                .as_str()
                .chars()
                .filter(|c| !c.is_whitespace())
                .map(|c| if c == '−' { '-' } else { c })
                .collect();
            let value = if raw.rfind(',') > raw.rfind('.') {
                raw.replace('.', "").replace(',', ".")
            } else {
                raw.replace(',', "")
            };
            Some(Price {
                from: found.start(),
                to: found.end(),
                value: value.parse().ok()?,
            })
        })
        .collect()
}
fn date(c: &Captures) -> Option<NaiveDate> {
    let part = |a: usize, b: usize| c.get(a).or_else(|| c.get(b))?.as_str().parse::<i32>().ok();
    let year = part(1, 6)?;
    let year = if year < 100 { year + 2000 } else { year };
    NaiveDate::from_ymd_opt(year, part(2, 5)? as u32, part(3, 4)? as u32).filter(|_| year >= 1900)
}
fn currency(text: &str) -> String {
    let text = text.to_uppercase();
    match CURRENCY
        .find(&text)
        .ok()
        .flatten()
        .map_or("TRY", |m| m.as_str())
    {
        "TL" | "₺" => "TRY",
        "$" => "USD",
        "€" => "EUR",
        "£" => "GBP",
        other => other,
    }
    .into()
}
fn at_noon(day: NaiveDate) -> DateTime<Local> {
    local(day.and_time(NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default()))
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Receipt {
    pub note: String,
    pub amount: Option<f64>,
    pub currency: String,
    pub day: Option<NaiveDate>,
}
pub fn receipt(text: &str) -> Receipt {
    static LABELS: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            "genel toplam|grand total|odenecek|amount due|total due",
            r"toplam tutar|^toplam\b|^total\b",
            r"^tutar\b|^nakit\b|^kredi karti\b",
        ]
        .map(pattern)
    });
    static IGNORED: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"ara\s*toplam|subtotal|kdv|vergi|tax|indirim|discount|para ustu|change")
    });
    static HEAD: LazyLock<Regex> =
        LazyLock::new(|| pattern("fis|fatura|tarih|saat|receipt|invoice|hosgeldiniz"));
    static LETTERS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\p{L}{3}"));
    let lines = lines(text);
    let total = LABELS.iter().find_map(|label| {
        lines.iter().enumerate().find_map(|(i, line)| {
            let folded = fold(line);
            if !has(label, &folded) || has(&IGNORED, &folded) {
                return None;
            }
            let next = lines
                .get(i + 1)
                .filter(|l| !has(&IGNORED, &fold(l)))
                .copied()
                .unwrap_or_default();
            let found = amounts(line, true)
                .pop()
                .or_else(|| amounts(next, true).pop())?;
            (found.value > 0. && found.value <= 10_000_000.)
                .then(|| (found.value, currency(&format!("{line} {next} {text}"))))
        })
    });
    let latest = Local::now() + TimeDelta::hours(12);
    let day = ANY_DATE
        .captures_iter(text)
        .flatten()
        .filter_map(|c| date(&c))
        .filter(|d| at_noon(*d) < latest)
        .min();
    let note = lines
        .iter()
        .take(6)
        .find(|l| has(&LETTERS, l) && !has(&HEAD, &fold(l)))
        .map(|l| l.chars().take(120).collect())
        .unwrap_or_default();
    let (amount, money) = total.unzip();
    Receipt {
        note,
        amount,
        currency: money.unwrap_or_else(|| currency(text)),
        day,
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Transaction {
    /// The same row of the same statement has the same one, also in the web client: it is not taken twice.
    pub id: String,
    pub day: NaiveDate,
    pub about: String,
    pub amount: f64,
    pub currency: String,
    pub transfer: bool,
    pub incoming: bool,
}
pub fn statement(text: &str) -> Vec<Transaction> {
    static EXCLUDED: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"\b(?:toplam|total|bakiye|balance)\b|ekstre odeme|kart odeme|borc odeme|onceki donem",
        )
    });
    static TRANSFER: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:virman|havale|eft|fast)\b"));
    static INCOMING: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"\b(?:iade|refund|reversal|alacak|credit)\b|para yatirma|gelen (?:havale|eft|fast)",
        )
    });
    static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"\p{L}{2}|(?!T\d\d:)\p{L}\d{2}"));
    static LETTERS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\p{L}{2}"));
    static GAPS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s{2,}"));
    const AROUND: [char; 7] = ['"', ',', ';', ' ', '\t', '\u{a0}', '\u{202f}'];
    let (spaced, lines) = (amounts::groups_apart(), lines(text));
    let is_row = |l: &str| has(&ROW_DATE, l);
    let mut times: HashMap<String, usize> = HashMap::new();
    let mut out = vec![];
    for (i, line) in lines.iter().enumerate() {
        let Some(found) = ROW_DATE.captures(line).ok().flatten() else {
            continue;
        };
        let Some(day) = date(&found) else { continue };
        let mut details = line[found.get(0).map_or(0, |m| m.end())..].to_owned();
        let mut prices = amounts(&details, spaced);
        let next = lines.get(i + 1).filter(|l| !is_row(l));
        if let (true, Some(next)) = (prices.is_empty(), next) {
            details = format!("{details} {next}");
            prices = amounts(&details, spaced);
        }
        let Some(price) = prices.first().copied() else {
            continue;
        };
        let before = &details[..price.from];
        let mut about = before.to_owned();
        // A name, also a short one like "A101" (but not the "T12:30" of a time).
        if !has(&NAME, before) {
            let mut end = price.to;
            for other in &prices[1..] {
                if !details[end..other.from].trim_matches(AROUND).is_empty() {
                    break;
                }
                end = other.to;
            }
            about = details[end..].to_owned();
            if let (false, Some(next)) = (has(&LETTERS, &about), next)
                && amounts(next, spaced).is_empty()
            {
                about = format!("{about} {next}");
            }
        }
        let about = ACCOUNT.replace_all(&about, "");
        let about = GAPS
            .replace_all(about.trim_matches(AROUND), " ")
            .into_owned();
        let name = fold(&about);
        if about.chars().count() < 2
            || has(&EXCLUDED, &name)
            || price.value == 0.
            || price.value.abs() > 9_999_999_999.99
        {
            continue;
        }
        let currency = currency(&details);
        let source = format!("{day}|{about}|{}|{currency}", price.value);
        let n = times
            .entry(source.clone())
            .and_modify(|n| *n += 1)
            .or_insert(1);
        let hash = Sha256::digest(format!("statement:{source}:{n}"));
        out.push(Transaction {
            id: hash[..12].iter().map(|b| format!("{b:02x}")).collect(),
            day,
            about: about.chars().take(120).collect(),
            amount: price.value,
            currency,
            transfer: has(&TRANSFER, &name),
            incoming: has(&INCOMING, &name),
        });
    }
    out
}

// The text of a document

/// Why a document cannot be read, as the key of a text.
pub type Reason = &'static str;

/// Letters with their places: a row of a table is put together from what stands at one height.
#[derive(Default)]
struct Page {
    letters: Vec<(f64, f64, f64, String)>,
}
impl OutputDev for Page {
    fn begin_page(
        &mut self,
        _: u32,
        _: &MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(
        &mut self,
        at: &Transform,
        width: f64,
        _: f64,
        size: f64,
        letter: &str,
    ) -> Result<(), OutputError> {
        let size = (at.m11 * size).abs().max((at.m12 * size).abs());
        self.letters
            .push((at.m32, at.m31, at.m31 + width * size, letter.into()));
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}
impl Page {
    fn text(mut self) -> String {
        self.letters.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut rows: Vec<Vec<(f64, f64, String)>> = vec![];
        let mut height = f64::INFINITY;
        for (y, from, to, letter) in self.letters {
            if height - y > 2. || rows.is_empty() {
                rows.push(vec![]);
                height = y;
            }
            if let Some(row) = rows.last_mut() {
                row.push((from, to, letter));
            }
        }
        let line = |mut row: Vec<(f64, f64, String)>| {
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut out, mut end) = (String::new(), f64::NEG_INFINITY);
            for (from, to, letter) in row {
                if from - end > 1.5 && !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
                out += &letter;
                end = to;
            }
            out
        };
        rows.into_iter().map(line).collect::<Vec<_>>().join("\n")
    }
}
fn pdf_text(bytes: &[u8]) -> Result<String, Reason> {
    const UNREAD: Reason = "expense-import.belge_okunamadi";
    let mut doc = Document::load_mem(bytes).map_err(|_| UNREAD)?;
    if doc.is_encrypted() {
        doc.decrypt("").map_err(|_| UNREAD)?;
    }
    let pages: Vec<u32> = doc.get_pages().into_keys().collect();
    if pages.len() > 50 {
        return Err("document-text.bir_seferde_en_fazla_50_pdf");
    }
    let mut all = vec![];
    for n in pages {
        let mut page = Page::default();
        output_doc_page(&doc, &mut page, n).map_err(|_| UNREAD)?;
        all.push(page.text());
    }
    Ok(all.join("\n"))
}
pub fn text_of(name: &str, bytes: &[u8]) -> Result<String, Reason> {
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("document-text.belge_en_fazla_20_mb_olabilir");
    }
    let text = match crate::pictures::ending(name).as_str() {
        // Banks still write in the old Turkish encoding.
        "txt" | "csv" => String::from_utf8(bytes.to_vec())
            .unwrap_or_else(|_| encoding_rs::WINDOWS_1254.decode(bytes).0.into_owned()),
        "pdf" => pdf_text(bytes)?,
        _ => return Err("document-text.pdf_gorsel_txt_veya_csv_secin"),
    };
    if text.trim().is_empty() {
        Err("expense-import.belgede_okunabilir_metin_bulunamadi")
    } else {
        Ok(text)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::language;
    use dioxus::prelude::*;
    use serde_json::{Value, json};
    #[test]
    fn as_the_web_client_reads_them() {
        let cases: Value =
            serde_json::from_str(include_str!("../../tests/statements.json")).unwrap();
        VirtualDom::new(|| rsx! {}).in_scope(dioxus::core::ScopeId::ROOT, || {
            language::speak("tr");
            for c in cases["statements"].as_array().unwrap() {
                let rows: Vec<Value> = statement(c["text"].as_str().unwrap())
                    .iter()
                    .map(|r| {
                        json!([
                            r.id,
                            r.day.to_string(),
                            r.about,
                            r.amount,
                            r.currency,
                            r.transfer,
                            r.incoming
                        ])
                    })
                    .collect();
                // A whole amount is written 1250 there and 1250.0 here.
                let same = rows.len() == c["rows"].as_array().unwrap().len()
                    && rows
                        .iter()
                        .zip(c["rows"].as_array().unwrap())
                        .all(|(a, b)| {
                            (0..7).all(|i| {
                                if i == 3 {
                                    a[i].as_f64() == b[i].as_f64()
                                } else {
                                    a[i] == b[i]
                                }
                            })
                        });
                assert!(same, "{c}\n{rows:?}");
            }
            for c in cases["receipts"].as_array().unwrap() {
                let r = receipt(c["text"].as_str().unwrap());
                assert_eq!(
                    (
                        json!(r.note),
                        r.amount,
                        json!(r.currency),
                        json!(r.day.map(|d| d.to_string()))
                    ),
                    (
                        c["note"].clone(),
                        c["amount"].as_f64(),
                        c["currency"].clone(),
                        c["day"].clone()
                    ),
                    "{c}"
                );
            }
        });
    }
    #[test]
    fn a_pdf() {
        let text = text_of("Ekstre.PDF", include_bytes!("../../tests/statement.pdf")).unwrap();
        assert_eq!(
            text,
            "03.11.2026 Şok Market İstanbul 129,90\n04.11.2026 Kira ödemesi 12.500,00\n05.11.2026 İade Trendyol -45,00"
        );
        assert!(
            text_of("a.pdf", b"yok").is_err()
                && text_of("a.jpg", b"x").is_err()
                && text_of("a.txt", b"  ").is_err()
        );
        assert_eq!(text_of("a.csv", &[0xde, b'o', b'k']).unwrap(), "Şok");
    }
}
