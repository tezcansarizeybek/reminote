//! Decisions and tasks in what was said, word for word: nothing is made up, some may be missed
//! (web/src/meeting-text.ts).
use fancy_regex::Regex;
use std::sync::LazyLock;

fn pattern(body: &str) -> Regex {
    Regex::new(body).expect("a part of a sentence")
}
fn has(part: &Regex, text: &str) -> bool {
    part.is_match(text).unwrap_or(false)
}
static DECIDED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)(?<!\p{L})(karar (ver|al)|kararlaştır|kararımız|anlaştık|mutabık|onayla(dık|ndı)|ertele(dik|ndi|iyoruz)|erteliyoruz|bırak(ıyoruz|tık)|vazgeçtik|iptal (ettik|edildi|ediyoruz)|decided|agreed|approved|postponed|cancell?ed|(we'll|we will|let's) go with)",
    )
});
static ASKED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)(\p{L}{2,}[ae]c[ae](ğım|ğim|ğız|ğiz)|\p{L}+[ıiuüae]r m[ıiuü]s[ıiuü]n([ıiuü]z)?|(?!olsun)\p{L}{2,}(?<!m[ıiuü])s[ıiuü]n(lar|ler)?|\p{L}{2,}(?<![nl])(?<![nl]y)[ae]c[ae]k(lar|ler)?|gerekiyor|lazım)\s*[.!?…]*$",
    )
});
static ASKED_EN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"\b(action item|please|(can|could|would) you|(I|we|he|she|they|you|[A-Z]\p{L}+)('ll| will)|(I|we|you|they) (need|have) to|(he|she|[A-Z]\p{L}+) (needs|has) to)\b",
    )
});
static TALK: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)(konuş|görüş|bakaca|değineceğ)\p{L}*\s*[.!?…]*$|\bwill (talk|discuss|look at)\b")
});
static TIME: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*\[[\d:]+\]\s*"));
static SENTENCE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?<=[.!?…])\s+"));
static HEADING: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(?:#+\s*|\*\*)(.+)"));
static LISTED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\s*(?:[-*•]|\d+[.)])\s+(?!\[[xX]\])(.+)"));
static BOXED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*[-*]\s*\[ ?\]\s*(.+)"));

