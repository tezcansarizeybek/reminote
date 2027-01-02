//! Not in the original: where the caret stands in the text input used last, and what Enter writes in it. Scripts have
//! `selectionStart` and `execCommand` for this; the handlers of an app in Rust run on the window's own thread, before
//! the default action of their event, and use these.
use crate::node::{ElementData, TextBrush, TextInputData};
use parley::{FontContext, LayoutContext};
use std::cell::RefCell;

#[derive(Default)]
struct State {
    /// The id of the input, and what is selected in it, in characters
    seen: Option<(String, usize, usize)>,
    /// To select once the input with this id has this text
    wanted: Option<(String, String, usize, usize)>,
    /// How many characters before the caret go, and what comes in their place
    instead: Option<(usize, String)>,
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
/// To be called while Enter is handled: it writes this in place of so many characters before the caret, instead of a
/// new line.
pub fn enter_writes(back: usize, text: &str) {
    STATE.with_borrow_mut(|s| s.instead = Some((back, text.into())));
}
pub(crate) fn take_instead() -> Option<(usize, String)> {
    STATE.with_borrow_mut(|s| s.instead.take())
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
