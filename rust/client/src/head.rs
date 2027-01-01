//! The parts of a note that lists show, sealed on their own so that the web client need not fetch every text.
//! As in web/src/note-head.ts.
use crate::{Doc, Result, merge::attachment_ids, text};
use reminote_vault::Cipher;
use serde_json::{Value, json};

const PREVIEW: usize = 4096;
const MOST: usize = 65_536;
const FIELDS: [&str; 17] = [
    "title",
    "kind",
    "is_done",
    "is_pinned",
    "due_at",
    "tags",
    "has_audio",
    "created_at",
    "updated_at",
    "folder",
    "position",
    "color",
    "repeat",
    "remind",
    "source",
    "all_day",
    "occasion",
];
fn first_line(content: &str) -> &str {
    text::start(content, 2000)
        .split('\n')
        .map(text::trim)
        .find(|l| !l.is_empty() && *l != "&nbsp;")
        .unwrap_or("")
}
pub fn of(note: &Doc) -> Doc {
    let mut head: Doc = FIELDS
        .iter()
        .filter_map(|f| Some(((*f).to_owned(), note.get(*f)?.clone())))
        .collect();
    let words = |key: &str| note.get(key).and_then(Value::as_str).unwrap_or_default();
    let (title, content) = (words("title"), words("content"));
    let long = text::length(content);
    let line = if text::trim(title).is_empty() {
        text::start(first_line(content), 160)
    } else {
        ""
    };
    head.extend(
        [
            ("attachments", json!(attachment_ids(content))),
            ("_hasBody", json!(long > 0)),
            ("_hasPreview", json!(long > PREVIEW)),
            ("_lines", json!(long.div_ceil(48).min(12))),
            ("_firstLine", json!(line)),
        ]
        .map(|(k, v)| (k.to_owned(), v)),
    );
    head
}
/// The sealed head and, for a long note, its beginning. `nonce` is the one of the note's sealed text.
pub fn seal(
    note: &Doc,
    cipher: &Cipher,
    path: &str,
    nonce: &str,
) -> Result<(Option<Value>, Option<Value>)> {
    let head = json!(cipher.seal(
        &json!({"document": of(note)}),
        &format!("{path}/head/{nonce}")
    )?);
    if head.to_string().len() > MOST {
        return Ok((None, None));
    }
    let content = note
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let preview = if text::length(content) > PREVIEW {
        Some(json!(cipher.seal(
            &text::start(content, PREVIEW),
            &format!("{path}/preview/{nonce}")
        )?))
    } else {
        None
    };
    Ok((Some(head), preview))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_note_in_short() {
        let content = format!("&nbsp;\n\n  Gerçek başlık\n{}", "ü".repeat(5000));
        let note = json!({"title": " ", "content": content, "transcript": "x", "due_at": null});
        let head = Value::Object(of(note.as_object().unwrap()));
        assert_eq!(
            head,
            json!({"title": " ", "due_at": null, "attachments": [], "_hasBody": true, "_hasPreview": true, "_lines": 12, "_firstLine": "Gerçek başlık"})
        );
        assert_eq!(text::start("a📌", 2), "a");
    }
}
