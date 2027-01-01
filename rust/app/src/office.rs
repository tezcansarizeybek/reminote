//! What Word, PowerPoint and Excel files say, and changing the text of the first two. Only the text inside the runs
//! is replaced, so everything else in the file stays as it was (web/src/file-office-model.ts, file-sheet-model.ts).
use chrono::{Duration, NaiveDate};
use quick_xml::{
    Reader,
    escape::{escape, unescape},
    events::{BytesStart, Event},
};
use std::{
    collections::{BTreeMap, HashMap},
    io::{Cursor, Read, Write},
    ops::Range,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Unpacked, all of it together: a small file can be made to unpack into an endless one.
const LARGEST: u64 = 64 * 1024 * 1024;
type Parts = BTreeMap<String, String>;

/// A run's text: where its tag and its text are in the part, and what it says.
#[derive(Clone, Debug, PartialEq)]
struct Run {
    tag: Range<usize>,
    at: Range<usize>,
    text: String,
}
/// A paragraph, or what is between two line breaks or tabs of one.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    part: String,
    runs: Vec<Run>,
    pub heading: bool,
}
impl Line {
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
    /// The slide it is on; 0 in a document.
    pub fn slide(&self) -> usize {
        if self.part.starts_with("ppt/") {
            number(&self.part)
        } else {
            0
        }
    }
    /// What each run says when the line becomes `now`. What did not change stays in its run, with its looks.
    fn spread(&self, now: &str) -> Vec<String> {
        let (old, new): (Vec<char>, Vec<char>) =
            (self.text().chars().collect(), now.chars().collect());
        let most = old.len().min(new.len());
        let front = (0..most).take_while(|i| old[*i] == new[*i]).count();
        let back = (0..most - front)
            .take_while(|i| old[old.len() - 1 - i] == new[new.len() - 1 - i])
            .count();
        let (mut from, mut written) = (0, false);
        self.runs
            .iter()
            .map(|run| {
                let to = from + run.text.chars().count();
                let mut text: String = old[from..to.min(front).max(from)].iter().collect();
                if !written && front <= to {
                    text.extend(&new[front..new.len() - back]);
                    written = true;
                }
                text.extend(&old[(old.len() - back).clamp(from, to)..to]);
                from = to;
                text
            })
            .collect()
    }
}
fn number(path: &str) -> usize {
    path.chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}
