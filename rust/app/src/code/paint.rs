//! Colours for the languages files are written in most. It looks at words and signs only, not at the grammar: enough
//! to tell a comment from a string, whatever the language.

/// The colours of `.code-inks`, in their order
pub const WORD: u8 = 0;
pub const STRING: u8 = 1;
pub const NUMBER: u8 = 2;
pub const COMMENT: u8 = 3;
pub const CALL: u8 = 4;
pub const TYPE: u8 = 5;
pub const KEY: u8 = 6;
pub const TAG: u8 = 7;

pub struct Language {
    pub name: &'static str,
    endings: &'static [&'static str],
    /// What begins a comment that ends with the line, and what one is put between.
    pub line: &'static str,
    block: (&'static str, &'static str),
    quotes: &'static str,
    words: &'static str,
}
const C: (&str, &str) = ("/*", "*/");
const NO: (&str, &str) = ("", "");
#[rustfmt::skip]
const LANGUAGES: [Language; 19] = [
    Language { name: "JSON", endings: &["json", "jsonc", "webmanifest"], line: "//", block: C, quotes: "\"", words: "true false null" },
    Language { name: "Rust", endings: &["rs"], line: "//", block: C, quotes: "\"", words: "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where while" },
    Language { name: "JavaScript", endings: &["js", "mjs", "cjs", "jsx"], line: "//", block: C, quotes: "\"'`", words: "async await break case catch class const continue debugger default delete do else export extends false finally for from function if import in instanceof let new null of return static super switch this throw true try typeof undefined var void while yield" },
    Language { name: "TypeScript", endings: &["ts", "tsx", "mts"], line: "//", block: C, quotes: "\"'`", words: "abstract as async await break case catch class const continue declare default delete do else enum export extends false finally for from function if implements import in instanceof interface keyof let namespace new null of private protected public readonly return static super switch this throw true try type typeof undefined var void while yield" },
    Language { name: "Python", endings: &["py", "pyw"], line: "#", block: NO, quotes: "\"'", words: "and as assert async await break class continue def del elif else except False finally for from global if import in is lambda match None nonlocal not or pass raise return True try while with yield" },
    Language { name: "C", endings: &["c", "h"], line: "//", block: C, quotes: "\"'", words: "auto break case char const continue default do double else enum extern float for goto if inline int long register return short signed sizeof static struct switch typedef union unsigned void volatile while" },
    Language { name: "C++", endings: &["cpp", "cc", "cxx", "hpp", "ino"], line: "//", block: C, quotes: "\"'", words: "auto bool break case catch char class const constexpr continue default delete do double else enum explicit extern false float for friend if inline int long namespace new nullptr operator override private protected public return short signed sizeof static struct switch template this throw true try typedef typename union unsigned using virtual void while" },
    Language { name: "C#", endings: &["cs"], line: "//", block: C, quotes: "\"'", words: "abstract as async await base bool break byte case catch char class const continue decimal default delegate do double else enum event false finally float for foreach get if in int interface internal is lock long namespace new null object out override params partial private protected public readonly record ref return sealed set static string struct switch this throw true try typeof using var virtual void when where while yield" },
    Language { name: "Java", endings: &["java"], line: "//", block: C, quotes: "\"'", words: "abstract assert boolean break byte case catch char class continue default do double else enum extends false final finally float for if implements import instanceof int interface long native new null package private protected public record return short static super switch synchronized this throw throws true try var void volatile while" },
    Language { name: "Kotlin", endings: &["kt", "kts"], line: "//", block: C, quotes: "\"'", words: "as break by class companion continue data do else false for fun if import in init interface internal is null object open override package private protected public return sealed super suspend this throw true try typealias val var when while" },
    Language { name: "Go", endings: &["go"], line: "//", block: C, quotes: "\"'`", words: "break case chan const continue default defer else fallthrough false for func go goto if import interface map nil package range return select struct switch true type var" },
    Language { name: "PHP", endings: &["php"], line: "//", block: C, quotes: "\"'", words: "abstract and array as break case catch class const continue default do echo else elseif extends false final finally fn for foreach function global if implements interface match namespace new null or private protected public readonly require return static switch this throw true try use while" },
    Language { name: "CSS", endings: &["css", "scss", "less"], line: "", block: C, quotes: "\"'", words: "" },
    Language { name: "HTML", endings: &["html", "htm", "xml", "svg", "vue"], line: "", block: ("<!--", "-->"), quotes: "", words: "" },
    Language { name: "SQL", endings: &["sql"], line: "--", block: C, quotes: "'\"", words: "ADD ALTER AND AS ASC BEGIN BETWEEN BY CASE COMMIT CREATE DEFAULT DELETE DESC DISTINCT DROP ELSE END EXISTS FOREIGN FROM GROUP HAVING IN INDEX INNER INSERT INTO IS JOIN KEY LEFT LIKE LIMIT NOT NULL ON OR ORDER OUTER PRIMARY REFERENCES RIGHT SELECT SET TABLE THEN UNION UNIQUE UPDATE VALUES VIEW WHEN WHERE WITH" },
    Language { name: "Shell", endings: &["sh", "bash", "zsh"], line: "#", block: NO, quotes: "\"'", words: "case do done elif else esac exit export fi for function if in local read return set shift then until while" },
    Language { name: "YAML", endings: &["yml", "yaml"], line: "#", block: NO, quotes: "\"'", words: "true false null yes no on off" },
    Language { name: "TOML", endings: &["toml", "ini", "conf", "cfg", "env", "properties"], line: "#", block: NO, quotes: "\"'", words: "true false" },
    Language { name: "PowerShell", endings: &["ps1", "psm1"], line: "#", block: ("<#", "#>"), quotes: "\"'", words: "begin break catch continue do else elseif end exit finally for foreach function if in param process return switch throw trap try until while" },
];
/// More than this is shown without colours: every key would wait for them.
const MOST: usize = 120_000;

