//! Not in the original: a textarea whose text has looks. `data-rich` says which, so that an app can show bold letters,
//! headings and lists while they are written. Its parts are separated by ";":
//!
//! `b,0,4` bold, `i` italic, `m` of one width, `z1.5,0,4` so many times the size, and `k2,0,4` in the colour and with
//! the lines of the second of the elements around it with the class "ink", all from one character to another;
//! `p,0,2,0.6` a paragraph that starts at 0, whose sign ends at 2, with so much room before it. Anything else is passed
//! over. Such a textarea is as high as its text.
use crate::{BaseDocument, NodeId, node::TextBrush};
use parley::{FontFamily, FontStyle, FontWeight, GenericFamily, LineHeight, RichParagraph, StyleProperty};

pub(crate) fn apply(doc: &mut BaseDocument, id: NodeId, font_size: f32) {
    let node = &doc.nodes[id];
    let Some(said) = node
        .element_data()
        .and_then(|e| e.attr(markup5ever::LocalName::from("data-rich")))
        .map(str::to_owned)
    else {
        return;
    };
    let is_ink = |id: &NodeId| {
        doc.nodes[*id]
            .element_data()
            .and_then(|e| e.attr(markup5ever::local_name!("class")))
            .is_some_and(|c| c.split_whitespace().any(|c| c == "ink"))
    };
    // Those beside the closest thing around it that has any
    let around = std::iter::successors(node.parent, |id| doc.nodes[*id].parent);
    let inks = around
        .map(|p| -> Vec<NodeId> {
            let children = doc.nodes[p].children.iter().copied();
            children.filter(is_ink).collect()
        })
        .find(|inks| !inks.is_empty())
        .unwrap_or_default();
    let scale = doc.viewport.scale_f64() as f32;
    let Some(input) = doc.nodes[id]
        .element_data_mut()
        .and_then(|e| e.text_input_data_mut())
    else {
        return;
    };
    // Where each character starts, in bytes
    let text = input.editor.raw_text();
    let mut at: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    at.push(text.len());
    let byte = |n: &str| n.parse::<usize>().ok().and_then(|n| at.get(n).copied());
    let (mut spans, mut paragraphs) = (vec![], vec![]);
    for part in said.split(';') {
        let mut fields = part.split(',');
        let (Some(what), Some(from), Some(to)) = (
            fields.next(),
            fields.next().and_then(byte),
            fields.next().and_then(byte),
        ) else {
            continue;
        };
        if what == "p" {
            let gap = fields.next().and_then(|g| g.parse::<f32>().ok());
            paragraphs.push(RichParagraph {
                start: from,
                sign_end: to,
                gap: gap.unwrap_or(0.0) * font_size * scale,
            });
            continue;
        }
        let number = |s: &str| s.parse::<f32>().ok();
        match what {
            "b" => spans.push((from..to, StyleProperty::FontWeight(FontWeight::BOLD))),
            "i" => spans.push((from..to, StyleProperty::FontStyle(FontStyle::Italic))),
            "m" => spans.push((
                from..to,
                StyleProperty::FontFamily(FontFamily::from(GenericFamily::Monospace)),
            )),
            _ if what.starts_with('z') => {
                if let Some(times) = number(&what[1..]) {
                    spans.push((from..to, StyleProperty::FontSize(font_size * times)));
                    spans.push((
                        from..to,
                        StyleProperty::LineHeight(LineHeight::FontSizeRelative(1.35)),
                    ));
                }
            }
            _ if what.starts_with('k') => {
                let ink = what[1..].parse::<usize>().ok().and_then(|n| inks.get(n));
                if let Some(ink) = ink {
                    spans.push((from..to, StyleProperty::Brush(TextBrush::from_id(*ink))));
                }
            }
            _ => {}
        }
    }
    input.editor.set_rich(spans, paragraphs);
}