fn unpack(bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Option<Parts> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let (mut left, mut out) = (LARGEST, Parts::new());
    for i in 0..zip.len() {
        let file = zip.by_index(i).ok()?;
        let name = file.name().to_owned();
        if !wanted(&name) {
            continue;
        }
        let mut text = String::new();
        // What the archive says of a size is not to be trusted.
        let read = file.take(left + 1).read_to_string(&mut text).ok()? as u64;
        left = left.checked_sub(read)?;
        out.insert(name, text);
    }
    Some(out)
}
fn is_text(path: &str) -> bool {
    let name = |dir: &str| path.strip_prefix(dir).and_then(|p| p.strip_suffix(".xml"));
    let counted = |n: &str, kind: &str| {
        n.strip_prefix(kind)
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
    };
    name("word/").is_some_and(|n| n == "document" || counted(n, "header") || counted(n, "footer"))
        || name("ppt/slides/").is_some_and(|n| counted(n, "slide"))
}
fn attribute(tag: &BytesStart, name: &str) -> Option<String> {
    let found = tag
        .attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == name)?;
    Some(unescape(&found.value).ok()?.into_owned())
}
/// The lines of one part.
fn lines_of(part: &str, xml: &str) -> Option<Vec<Line>> {
    let mut reader = Reader::from_str(xml);
    // Text boxes stand inside a paragraph, and have their own.
    let (mut open, mut inside): (Vec<Vec<Line>>, Vec<String>) = (vec![], vec![]);
    let mut out = vec![];
    let mut text = None::<Range<usize>>;
    let fresh = |heading| Line {
        part: part.into(),
        runs: vec![],
        heading,
    };
    loop {
        let before = reader.buffer_position() as usize;
        let event = reader.read_event().ok()?;
        let after = reader.buffer_position() as usize;
        let in_run = inside.last().is_some_and(|n| n == "r");
        match &event {
            Event::Start(e) | Event::Empty(e) => {
                let name = e.local_name().as_ref().to_owned();
                match name.as_str() {
                    "p" => {
                        if matches!(event, Event::Start(_)) {
                            open.push(vec![fresh(false)]);
                        }
                    }
                    "t" if in_run && matches!(event, Event::Start(_)) => text = Some(before..after),
                    "tab" | "br" | "cr" if in_run || name == "br" => {
                        if let Some(lines) = open.last_mut() {
                            let heading = lines.last().is_some_and(|l| l.heading);
                            lines.push(fresh(heading));
                        }
                    }
                    "pStyle" => {
                        let style = attribute(e, "val").unwrap_or_default().to_lowercase();
                        if let Some(line) = open.last_mut().and_then(|l| l.last_mut()) {
                            line.heading = ["heading", "title", "balk", "konu"]
                                .iter()
                                .any(|h| style.starts_with(h));
                        }
                    }
                    // A slide's title
                    "ph" => {}
                    _ => {}
                }
                if matches!(event, Event::Start(_)) {
                    inside.push(name);
                }
            }
            Event::End(e) => {
                inside.pop();
                match e.local_name().as_ref() {
                    "t" => {
                        if let (Some(tag), Some(line)) =
                            (text.take(), open.last_mut().and_then(|l| l.last_mut()))
                        {
                            let at = tag.end..before;
                            line.runs.push(Run {
                                text: unescape(&xml[at.clone()]).ok()?.into_owned(),
                                tag,
                                at,
                            });
                        }
                    }
                    "p" => out.extend(
                        open.pop()
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|l| !l.runs.is_empty()),
                    ),
                    _ => {}
                }
            }
            Event::Eof => return Some(out),
            _ => {}
        }
    }
}
/// The lines of a .docx or .pptx that can be changed; None when it is not one.
pub fn read(bytes: &[u8]) -> Option<Vec<Line>> {
    let parts = unpack(bytes, is_text)?;
    let mut names: Vec<&String> = parts.keys().collect();
    // The document itself first, then its headers and footers; slides in their order.
    names.sort_by_key(|n| (!n.ends_with("document.xml"), number(n), (*n).clone()));
    (!names.is_empty()).then_some(())?;
    let mut all = vec![];
    for name in names {
        all.extend(lines_of(name, &parts[name])?);
    }
    Some(all)
}
/// The file with some of its lines changed.
pub fn write(bytes: &[u8], lines: &[Line], changed: &BTreeMap<usize, String>) -> Option<Vec<u8>> {
    let mut edits: HashMap<&str, Vec<(Range<usize>, String)>> = HashMap::new();
    for (line, now) in changed
        .iter()
        .filter_map(|(i, now)| Some((lines.get(*i)?, now)))
    {
        // A control character would make the file unreadable.
        let now: String = now
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        for (run, text) in line
            .runs
            .iter()
            .zip(line.spread(&now))
            .filter(|(r, text)| r.text != *text)
        {
            edits
                .entry(&line.part)
                .or_default()
                .push((run.tag.start..run.at.end, text));
        }
    }
    let parts = unpack(bytes, |n| edits.contains_key(n))?;
    let mut zip = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut out = ZipWriter::new(Cursor::new(vec![]));
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i).ok()?;
        let name = file.name().to_owned();
        let Some(edits) = edits.get_mut(name.as_str()) else {
            out.raw_copy_file(file).ok()?;
            continue;
        };
        let (mut xml, word) = (parts.get(&name)?.clone(), name.starts_with("word/"));
        edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
        for (at, text) in edits {
            let end = at.start + xml[at.clone()].find('>')?;
            let tag = &xml[at.start..end];
            // Word drops the spaces at the ends unless told. Slides keep them, and do not allow the attribute.
            let keep = if word && text.trim() != text && !tag.contains("xml:space") {
                " xml:space=\"preserve\""
            } else {
                ""
            };
            let new = format!("{tag}{keep}>{}", escape(text.as_str()));
            xml.replace_range(at.clone(), &new);
        }
        out.start_file(name, SimpleFileOptions::default()).ok()?;
        out.write_all(xml.as_bytes()).ok()?;
    }
    Some(out.finish().ok()?.into_inner())
}

// Tables

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    /// There is more than is shown.
    pub cut: bool,
}
const ROWS: usize = 500;
const COLUMNS: usize = 60;