fn add(list: &mut Vec<String>, text: &str) {
    if !list.iter().any(|l| l == text) {
        list.push(text.into());
    }
}
/// The decisions, then the tasks.
pub fn highlights(transcript: &str) -> (Vec<String>, Vec<String>) {
    let (mut decisions, mut tasks) = (vec![], vec![]);
    for line in transcript.lines() {
        let line = TIME.replace(line, "");
        for part in SENTENCE.split(&line).flatten() {
            let s: String = part.trim().chars().take(300).collect();
            if !s.contains(' ') {
                continue;
            }
            if has(&DECIDED, &s) {
                add(&mut decisions, &s);
            } else if !has(&TALK, &s) && (has(&ASKED, &s) || has(&ASKED_EN, &s)) {
                add(&mut tasks, &s);
            }
        }
    }
    (decisions, tasks)
}
/// The tasks of a summary: checklist lines, and plain list lines under the heading for tasks.
pub fn tasks_in(summary: &str) -> Vec<String> {
    let first = |part: &Regex, line: &str| {
        part.captures(line)
            .ok()
            .flatten()
            .and_then(|c| Some(c.get(1)?.as_str().to_owned()))
    };
    let (mut under, mut out) = (false, vec![]);
    for line in summary.lines() {
        if let Some(h) = first(&HEADING, line) {
            let h = h.to_lowercase();
            under = ["görev", "task", "action", "yapılacak"]
                .iter()
                .any(|w| h.contains(w));
            continue;
        }
        let found = first(&BOXED, line).or_else(|| under.then(|| first(&LISTED, line)).flatten());
        let text: String = found
            .unwrap_or_default()
            .replace("**", "")
            .trim()
            .chars()
            .take(200)
            .collect();
        if !text.is_empty()
            && !matches!(
                text.trim_end_matches('.').to_lowercase().as_str(),
                "yok" | "none" | "belirtilmedi" | "-"
            )
        {
            add(&mut out, &text);
        }
    }
    out
}
/// Whole lines, or sentences of very long ones, in parts of at most `most` characters.
pub fn parts(text: &str, most: usize) -> Vec<String> {
    let (mut out, mut part) = (vec![], String::new());
    for piece in text.split_inclusive(['\n', '.', '!', '?']) {
        for bit in piece.chars().collect::<Vec<_>>().chunks(most) {
            if !part.is_empty() && part.chars().count() + bit.len() > most {
                out.push(std::mem::take(&mut part).trim().to_owned());
            }
            part.extend(bit);
        }
    }
    out.push(part.trim().to_owned());
    out.retain(|p| !p.is_empty());
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    /// The same examples as web/src/meeting-text.test.ts
    #[test]
    fn word_for_word() {
        let (d, t) = highlights(
            "[00:00] Bugün yeni sürümün yayın tarihini konuşacağız.\n[00:14] Bence cuma günü çıkalım, çünkü testler perşembe bitiyor. Ayşe, sen sürüm notlarını perşembe akşamına kadar hazırlar mısın?\n[00:31] Mehmet de sunucu yedeğini alsın. Bütçe konusunu gelecek haftaya bırakıyoruz. Karar verildi, sürüm cuma saat onda yayınlanacak.",
        );
        assert_eq!(
            d,
            [
                "Bütçe konusunu gelecek haftaya bırakıyoruz.",
                "Karar verildi, sürüm cuma saat onda yayınlanacak."
            ]
        );
        assert_eq!(
            t,
            [
                "Ayşe, sen sürüm notlarını perşembe akşamına kadar hazırlar mısın?",
                "Mehmet de sunucu yedeğini alsın."
            ]
        );
        let (d, t) = highlights(
            "Geçen ay kırk iki şikayet geldi. Zeynep teklifleri karşılaştırıp bana salı günü göndersin. Ben de iade formunu sadeleştireceğim. Ali raporu hazırlayacak. Hayırlı olsun. Nasılsın? Mağaza açılışını marta erteledik.",
        );
        assert_eq!(d, ["Mağaza açılışını marta erteledik."]);
        assert_eq!(
            t,
            [
                "Zeynep teklifleri karşılaştırıp bana salı günü göndersin.",
                "Ben de iade formunu sadeleştireceğim.",
                "Ali raporu hazırlayacak."
            ]
        );
        let (d, t) = highlights(
            "We will talk about the release. We agreed to ship on Friday. Anna will write the notes. It rained.",
        );
        assert_eq!(
            (d, t),
            (
                vec!["We agreed to ship on Friday.".to_owned()],
                vec!["Anna will write the notes.".to_owned()]
            )
        );
    }
    #[test]
    fn tasks_of_a_summary() {
        assert_eq!(
            tasks_in(
                "## Özet\n- Konuşuldu\n## Kararlar\n1. Cuma yayın\n## Görevler\n- **Ayşe**: Notları hazırlar\n- [ ] Mehmet: yedek\n- [x] Bitti\n- Yok"
            ),
            ["Ayşe: Notları hazırlar", "Mehmet: yedek"]
        );
        assert_eq!(tasks_in("- [ ] Tek görev\n- Not"), ["Tek görev"]);
    }
    #[test]
    fn in_parts() {
        let text = format!("Bir cümle. İkinci cümle!\nYeni satır\n{}", "x".repeat(50));
        let list = parts(&text, 25);
        let bare = |s: &str| s.split_whitespace().collect::<String>();
        assert!(
            list.iter().all(|p| p.chars().count() <= 25) && bare(&list.join("")) == bare(&text)
        );
    }
}
