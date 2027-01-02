//! CodeMirror with the languages, checks and suggestions of the web client, fetched when the first file is opened.
use super::{Pen, State};
use crate::language;
use dioxus::prelude::*;
use js_sys::Promise;
use std::rc::Rc;
use wasm_bindgen::{JsCast, closure::Closure, prelude::wasm_bindgen};
use wasm_bindgen_futures::JsFuture;

type Told = Closure<dyn FnMut(String, usize, usize, usize, usize)>;
#[wasm_bindgen(module = "/web/code-host.js")]
extern "C" {
    #[wasm_bindgen(js_name = mountCode)]
    fn mount_code(
        element: &web_sys::Element,
        name: &str,
        text: &str,
        language: &str,
        readonly: bool,
        changed: &Closure<dyn FnMut(String)>,
        state: &Told,
    ) -> Promise;
    type Editor;
    #[wasm_bindgen(method)]
    fn run(this: &Editor, what: &str);
    #[wasm_bindgen(method)]
    fn set(this: &Editor, text: &str);
    #[wasm_bindgen(method)]
    fn destroy(this: &Editor);
}
/// The editor with what it calls back, which has to live as long.
struct Open {
    editor: Editor,
    _changed: Closure<dyn FnMut(String)>,
    _state: Told,
}
impl Drop for Open {
    fn drop(&mut self) {
        self.editor.destroy();
    }
}
#[component]
pub fn Code(
    name: String,
    text: Signal<String>,
    pen: Pen,
    oninput: EventHandler<()>,
    #[props(default)] readonly: bool,
) -> Element {
    let mut open = use_signal(|| None::<Rc<Open>>);
    let mut failed = use_signal(|| false);
    // What was written from here; anything else came from elsewhere.
    let mut mine = use_signal(|| text.peek().clone());
    use_effect(move || {
        let now = text();
        if let Some(open) = open()
            && now != *mine.peek()
        {
            mine.set(now.clone());
            open.editor.set(&now);
        }
    });
    use_effect(move || {
        let acts = pen.take();
        if let Some(open) = open.peek().as_ref() {
            acts.into_iter().for_each(|what| open.editor.run(what));
        }
    });
    let id = use_signal(|| format!("code-{}", reminote_client::new_id().unwrap_or_default()));
    let begin = move |_: MountedEvent| {
        let name = name.clone();
        async move {
            let page = web_sys::window().and_then(|w| w.document());
            let Some(element) = page.and_then(|p| p.get_element_by_id(&id.peek())) else {
                return;
            };
            let runtime = dioxus::core::Runtime::current();
            let scope = dioxus::core::current_scope_id();
            let within = move |f: &mut dyn FnMut()| runtime.clone().in_scope(scope, || f());
            let changed = {
                let within = within.clone();
                Closure::new(move |now: String| {
                    within(&mut || {
                        mine.set(now.clone());
                        text.set(now.clone());
                        oninput(());
                    })
                })
            };
            let state = Closure::new(move |language: String, line, column, errors, warnings| {
                within(&mut || {
                    pen.say(State {
                        line,
                        column,
                        language: language.clone(),
                        errors,
                        warnings,
                    })
                })
            });
            let start = text.peek().clone();
            let speaks = language::current();
            let made = mount_code(&element, &name, &start, speaks, readonly, &changed, &state);
            match JsFuture::from(made).await {
                Ok(editor) => open.set(Some(Rc::new(Open {
                    editor: editor.unchecked_into(),
                    _changed: changed,
                    _state: state,
                }))),
                Err(e) => {
                    web_sys::console::error_1(&e);
                    failed.set(true);
                }
            }
        }
    };
    use_drop(move || open.set(None));
    rsx! {
        div { id: "{id}", class: "code-surface", onmounted: begin }
        // Without the editor the file can still be changed.
        if failed() { textarea { class: "note-text code", rows: "20", spellcheck: "false", readonly, value: "{text}", oninput: move |e| { text.set(e.value()); oninput(()) } } }
    }
}
