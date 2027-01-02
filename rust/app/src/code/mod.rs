//! The editor of files that are no documents: in a browser the web client's own (web/src/code-editor.ts, CodeMirror),
//! in the window a text area whose text is coloured while one writes.
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(not(target_arch = "wasm32"))]
mod paint;
#[cfg(not(target_arch = "wasm32"))]
mod window;
use crate::{
    language::{either, t},
    ui::{Icon, icon},
};
#[cfg(target_arch = "wasm32")]
pub use browser::Code;
use dioxus::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
pub use window::Code;

/// Where the caret is, what the language is called, and how many errors and warnings there are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub line: usize,
    pub column: usize,
    pub language: String,
    pub errors: usize,
    pub warnings: usize,
}
/// What the buttons and the editor tell each other.
#[derive(Clone, Copy, PartialEq)]
pub struct Pen {
    acts: Signal<Vec<&'static str>>,
    state: Signal<State>,
}
pub fn use_pen() -> Pen {
    Pen {
        acts: use_signal(Vec::new),
        state: use_signal(State::default),
    }
}
impl Pen {
    fn act(mut self, what: &'static str) {
        self.acts.write().push(what);
    }
    /// What was asked for since the last time
    fn take(mut self) -> Vec<&'static str> {
        if self.acts.read().is_empty() {
            return vec![];
        }
        self.acts.take()
    }
    fn say(mut self, state: State) {
        if *self.state.peek() != state {
            self.state.set(state);
        }
    }
}
#[component]
pub fn CodeBar(pen: Pen, #[props(default)] readonly: bool) -> Element {
    let button = |what: &'static str, d: &'static str, title: String| {
        rsx! { button { class: "tb", r#type: "button", title: "{title}", aria_label: "{title}", onmousedown: move |e| e.prevent_default(), onclick: move |_| pen.act(what), Icon { d } } }
    };
    let state = (pen.state)();
    rsx! {
        div { class: "rich-toolbar code-bar", role: "toolbar",
            if !readonly {
                {button("undo", icon::UNDO, either("Geri al (Ctrl+Z)", "Undo (Ctrl+Z)"))}
                {button("redo", icon::REDO, either("Yinele (Ctrl+Y)", "Redo (Ctrl+Y)"))}
                {button("indent", icon::FORWARD, either("Girintiyi artır (Tab)", "Indent (Tab)"))}
                {button("outdent", icon::BACK, either("Girintiyi azalt (Shift+Tab)", "Outdent (Shift+Tab)"))}
            }
            {button("find", icon::SEARCH, either("Bul ve değiştir (Ctrl+F)", "Find and replace (Ctrl+F)"))}
            if state.language == "JSON" && !readonly { button { class: "tb", r#type: "button", onclick: move |_| pen.act("format"), {either("Biçimlendir", "Format")} } }
            span { class: "spacer" }
            if state.errors + state.warnings > 0 { button { class: if state.errors > 0 { "tb bad" } else { "tb" }, r#type: "button", onclick: move |_| pen.act("problems"), {t("files.sorunlar")} " {state.errors + state.warnings}" } }
            span { class: "muted", "{state.language} · {state.line}:{state.column}" }
        }
    }
}
