//! The shelf: the last ten copied texts and pictures, in memory only (web/src/shelf.ts). It follows the clipboard
//! only after the user switched it on.
use crate::{
    home::Screen,
    language::{self, either, t},
    plan::editor::Open,
    platform::{self, Copied, Copies},
    session::Account,
    ui::{Icon, icon},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use chrono::{DateTime, Local};
use dioxus::prelude::*;
use std::{collections::VecDeque, rc::Rc, time::Duration};

const MOST: usize = 10;
#[derive(Clone, PartialEq)]
struct Item {
    id: u64,
    at: DateTime<Local>,
    what: Rc<Copied>,
}
static ITEMS: GlobalSignal<VecDeque<Item>> = Signal::global(VecDeque::new);
static ON: GlobalSignal<bool> = Signal::global(|| platform::kept("shelf").is_some());

fn add(items: &mut VecDeque<Item>, what: Copied) {
    let id = items.iter().map(|i| i.id).max().unwrap_or(0) + 1;
    // The same thing again only moves to the front.
    items.retain(|i| *i.what != what);
    items.push_front(Item {
        id,
        at: Local::now(),
        what: Rc::new(what),
    });
    items.truncate(MOST);
}
/// Follows the clipboard while the shelf is on, whatever the window shows.
#[component]
pub fn Follow() -> Element {
    use_future(move || async move {
        let mut copies = None;
        loop {
            platform::sleep(Duration::from_millis(400)).await;
            if !*ON.peek() {
                copies = None;
                continue;
            }
            if copies.is_none() {
                copies = Copies::new();
            }
            if let Some(what) = copies.as_mut().and_then(Copies::next) {
                add(&mut ITEMS.write(), what);
            }
        }
    });
    rsx! {}
}
/// Signing out leaves nothing of what was copied for whoever comes next.
pub fn forget() {
    ITEMS.write().clear();
}
fn turn(on: bool) {
    *ON.write() = on;
    if on {
        platform::keep("shelf", "1");
    } else {
        platform::forget("shelf");
    }
}
#[component]
pub fn Shelf() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut status = use_signal(String::new);
    let mut note = move |text: String| {
        screen.editor.set(Some(Open::NewNote {
            title: String::new(),
            content: text,
            folder: String::new(),
            tags: vec![],
        }));
    };
    if !ON() {
        return rsx! {
            p { class: "muted", {either("Askı açıkken kopyaladığın metinler ve görseller burada durur: en çok 10 öğe, yalnızca bellekte. Reminote kapanınca silinir. Parola yöneticilerinin işaretlediği kopyalar alınmaz, ama elle kopyaladığın parolalar alınır.", "While the shelf is on, texts and pictures you copy stay here: up to 10, in memory only, gone when Reminote quits. Copies marked by password managers are left out, passwords you copy by hand are not.")} }
            button { class: "btn primary", onclick: move |_| turn(true), {either("Askı’yı aç", "Turn the shelf on")} }
        };
    }
    rsx! {
        div { class: "row",
            if !ITEMS().is_empty() { button { class: "btn", onclick: move |_| forget(), {either("Temizle", "Clear")} } }
            button { class: "btn", onclick: move |_| turn(false), {either("İzlemeyi durdur", "Stop following")} }
            if !status().is_empty() { span { class: "hint", role: "status", "{status}" } }
        }
        if ITEMS().is_empty() { p { class: "muted", {either("Bir metin ya da görsel kopyala, burada görünür.", "Copy a text or a picture and it shows up here.")} } }
        div { class: "shelf-items",
            for item in ITEMS() {
                article { key: "{item.id}", class: "shelf-item",
                    button { class: "link", r#type: "button", title: either("Kopyala", "Copy"), onclick: { let what = item.what.clone(); move |_| if platform::copy_again(&what) { account.say(t("notes.panoya_kopyalandi")) } },
                        match &*item.what {
                            Copied::Text(text) => rsx! { pre { {text.trim().chars().take(600).collect::<String>()} } },
                            Copied::Picture(png) => rsx! { img { src: format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png)), alt: either("Görsel", "Picture") } },
                        }
                    }
                    div { class: "row", small { class: "muted grow", {language::time(item.at.time())} }
                        match &*item.what {
                            Copied::Text(text) => rsx! { button { class: "icon-btn", title: either("Not yap", "Make a note"), aria_label: either("Not yap", "Make a note"), onclick: { let text = text.clone(); move |_| note(text.clone()) }, Icon { d: icon::NOTE } } },
                            Copied::Picture(png) => rsx! {
                                button { class: "icon-btn", title: either("Metni oku", "Read text"), aria_label: either("Metni oku", "Read text"), onclick: { let png = png.clone(); move |_| { let png = png.clone(); async move {
                                    match crate::senses::document("a.png", png, status).await {
                                        Ok(text) => note(text),
                                        Err(e) => status.set(e),
                                    }
                                } } }, Icon { d: icon::SCAN_TEXT } }
                                button { class: "icon-btn", title: t("files.indir"), aria_label: t("files.indir"), onclick: { let (png, at) = (png.clone(), item.at); move |_| { let png = png.clone(); async move {
                                    let name = format!("{} {}.png", either("Askı", "Shelf"), at.format("%Y-%m-%d %H.%M.%S"));
                                    if let Ok(true) = platform::offer(&name, "image/png", png).await { account.say(t("trash.dosya_kaydedildi")) }
                                } } }, Icon { d: icon::DOWNLOAD } }
                            },
                        }
                        button { class: "icon-btn", title: t("notes.sil"), aria_label: t("notes.sil"), onclick: move |_| ITEMS.write().retain(|i| i.id != item.id), Icon { d: icon::TRASH } }
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_last_ten() {
        let mut items = VecDeque::new();
        for i in 0..12 {
            add(&mut items, Copied::Text(i.to_string()));
        }
        assert_eq!(items.len(), 10);
        add(&mut items, Copied::Text("5".into()));
        assert_eq!(items.len(), 10);
        assert!(*items[0].what == Copied::Text("5".into()) && items[0].id == 13);
    }
}
