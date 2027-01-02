//! The editor of a browser, and of the phone's shell: web/src/rich.ts, the web client's own one.
use super::{Act, Hand};
use crate::{language::t, pictures, session::Account};
use dioxus::prelude::*;
use js_sys::{Array, Promise, Uint8Array};
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
use wasm_bindgen_futures::{JsFuture, future_to_promise};

#[wasm_bindgen(module = "/web/rich-host.js")]
extern "C" {
    #[wasm_bindgen(js_name = mountRich)]
    #[allow(clippy::too_many_arguments)]
    fn mount_rich(
        element: &web_sys::Element,
        markdown: &str,
        hint: &str,
        label: &str,
        changed: &Closure<dyn FnMut(String)>,
        state: &Closure<dyn FnMut(String, String)>,
        picture: &Closure<dyn FnMut(String) -> Promise>,
        keep: &Closure<dyn FnMut(String, Uint8Array) -> Promise>,
    ) -> Promise;
    type Editor;
    #[wasm_bindgen(method)]
    fn text(this: &Editor) -> String;
    #[wasm_bindgen(method)]
    fn run(this: &Editor, what: &str);
    #[wasm_bindgen(method)]
    fn link(this: &Editor, address: &str);
    #[wasm_bindgen(method)]
    fn insert(this: &Editor, markdown: &str);
    #[wasm_bindgen(method)]
    fn readonly(this: &Editor, on: bool);
    #[wasm_bindgen(method)]
    fn focus(this: &Editor);
    #[wasm_bindgen(method)]
    fn set(this: &Editor, markdown: &str);
    #[wasm_bindgen(method)]
    fn destroy(this: &Editor);
}
/// The editor with what it calls back, which has to live as long.
struct Open {
    editor: Editor,
    _changed: Closure<dyn FnMut(String)>,
    _state: Closure<dyn FnMut(String, String)>,
    _picture: Closure<dyn FnMut(String) -> Promise>,
    _keep: Closure<dyn FnMut(String, Uint8Array) -> Promise>,
}
impl Drop for Open {
    fn drop(&mut self) {
        self.editor.destroy();
    }
}
#[component]
pub fn RichText(
    text: Signal<String>,
    label: String,
    hand: Hand,
    #[props(default)] first: bool,
    #[props(default)] oninput: EventHandler<()>,
    #[props(default)] readonly: bool,
) -> Element {
    let account = use_context::<Account>();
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
        let acts = hand.take();
        if let Some(open) = open.peek().as_ref() {
            for act in acts {
                match act {
                    Act::Do(what) => open.editor.run(what),
                    Act::Link(address) => open.editor.link(&address),
                    Act::Insert(text) => open.editor.insert(&text),
                }
            }
        }
    });
    // Names its place on the page: another note may be open in the background.
    let id = use_signal(|| format!("rich-{}", reminote_client::new_id().unwrap_or_default()));
    let begin = move |_: MountedEvent| {
        let label = label.clone();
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
            let state = {
                let within = within.clone();
                Closure::new(move |on: String, address: String| {
                    within(&mut || {
                        hand.say(
                            on.split_whitespace().map(str::to_owned).collect(),
                            address.clone(),
                        )
                    })
                })
            };
            let picture = Closure::new(move |id: String| {
                let client = account.client();
                future_to_promise(async move {
                    let found = pictures::shown(&client, &id).await;
                    Ok(found.map_or(JsValue::NULL, |(address, mime)| {
                        Array::of2(&address.into(), &mime.into()).into()
                    }))
                })
            });
            let keep = Closure::new(move |name: String, bytes: Uint8Array| {
                let client = account.client();
                future_to_promise(async move {
                    match pictures::keep(&client, &name, &bytes.to_vec(), &hand.place()).await {
                        Ok(line) => Ok(line.map_or(JsValue::NULL, Into::into)),
                        Err(e) => {
                            account.say(pictures::upload_failed(&e));
                            Ok(JsValue::NULL)
                        }
                    }
                })
            });
            let hint = t("editor.yazmaya_baslayin_madde_onay_kutusu_baslik");
            let start = text.peek().clone();
            let made = mount_rich(
                &element, &start, &hint, &label, &changed, &state, &picture, &keep,
            );
            match JsFuture::from(made).await {
                Ok(editor) => {
                    let editor: Editor = editor.unchecked_into();
                    editor.readonly(readonly);
                    if first {
                        editor.focus();
                    }
                    open.set(Some(Rc::new(Open {
                        editor,
                        _changed: changed,
                        _state: state,
                        _picture: picture,
                        _keep: keep,
                    })));
                }
                Err(e) => {
                    web_sys::console::error_1(&e);
                    failed.set(true);
                }
            }
        }
    };
    use_drop(move || open.set(None));
    rsx! {
        if failed() { p { class: "error", role: "alert", {t("notes.not_duzenleyicisi_acilamadi_sayfayi_yenileyip_tekrar")} } }
        div { id: "{id}", class: "rich-surface", onmounted: begin }
    }
}