pub fn language(name: &str) -> Option<&'static Language> {
    let ending = name.rsplit_once('.')?.1.to_lowercase();
    LANGUAGES
        .iter()
        .find(|l| l.endings.contains(&ending.as_str()))
}
fn part_of_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}
/// A colour, and the characters that have it.
pub fn paint(l: &Language, text: &str) -> Vec<(u8, usize, usize)> {
    if text.len() > MOST {
        return vec![];
    }
    let c: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let starts = |i: usize, sign: &str| {
        !sign.is_empty()
            && sign
                .chars()
                .enumerate()
                .all(|(n, s)| c.get(i + n) == Some(&s))
    };
    let until = |from: usize, sign: &str| {
        (from..c.len())
            .find(|i| starts(*i, sign))
            .map_or(c.len(), |i| i + sign.chars().count())
    };
    let line_end = |from: usize| (from..c.len()).find(|i| c[*i] == '\n').unwrap_or(c.len());
    // The next sign that is no room
    let after = |from: usize| c[from..].iter().find(|c| !c.is_whitespace()).copied();
    // A string ends with its sign; only the longer ones go over the end of a line.
    let string = |from: usize| {
        let sign = c[from];
        let three: String = [sign; 3].iter().collect();
        if sign != '`' && l.name == "Python" && starts(from, &three) {
            return until(from + 3, &three);
        }
        let mut i = from + 1;
        while i < c.len() && c[i] != sign {
            if c[i] == '\n' && sign != '`' && l.name != "Rust" {
                return i;
            }
            i += if c[i] == '\\' { 2 } else { 1 };
        }
        (i + 1).min(c.len())
    };
    let (html, css) = (l.name == "HTML", l.name == "CSS");
    let words: Vec<&str> = l.words.split(' ').collect();
    // Within a tag of HTML; how deep the braces of CSS are
    let (mut tag, mut depth) = (false, 0);
    let mut i = 0;
    while i < c.len() {
        let (from, sign) = (i, c[i]);
        // "#" in the middle of a word or an address begins nothing.
        let free = i == 0 || !l.line.starts_with('#') || c[i - 1].is_whitespace();
        if free && starts(i, l.line) {
            i = line_end(i);
            out.push((COMMENT, from, i));
        } else if starts(i, l.block.0) {
            i = until(i + l.block.0.len(), l.block.1);
            out.push((COMMENT, from, i));
        } else if html {
            i += 1;
            if sign == '<'
                && c.get(i)
                    .is_some_and(|c| c.is_alphabetic() || "/!?".contains(*c))
            {
                while i < c.len() && (part_of_word(c[i]) || "/!?-:".contains(c[i])) {
                    i += 1;
                }
                tag = true;
                out.push((TAG, from, i));
            } else if sign == '>' && tag {
                tag = false;
                out.push((TAG, from, i));
            } else if tag && (sign == '"' || sign == '\'') {
                i = (i..c.len())
                    .find(|i| c[*i] == sign)
                    .map_or(c.len(), |i| i + 1);
                out.push((STRING, from, i));
            } else if tag && part_of_word(sign) {
                while i < c.len() && (part_of_word(c[i]) || "-:.@".contains(c[i])) {
                    i += 1;
                }
                out.push((KEY, from, i));
            }
        } else if l.quotes.contains(sign) {
            i = string(i);
            let key = l.name == "JSON" && after(i) == Some(':');
            out.push((if key { KEY } else { STRING }, from, i));
        } else if sign.is_ascii_digit() {
            while i < c.len()
                && (part_of_word(c[i])
                    || (c[i] == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit))
                    || c[i] == '%')
            {
                i += 1;
            }
            out.push((NUMBER, from, i));
        } else if part_of_word(sign) || (css && "-@.#".contains(sign)) {
            i += 1;
            while i < c.len()
                && (part_of_word(c[i])
                    || (c[i] == '-' && matches!(l.name, "CSS" | "YAML" | "TOML" | "PowerShell")))
            {
                i += 1;
            }
            let word: String = c[from..i].iter().collect();
            let known = if l.name == "SQL" {
                words.contains(&word.to_uppercase().as_str())
            } else {
                words.contains(&word.as_str())
            };
            let next = after(i);
            let ink = if css {
                match (sign, depth) {
                    ('@', _) => Some(WORD),
                    _ if next == Some(':') && depth > 0 => Some(KEY),
                    _ if next == Some('(') => Some(CALL),
                    ('#', 1..) => Some(NUMBER),
                    (_, 0) => Some(TAG),
                    _ => None,
                }
            } else if known {
                Some(WORD)
            } else if matches!(l.name, "YAML" | "TOML") {
                let first = c[..from]
                    .iter()
                    .rev()
                    .take_while(|c| **c != '\n')
                    .all(|c| c.is_whitespace() || *c == '-');
                (first && matches!(next, Some(':' | '='))).then_some(KEY)
            } else if c.get(i) == Some(&'(') || (l.name == "Rust" && c.get(i) == Some(&'!')) {
                Some(CALL)
            } else {
                sign.is_uppercase().then_some(TYPE)
            };
            out.extend(ink.map(|ink| (ink, from, i)));
        } else {
            match sign {
                '{' => depth += 1,
                '}' => depth = (depth - 1).max(0),
                _ => {}
            }
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn said(file: &str, text: &str) -> Vec<(u8, String)> {
        let part =
            |(ink, a, b): (u8, usize, usize)| (ink, text.chars().skip(a).take(b - a).collect());
        paint(language(file).unwrap(), text)
            .into_iter()
            .map(part)
            .collect()
    }
    fn is(found: Vec<(u8, String)>, wanted: &[(u8, &str)]) {
        let found: Vec<(u8, &str)> = found.iter().map(|f| (f.0, f.1.as_str())).collect();
        assert_eq!(found, wanted);
    }
    #[test]
    fn colours() {
        is(
            said("a.rs", "let Ş = f(\"a\\\"b\", 1.5); // ç"),
            &[
                (WORD, "let"),
                (TYPE, "Ş"),
                (CALL, "f"),
                (STRING, "\"a\\\"b\""),
                (NUMBER, "1.5"),
                (COMMENT, "// ç"),
            ],
        );
        is(
            said("a.json", "{\"a\": [true, \"b\"]}"),
            &[(KEY, "\"a\""), (WORD, "true"), (STRING, "\"b\"")],
        );
        is(
            said("a.html", "<a href=\"x\">if 1</a><!-- n -->"),
            &[
                (TAG, "<a"),
                (KEY, "href"),
                (STRING, "\"x\""),
                (TAG, ">"),
                (TAG, "</a"),
                (TAG, ">"),
                (COMMENT, "<!-- n -->"),
            ],
        );
        is(
            said("a.css", ".a { color: #fff; } /* x */"),
            &[
                (TAG, ".a"),
                (KEY, "color"),
                (NUMBER, "#fff"),
                (COMMENT, "/* x */"),
            ],
        );
        is(
            said("a.py", "'''x\ny''' # z"),
            &[(STRING, "'''x\ny'''"), (COMMENT, "# z")],
        );
        is(
            said("a.yml", "url: http://x#y\n- on: 1"),
            &[(KEY, "url"), (WORD, "on"), (NUMBER, "1")],
        );
        is(
            said("a.sql", "select 'a' from T"),
            &[
                (WORD, "select"),
                (STRING, "'a'"),
                (WORD, "from"),
                (TYPE, "T"),
            ],
        );
    }
    #[test]
    fn whatever_it_gets() {
        for l in &LANGUAGES {
            for text in [
                "\"", "\\", "'\\", "/*", "<!-- ", "<", "`a\n", "}}}{", "ğ\"", "1.", "#", "--",
            ] {
                let n = text.chars().count();
                assert!(
                    paint(l, text).iter().all(|p| p.1 < p.2 && p.2 <= n),
                    "{} {text:?}",
                    l.name
                );
            }
        }
    }
}
