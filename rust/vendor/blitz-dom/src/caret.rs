//! Not in the original: where the caret stands in the text input used last, and what a key writes in it. Scripts have
//! `selectionStart` and `execCommand` for this; the handlers of an app in Rust run on the window's own thread, before
//! the default action of their event, and use these.
use crate::BaseDocument;
use crate::node::{ElementData, TextBrush, TextInputData};
use parley::{FontContext, LayoutContext};
use std::cell::RefCell;

#[derive(Default)]
struct State {
    /// The id of the input, and what is selected in it, in characters
    seen: Option<(String, usize, usize)>,
    /// To select once the input with this id has this text
    wanted: Option<(String, String, usize, usize)>,
    /// What the text becomes instead of what the key would do, and what is selected then
    instead: Option<(String, usize, usize)>,
    pressed: Option<(String, usize)>,
    /// The caret of the input with this id has to be seen
    shown: Option<String>,
    /// The last press was prevented: the focus stays where it is, as in a browser.
    held: bool,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// What is selected in the text input with this id, in characters; None when another one was used since.
pub fn selected(id: &str) -> Option<(usize, usize)> {
    STATE.with_borrow(|s| {
        s.seen
            .as_ref()
            .filter(|seen| seen.0 == id)
            .map(|seen| (seen.1, seen.2))
    })
}
/// Selects these characters once the text input with this id has this text.
pub fn select(id: &str, text: &str, from: usize, to: usize) {
    STATE.with_borrow_mut(|s| {
        s.seen = Some((id.into(), from, to));
        s.wanted = Some((id.into(), text.into(), from, to));
    });
}
/// Scrolls what is around the text input with this id until its caret is seen.
pub fn show(id: &str) {
    STATE.with_borrow_mut(|s| s.shown = Some(id.into()));
}
/// Does so, once everything has its place. A selection that came without a new text is made here too.
pub(crate) fn reveal(doc: &mut BaseDocument) {
    let Some(id) = STATE.with_borrow_mut(|s| s.shown.take()) else {
        return;
    };
    let Some(node) = doc.get_element_by_id(&id) else {
        return;
    };
    let caret = {
        let mut fonts = doc.font_ctx.lock().unwrap();
        let input = doc.nodes[node]
            .element_data_mut()
            .and_then(|e| e.text_input_data_mut());
        let Some(input) = input else {
            return;
        };
        settle(Some(&id), input, &mut fonts, &mut doc.layout_ctx);
        let scale = input.editor.try_layout().map_or(1., |l| l.scale());
        let Some(caret) = input.editor.cursor_geometry(1.5) else {
            return;
        };
        (caret.y0 / f64::from(scale), caret.y1 / f64::from(scale))
    };
    let mut around = doc.nodes[node].parent;
    while let Some(id) = around.filter(|id| !doc.nodes[*id].is_scroll_container()) {
        around = doc.nodes[id].parent;
    }
    let Some(around) = around else {
        return;
    };
    let top = |id| {
        let node = &doc.nodes[id];
        f64::from(node.absolute_position(0., 0.).y) + node.scroll_offset().y
    };
    // Some room above and below, as the line before and the one after help to read it.
    let (from, height) = (top(node) - top(around), doc.nodes[around].final_layout().size.height);
    let room = (f64::from(height) / 4.).min(48.);
    let (above, below) = (from + caret.0 - room, from + caret.1 + room - f64::from(height));
    // Only this one: what it cannot take must not move the page.
    let by = if above < 0. { above } else { below.max(0.) };
    if by != 0. {
        doc.scroll_by(around, 0., by, crate::scrolling::ScrollBehavior::Instant);
    }
}
/// To be called while a key is handled: it makes the text this, with these characters selected, and nothing else.
/// Letters typed meanwhile go into the new text, which a text set later would undo.
pub fn key_writes(text: &str, from: usize, to: usize) {
    STATE.with_borrow_mut(|s| s.instead = Some((text.into(), from, to)));
}
pub(crate) fn has_instead() -> bool {
    STATE.with_borrow(|s| s.instead.is_some())
}
pub(crate) fn take_instead() -> Option<(String, usize, usize)> {
    STATE.with_borrow_mut(|s| s.instead.take())
}
/// Which character of this input was pressed last.
pub fn pressed(id: &str) -> Option<usize> {
    STATE.with_borrow(|s| s.pressed.as_ref().filter(|p| p.0 == id).map(|p| p.1))
}
pub(crate) fn press() {
    STATE.with_borrow_mut(|s| s.pressed = s.seen.as_ref().map(|s| (s.0.clone(), s.1)));
}
pub(crate) fn hold(held: bool) {
    STATE.with_borrow_mut(|s| s.held = held);
}
pub(crate) fn is_held() -> bool {
    STATE.with_borrow(|s| s.held)
}
/// The place of a character in bytes.
pub(crate) fn byte(text: &str, character: usize) -> usize {
    text.char_indices()
        .nth(character)
        .map_or(text.len(), |(i, _)| i)
}
/// To be called whenever the text or the selection of an input changed.
pub(crate) fn note(element: &ElementData) {
    let (Some(id), Some(input)) = (&element.id, element.text_input_data()) else {
        return;
    };
    let range = input.editor.raw_selection().text_range();
    let characters = |end: usize| {
        let text = input.editor.raw_text();
        text.get(..end)
            .map_or_else(|| text.chars().count(), |t| t.chars().count())
    };
    let seen = (id.to_string(), characters(range.start), characters(range.end));
    STATE.with_borrow_mut(|s| s.seen = Some(seen));
}
/// Selects what was wanted for this input.
pub(crate) fn settle(
    id: Option<&str>,
    input: &mut TextInputData,
    font_ctx: &mut FontContext,
    layout_ctx: &mut LayoutContext<TextBrush>,
) {
    let wanted = STATE.with_borrow_mut(|s| {
        s.wanted
            .take_if(|w| Some(w.0.as_str()) == id && input.editor.raw_text() == w.1)
    });
    if let Some((_, text, from, to)) = wanted {
        input
            .editor
            .driver(font_ctx, layout_ctx)
            .select_byte_range(byte(&text, from), byte(&text, to));
    }
}
/// The caret stands behind the sign of a list item, never in it. `back`: it was on its way to the line before.
pub(crate) fn leave_sign(
    input: &mut TextInputData,
    back: bool,
    font_ctx: &mut FontContext,
    layout_ctx: &mut LayoutContext<TextBrush>,
) {
    let selection = input.editor.raw_selection();
    if !selection.is_collapsed() {
        return;
    }
    let at = selection.text_range().start;
    let inside = input
        .editor
        .rich_paragraphs()
        .iter()
        .find(|p| p.start <= at && at < p.sign_end)
        .map(|p| (p.start, p.sign_end));
    if let Some((start, end)) = inside {
        let to = if back && start > 0 { start - 1 } else { end };
        input
            .editor
            .driver(font_ctx, layout_ctx)
            .select_byte_range(to, to);
    }
}
