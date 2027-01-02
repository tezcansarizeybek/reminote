//! Notes are written as they look: bold letters are bold, and no sign of Markdown is shown. In a browser this is the
//! web client's own editor (web/rich); the window's renderer cannot edit formatted text, so there the lines are kept
//! here (model.rs, edit.rs) and drawn by a text area that knows looks (rust/vendor/blitz-dom/src/rich.rs).
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(not(target_arch = "wasm32"))]
mod edit;
#[cfg(not(target_arch = "wasm32"))]
mod model;
#[cfg(not(target_arch = "wasm32"))]
mod window;

#[cfg(target_arch = "wasm32")]
pub use browser::RichText;
#[cfg(not(target_arch = "wasm32"))]
pub use window::RichText;

use crate::{
    language::{either, t},
    ui::{Icon, Line, icon},
};
use dioxus::prelude::*;

/// What a button does. The names are those of web/rich/rich.js.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Do(&'static str),
    Link(String),
    /// Puts Markdown behind the line that is written in.
    Insert(String),
}
/// Lets what stands around the editor act on it, and see what holds where the caret is.
#[derive(Clone, Copy, PartialEq)]
pub struct Hand {
    acts: Signal<Vec<Act>>,
    on: Signal<Vec<String>>,
    address: Signal<String>,
    /// The space pictures go to that are put into the text
    place: Signal<Option<String>>,
}
pub fn use_hand(place: Signal<Option<String>>) -> Hand {
    Hand {
        place,
        acts: use_signal(Vec::new),
        on: use_signal(Vec::new),
        address: use_signal(String::new),
    }
}
impl Hand {
    #[cfg(target_arch = "wasm32")]
    fn place(self) -> reminote_client::Place {
        self.place.peek().clone().into()
    }
    pub fn act(mut self, act: Act) {
        self.acts.write().push(act);
    }
    /// What was asked for since the last time
    fn take(mut self) -> Vec<Act> {
        if self.acts.read().is_empty() {
            return vec![];
        }
        std::mem::take(&mut *self.acts.write())
    }
    fn say(mut self, on: Vec<String>, address: String) {
        if *self.on.peek() != on {
            self.on.set(on);
        }
        if *self.address.peek() != address {
            self.address.set(address);
        }
    }
}
enum Face {
    Bold(&'static str),
    Italic(&'static str),
    Struck(&'static str),
    Text(&'static str),
    Drawn(&'static str),
}
/// The buttons, in groups: what they do, how they look, and what they are called.
fn groups() -> Vec<Vec<(&'static str, Face, String)>> {
    vec![
        vec![
            ("bold", Face::Bold("B"), t("editor.kalin_ctrl_b")),
            ("italic", Face::Italic("I"), t("editor.italik_ctrl_i")),
            ("strike", Face::Struck("S"), t("editor.ustu_cizili")),
            ("code", Face::Drawn(icon::CODE), either("Kod", "Code")),
        ],
        vec![
            ("h1", Face::Bold("H1"), t("editor.baslik")),
            ("h2", Face::Bold("H2"), t("editor.alt_baslik")),
        ],
        vec![
            ("bullet", Face::Text("•"), t("editor.madde_listesi")),
            ("number", Face::Text("1."), t("editor.numarali_liste_1")),
            ("check", Face::Drawn(icon::TODO), t("editor.onay_listesi")),
            ("quote", Face::Text("❝"), t("editor.alinti")),
        ],
        vec![
            ("table", Face::Drawn(icon::GRID), t("editor.tablo_ekle")),
            (
                "rule",
                Face::Text("—"),
                either("Ayırıcı çizgi", "Dividing line"),
            ),
        ],
    ]
}
fn table_tools() -> Vec<(&'static str, &'static str, String)> {
    vec![
        ("row+", "+⇣", t("editor.alta_satir_ekle")),
        ("column+", "+⇢", t("editor.saga_sutun_ekle")),
        ("row-", "−⇣", t("editor.satiri_sil")),
        ("column-", "−⇢", t("editor.sutunu_sil")),
        ("table-", "✕", t("editor.tabloyu_sil")),
    ]
}
#[component]
pub fn Bar(hand: Hand, children: Element) -> Element {
    let mut asking = use_signal(|| false);
    let mut address = use_signal(String::new);
    let on = (hand.on)();
    let is = |what: &str| on.iter().any(|o| o == what);
    let class = |on: bool| if on { "tb on" } else { "tb" };
    let mut link = move || {
        let to = address.peek().trim().to_owned();
        let to = if to.is_empty() || to.contains(':') {
            to
        } else {
            format!("https://{to}")
        };
        hand.act(Act::Link(to));
        asking.set(false);
    };
    rsx! {
        div { class: "rich-toolbar", role: "toolbar", aria_label: either("Biçimlendirme", "Formatting"),
            for (i, group) in groups().into_iter().enumerate() {
                if i > 0 { span { class: "tb-sep" } }
                for (what, face, name) in group {
                    button { key: "{what}", class: class(is(what)), r#type: "button", title: "{name}", aria_label: "{name}", aria_pressed: is(what),
                        // The text keeps the caret.
                        onmousedown: move |e| e.prevent_default(), onclick: move |_| hand.act(Act::Do(what)),
                        match face {
                            Face::Bold(s) => rsx! { b { "{s}" } },
                            Face::Italic(s) => rsx! { i { "{s}" } },
                            Face::Struck(s) => rsx! { s { "{s}" } },
                            Face::Text(s) => rsx! { "{s}" },
                            Face::Drawn(d) => rsx! { Icon { d } },
                        }
                    }
                }
            }
            button { class: class(is("link")), r#type: "button", title: either("Bağlantı", "Link"), aria_label: either("Bağlantı", "Link"), onmousedown: move |e| e.prevent_default(),
                onclick: move |_| { address.set(hand.address.peek().clone()); asking.toggle() }, Icon { d: icon::LINK } }
            if is("table") {
                span { class: "tb-sep" }
                for (what, sign, name) in table_tools() {
                    button { key: "{what}", class: "tb", r#type: "button", title: "{name}", aria_label: "{name}", onmousedown: move |e| e.prevent_default(), onclick: move |_| hand.act(Act::Do(what)), "{sign}" }
                }
            }
            span { class: "tb-sep" }
            button { class: "tb", r#type: "button", title: either("Geri al (Ctrl+Z)", "Undo (Ctrl+Z)"), aria_label: either("Geri al", "Undo"), onmousedown: move |e| e.prevent_default(), onclick: move |_| hand.act(Act::Do("undo")), Icon { d: icon::UNDO } }
            button { class: "tb", r#type: "button", title: either("Yinele (Ctrl+Y)", "Redo (Ctrl+Y)"), aria_label: either("Yinele", "Redo"), onmousedown: move |e| e.prevent_default(), onclick: move |_| hand.act(Act::Do("redo")), Icon { d: icon::REDO } }
            {children}
        }
        if asking() {
            div { class: "rich-link",
                Line { value: address(), hint: "https://…", first: true, oninput: move |v| address.set(v), onenter: move |_| link() }
                button { class: "btn small primary", r#type: "button", onclick: move |_| link(), {t("ui.tamam")} }
                if is("link") { button { class: "btn small", r#type: "button", onclick: move |_| { address.set(String::new()); link() }, {either("Kaldır", "Remove")} } }
            }
        }
    }
}
