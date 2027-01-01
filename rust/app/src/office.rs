//! What Word and PowerPoint files say, and changing it. Only the text inside the runs
//! is replaced, so everything else in the file stays as it was (web/src/file-office-model.ts).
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
pub(crate) type Parts = BTreeMap<String, String>;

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
pub(crate) fn unpack(bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Option<Parts> {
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
pub(crate) fn attribute(tag: &BytesStart, name: &str) -> Option<String> {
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
    let mut parts = unpack(bytes, |n| edits.contains_key(n))?;
    for (name, xml) in &mut parts {
        let (word, mut edits) = (name.starts_with("word/"), edits.remove(name.as_str())?);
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
            xml.replace_range(at, &new);
        }
    }
    repack(
        bytes,
        parts.into_iter().map(|(n, x)| (n, Some(x))).collect(),
    )
}
/// The same archive with some parts replaced, or left out when they are None. The others are not even unpacked.
pub(crate) fn repack(bytes: &[u8], mut new: BTreeMap<String, Option<String>>) -> Option<Vec<u8>> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut out = ZipWriter::new(Cursor::new(vec![]));
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i).ok()?;
        let name = file.name().to_owned();
        match new.remove(&name) {
            None => out.raw_copy_file(file).ok()?,
            Some(None) => {}
            Some(Some(xml)) => {
                out.start_file(name, SimpleFileOptions::default()).ok()?;
                out.write_all(xml.as_bytes()).ok()?;
            }
        }
    }
    Some(out.finish().ok()?.into_inner())
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn packed(files: &[(&str, &str)]) -> Vec<u8> {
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
}