/// "C7" is column 2, row 6.
fn place(name: &str) -> Option<(usize, usize)> {
    let letters = name.bytes().take_while(u8::is_ascii_alphabetic).count();
    let column = name[..letters].bytes().try_fold(0usize, |n, b| {
        n.checked_mul(26)?
            .checked_add((b.to_ascii_uppercase() - b'A') as usize + 1)
    })?;
    Some((
        name[letters..].parse::<usize>().ok()?.checked_sub(1)?,
        column.checked_sub(1)?,
    ))
}
/// Walks a part: what is opened (and whether it is empty), what is closed, and the text between.
fn walk(xml: &str, mut each: impl FnMut(Step)) -> Option<()> {
    let mut reader = Reader::from_str(xml);
    let mut from = 0;
    loop {
        let before = reader.buffer_position() as usize;
        let event = reader.read_event().ok()?;
        match event {
            Event::Start(e) => {
                from = reader.buffer_position() as usize;
                each(Step::Open(&e));
            }
            Event::Empty(e) => {
                each(Step::Open(&e));
                each(Step::Close(e.local_name().as_ref(), ""));
            }
            Event::End(e) => {
                each(Step::Close(
                    e.local_name().as_ref(),
                    xml.get(from..before).unwrap_or_default(),
                ));
                from = reader.buffer_position() as usize;
            }
            Event::Eof => return Some(()),
            _ => {}
        }
    }
}
enum Step<'a> {
    Open(&'a BytesStart<'a>),
    /// With the text right before it
    Close(&'a str, &'a str),
}
fn said(text: &str) -> String {
    unescape(text).map(|t| t.into_owned()).unwrap_or_default()
}
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Plain,
    Day,
    Time,
    Percent,
}
fn shown(id: usize, code: Option<&String>) -> Shown {
    match (id, code) {
        (14..=17 | 22, None) => Shown::Day,
        (18..=21 | 45..=47, None) => Shown::Time,
        (9 | 10, None) => Shown::Percent,
        (_, Some(code)) => {
            // Words in quotes and colours in brackets are no pattern.
            let mut quiet = None;
            let code: String = code
                .to_lowercase()
                .chars()
                .filter(|c| match (quiet, c) {
                    (Some(end), c) => {
                        if *c == end {
                            quiet = None
                        }
                        false
                    }
                    (None, '"') => {
                        quiet = Some('"');
                        false
                    }
                    (None, '[') => {
                        quiet = Some(']');
                        false
                    }
                    _ => true,
                })
                .collect();
            if code.contains('y') || code.contains('d') {
                Shown::Day
            } else if code.contains('h') {
                Shown::Time
            } else if code.contains('%') {
                Shown::Percent
            } else {
                Shown::Plain
            }
        }
        _ => Shown::Plain,
    }
}
fn cell(value: &str, how: Shown, from_1904: bool) -> String {
    let Ok(n) = value.parse::<f64>() else {
        return value.into();
    };
    let seconds = (n.fract() * 86_400.).round() as i64;
    let clock = || format!("{:02}:{:02}", seconds / 3600, seconds / 60 % 60);
    match how {
        Shown::Day if (0. ..2_958_466.).contains(&n) => {
            let start = if from_1904 {
                NaiveDate::from_ymd_opt(1904, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(1899, 12, 30)
            };
            let day = start
                .map(|d| {
                    (d + Duration::days(n as i64))
                        .format("%Y-%m-%d")
                        .to_string()
                })
                .unwrap_or_default();
            if seconds > 0 {
                format!("{day} {}", clock())
            } else {
                day
            }
        }
        Shown::Time if (0. ..1.).contains(&n) => clock(),
        Shown::Percent => format!("{}%", tidy(n * 100.)),
        _ => tidy(n),
    }
}
/// 0.1 + 0.2 is stored as 0.30000000000000004.
fn tidy(n: f64) -> String {
    let text = format!("{n:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}
/// The sheets of an .xlsx as they were last saved: formulas with the results Excel left in the file.
pub fn sheets(bytes: &[u8]) -> Option<Vec<Sheet>> {
    let parts = unpack(bytes, |n| {
        n.starts_with("xl/") && (n.ends_with(".xml") || n == "xl/_rels/workbook.xml.rels")
    })?;
    let mut targets = HashMap::new();
    walk(parts.get("xl/_rels/workbook.xml.rels")?, |s| {
        if let Step::Open(e) = s
            && let (Some(id), Some(to)) = (attribute(e, "Id"), attribute(e, "Target"))
        {
            targets.insert(
                id,
                to.strip_prefix('/')
                    .map_or_else(|| format!("xl/{to}"), str::to_owned),
            );
        }
    })?;
    let (mut names, mut from_1904) = (vec![], false);
    walk(parts.get("xl/workbook.xml")?, |s| {
        let Step::Open(e) = s else { return };
        match e.local_name().as_ref() {
            // "id" is the relation; "sheetId" is something else.
            "sheet" => names.extend(attribute(e, "name").zip(attribute(e, "id"))),
            "workbookPr" => {
                from_1904 = matches!(attribute(e, "date1904").as_deref(), Some("1" | "true"))
            }
            _ => {}
        }
    })?;
    let mut shared: Vec<String> = vec![];
    // The reading of a word in small letters above it is not part of it.
    let mut sound = false;
    if let Some(xml) = parts.get("xl/sharedStrings.xml") {
        walk(xml, |s| match s {
            Step::Open(e) => match e.local_name().as_ref() {
                "si" => shared.push(String::new()),
                "rPh" => sound = true,
                _ => {}
            },
            Step::Close("rPh", _) => sound = false,
            Step::Close("t", text) if !sound => {
                if let Some(last) = shared.last_mut() {
                    last.push_str(&said(text))
                }
            }
            _ => {}
        })?;
    }
    let (mut codes, mut looks, mut cells) = (HashMap::new(), vec![], false);
    if let Some(xml) = parts.get("xl/styles.xml") {
        walk(xml, |s| match s {
            Step::Open(e) => {
                let id = |e| attribute(e, "numFmtId").and_then(|n| n.parse::<usize>().ok());
                match e.local_name().as_ref() {
                    "numFmt" => {
                        if let (Some(id), Some(code)) = (id(e), attribute(e, "formatCode")) {
                            codes.insert(id, code);
                        }
                    }
                    "cellXfs" => cells = true,
                    "xf" if cells => looks.push(id(e).unwrap_or(0)),
                    _ => {}
                }
            }
            Step::Close("cellXfs", _) => cells = false,
            _ => {}
        })?;
    }
    let looks: Vec<Shown> = looks
        .into_iter()
        .map(|id| shown(id, codes.get(&id)))
        .collect();
    let mut all = vec![];
    for (name, id) in names {
        let Some(xml) = targets.get(&id).and_then(|t| parts.get(t)) else {
            continue;
        };
        let (mut rows, mut cut): (Vec<Vec<String>>, bool) = (vec![], false);
        let (mut at, mut kind, mut how, mut next) = ((0, 0), String::new(), Shown::Plain, (0, 0));
        walk(xml, |s| match s {
            Step::Open(e) => match e.local_name().as_ref() {
                "row" => {
                    next = (
                        attribute(e, "r")
                            .and_then(|r| r.parse::<usize>().ok())
                            .map_or(next.0 + usize::from(next.1 > 0), |r| r.saturating_sub(1)),
                        0,
                    )
                }
                "c" => {
                    at = attribute(e, "r").and_then(|r| place(&r)).unwrap_or(next);
                    next = (at.0, at.1 + 1);
                    kind = attribute(e, "t").unwrap_or_default();
                    how = attribute(e, "s")
                        .and_then(|s| looks.get(s.parse::<usize>().ok()?).copied())
                        .unwrap_or(Shown::Plain);
                }
                _ => {}
            },
            Step::Close(tag @ ("v" | "t"), text) => {
                let value = match (tag, kind.as_str()) {
                    ("v", "s") => text
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| shared.get(i).cloned())
                        .unwrap_or_default(),
                    ("v", "b") => {
                        if text == "1" {
                            "TRUE".into()
                        } else {
                            "FALSE".into()
                        }
                    }
                    ("v", "str" | "e") | ("t", _) => said(text),
                    _ => cell(text.trim(), how, from_1904),
                };
                if value.is_empty() {
                    return;
                }
                if at.0 >= ROWS || at.1 >= COLUMNS {
                    cut = true;
                    return;
                }
                if rows.len() <= at.0 {
                    rows.resize(at.0 + 1, vec![])
                }
                let row = &mut rows[at.0];
                if row.len() <= at.1 {
                    row.resize(at.1 + 1, String::new())
                }
                row[at.1].push_str(&value);
            }
            _ => {}
        })?;
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        rows.iter_mut().for_each(|r| r.resize(width, String::new()));
        all.push(Sheet { name, rows, cut });
    }
    Some(all)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn packed(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(vec![]));
        for (name, text) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    #[test]
    fn words_change_and_nothing_else() {
        let xml = r#"<?xml version="1.0"?><w:document xmlns:w="w"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/><w:tabs><w:tab/></w:tabs></w:pPr><w:r><w:t>Ba</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">ş &amp; son</w:t></w:r></w:p><w:p/><w:p><w:r><w:t>Ad</w:t><w:tab/><w:t>Soyad</w:t></w:r></w:p></w:body></w:document>"#;
        let file = packed(&[
            ("word/document.xml", xml),
            ("word/media/a.png", "x"),
            (
                "word/header1.xml",
                "<w:hdr><w:p><w:r><w:t>Üst</w:t></w:r></w:p></w:hdr>",
            ),
        ]);
        let lines = read(&file).unwrap();
        assert_eq!(
            lines.iter().map(Line::text).collect::<Vec<_>>(),
            ["Baş & son", "Ad", "Soyad", "Üst"]
        );
        assert!(lines[0].heading && !lines[1].heading);
        let new = write(
            &file,
            &lines,
            &BTreeMap::from([(0, "Baş ve <son>".into()), (1, "Adı ".into())]),
        )
        .unwrap();
        let parts = unpack(&new, |_| true).unwrap();
        assert_eq!(
            parts["word/document.xml"],
            xml.replace("ş &amp; son", "ş ve &lt;son&gt;")
                .replace("<w:t>Ad<", "<w:t xml:space=\"preserve\">Adı <")
        );
        assert_eq!(parts["word/media/a.png"], "x");
        assert_eq!(read(&new).unwrap()[0].text(), "Baş ve <son>");
        assert!(read(b"no").is_none() && read(&packed(&[("a", "b")])).is_none());
    }
    #[test]
    fn a_change_stays_in_its_run() {
        let run = |t: &str| Run {
            tag: 0..0,
            at: 0..0,
            text: t.into(),
        };
        let line = |runs: &[&str]| Line {
            part: String::new(),
            heading: false,
            runs: runs.iter().map(|r| run(r)).collect(),
        };
        assert_eq!(
            line(&["bir ", "iki", " üç"]).spread("bir dört üç"),
            ["bir dört", "", " üç"]
        );
        assert_eq!(
            line(&["bir ", "iki", " üç"]).spread("bir ikiz üç"),
            ["bir ", "ikiz", " üç"]
        );
        assert_eq!(line(&["aa", "a"]).spread("aaaa"), ["aa", "aa"]);
        assert_eq!(line(&["ab", "cd"]).spread(""), ["", ""]);
    }
    #[test]
    fn a_table() {
        let file = packed(&[
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<workbook xmlns:r="r"><sheets><sheet name="Bütçe" sheetId="7" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/sharedStrings.xml",
                "<sst><si><t>Ay</t></si><si><r><t>To</t></r><r><t>plam</t></r><rPh><t>x</t></rPh></si></sst>",
            ),
            (
                "xl/styles.xml",
                r#"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="dd\.mm\.yyyy"/></numFmts><cellStyleXfs><xf numFmtId="9"/></cellStyleXfs><cellXfs><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="9"/></cellXfs></styleSheet>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row><row r="3"><c r="A3" s="1"><v>46388</v></c><c r="B3" s="2"><v>0.25</v></c><c r="C3"><f>A1+1</f><v>0.30000000000000004</v></c><c r="D3" t="inlineStr"><is><t>a &lt; b</t></is></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let all = sheets(&file).unwrap();
        assert_eq!(all[0].name, "Bütçe");
        assert_eq!(
            all[0].rows,
            [
                vec!["Ay", "", "Toplam", ""],
                vec![""; 4],
                vec!["2027-01-01", "25%", "0.3", "a < b"]
            ]
        );
        assert!(!all[0].cut);
    }
}
