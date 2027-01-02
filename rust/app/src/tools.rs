//! The tools: windows of their own that come with the desktop app (rust/native), AImece (rust/aimece), and small ones
//! that work on the records themselves (web/src/tools.ts).
use crate::{
    assistant::{Assistant, Meeting},
    home::Screen,
    house::{
        recipes::Kitchen,
        stock::{add_to_shopping, split},
    },
    language::{self, either, t},
    notes::title_of,
    plan::{
        dates::today,
        editor::Open,
        items::{due, is_todo, on, words},
    },
    platform,
    session::Account,
    shelf::Shelf,
    ui::{Icon, icon},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use dioxus::prelude::*;
use serde_json::Value;

type Steps = &'static [(&'static str, &'static str)];
/// The windows: what `reminote-native` calls them, their names and how they work.
const WINDOWS: [(&str, &str, &str, &str, Steps); 9] = [
    (
        "launcher",
        icon::SEARCH,
        "Ara ve çalıştır",
        "Search and run",
        &[
            (
                "Uygulama, dosya ya da klasör adını yaz; Enter açar, Ctrl+Enter dosyayı klasöründe gösterir.",
                "Type the name of a program, file or folder; Enter opens it, Ctrl+Enter shows a file in its folder.",
            ),
            (
                "200*18% gibi bir işlem yazarsan sonucu çıkar. Liste bu bilgisayarda kalır.",
                "A sum such as 200*18% gives its result. The list stays on this computer.",
            ),
        ],
    ),
    (
        "snip",
        icon::SCISSORS,
        "Ekran alıntısı",
        "Screen snip",
        &[
            (
                "Ekran donar: fareyle bir alan çiz ya da tüm ekran için Enter’a bas.",
                "The screen freezes: draw an area, or press Enter for the whole screen.",
            ),
            (
                "Ok, şekil, kalem, yazı ve bulanıklaştırma ekle; sonra kopyala, kaydet ya da sabitle.",
                "Add arrows, shapes, pen, text and blur, then copy, save or pin it.",
            ),
        ],
    ),
    (
        "color",
        icon::PALETTE,
        "Renk seçici",
        "Colour picker",
        &[(
            "Alandan bir renk seç, kodunu yaz ya da ekrandaki bir pikselin rengini al.",
            "Choose a colour, type its code, or take the colour of a pixel on the screen.",
        )],
    ),
    (
        "record",
        icon::MONITOR,
        "Ekran kaydı",
        "Screen recorder",
        &[
            (
                "Tüm ekranı seç ya da önizlemede bir bölge çiz. Mikrofonu, bilgisayarın sesini ve kamerayı ekleyebilirsin.",
                "Record the whole screen or draw an area in the preview. Add the microphone, the computer’s sound and the camera.",
            ),
            (
                "Kayıt Videolar klasörüne kaydedilir ve bilgisayardan çıkmaz.",
                "The recording goes to your Videos folder and never leaves the computer.",
            ),
        ],
    ),
    (
        "player",
        icon::PLAY,
        "Oynatıcı",
        "Player",
        &[(
            "Video ya da müzik dosyasını pencereye bırak. Aynı addaki altyazı kendiliğinden açılır.",
            "Drop a film or music on the window. Subtitles with the film’s name open by themselves.",
        )],
    ),
    (
        "cut",
        icon::FILM,
        "Video düzenleyici",
        "Video editor",
        &[(
            "Klipleri sırala, kısalt, böl; yazı, geçiş ve müzik ekle; MP4, GIF ya da ses olarak dışa aktar.",
            "Order, shorten and split clips; add texts, transitions and music; export as MP4, GIF or sound.",
        )],
    ),
    (
        "picture",
        icon::IMAGE,
        "Görsel düzenleyici",
        "Picture editor",
        &[(
            "Katmanlarla çiz ve düzenle, ışığı ve rengi ayarla, arka planı bu bilgisayarda sil.",
            "Draw and edit in layers, adjust light and colour, remove the background on this computer.",
        )],
    ),
    (
        "aquarium",
        icon::FISH,
        "Akvaryum",
        "Aquarium",
        &[(
            "Balıklarını her gün besle. Pencere kapalıyken de zaman geçer.",
            "Feed your fish every day. Time goes on while the window is closed.",
        )],
    ),
    (
        "baby",
        icon::BABY,
        "Sanal bebek",
        "Virtual baby",
        &[(
            "Bebeği besle, uyut, yıka. Oyunlarda altın kazan, odasını düzenle.",
            "Feed the baby, put it to sleep, bathe it. Earn coins in the games and furnish its room.",
        )],
    ),
];
#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Shelf,
    Assistant,
    Meeting,
    Aimece,
    Kitchen,
    Flows,
    Code,
    Window(usize),
}
impl Tool {
    fn look(self) -> (&'static str, String) {
        match self {
            Self::Shelf => (icon::COPY, either("Askı", "Shelf")),
            Self::Assistant => (icon::COMMENT, either("Asistan", "Assistant")),
            Self::Meeting => (
                icon::USERS,
                either("Toplantı asistanı", "Meeting assistant"),
            ),
            Self::Aimece => (icon::COMMAND, "AImece".into()),
            Self::Kitchen => (icon::UTENSILS, either("Akıllı mutfak", "Smart kitchen")),
            Self::Flows => (icon::PLAY, either("Otomasyonlar", "Automations")),
            Self::Code => (
                icon::CODE,
                either("Geliştirici araçları", "Developer tools"),
            ),
            Self::Window(i) => (WINDOWS[i].1, either(WINDOWS[i].2, WINDOWS[i].3)),
        }
    }
}
#[component]
pub fn Tools() -> Element {
    let mut open = use_signal(|| Tool::Assistant);
    let small = [
        Tool::Assistant,
        Tool::Meeting,
        Tool::Kitchen,
        Tool::Flows,
        Tool::Code,
        Tool::Aimece,
        Tool::Shelf,
    ];
    let windows = (0..WINDOWS.len())
        .filter(|_| platform::HAS_WINDOWS)
        .map(Tool::Window);
    let now = open();
    let (d, title) = now.look();
    rsx! {
        div { class: "toolbox",
            nav { aria_label: t("nav.tools"),
                for tool in small.into_iter().filter(|t| platform::HAS_WINDOWS || *t != Tool::Shelf).chain(windows) {
                    {
                        let (d, name) = tool.look();
                        rsx! { a { key: "{name}", role: "button", tabindex: "0", aria_current: if tool == now { "page" }, onclick: move |_| open.set(tool), Icon { d } "{name}" } }
                    }
                }
            }
            section {
                h2 { Icon { d } "{title}" }
                div { class: "tool-body",
                    match now {
                        Tool::Aimece => rsx! { Aimece {} },
                        Tool::Shelf => rsx! { Shelf {} },
                        Tool::Assistant => rsx! { Assistant {} },
                        Tool::Meeting => rsx! { Meeting {} },
                        Tool::Kitchen => rsx! { Kitchen {} },
                        Tool::Flows => rsx! { Flows {} },
                        Tool::Code => rsx! { Code {} },
                        Tool::Window(i) => rsx! { Window { key: "{i}", which: i } },
                    }
                }
            }
        }
    }
}
#[component]
fn Window(which: usize) -> Element {
    let mut wrong = use_signal(|| None::<String>);
    let (kind, _, _, _, steps) = WINDOWS[which];
    rsx! {
        ol { for (i, (tr, en)) in steps.iter().enumerate() { li { key: "{i}", {either(tr, en)} } } }
        div { button { class: "btn primary", onclick: move |_| wrong.set(platform::open_window(kind).err()), {either("Pencereyi aç", "Open the window")} } }
        if let Some(text) = wrong() { p { class: "error", role: "alert", "{text}" } }
    }
}
/// AImece is a program of its own beside this one. It gets the account, so that nobody signs in twice.
#[component]
fn Aimece() -> Element {
    let account = use_context::<Account>();
    let mut wrong = use_signal(|| None::<String>);
    rsx! {
        p { {either("Kod yazan, araştıran ve dosyalarınla çalışan yardımcın. Kendi penceresinde açılır.", "Your helper for code, research and work on your files. It opens in its own window.")} }
        if platform::HAS_WINDOWS {
            div { button { class: "btn primary", onclick: move |_| wrong.set(platform::open_aimece(&account.client()).err()), Icon { d: icon::COMMAND } {either("AImece’yi aç", "Open AImece")} } }
        } else {
            p { {either("AImece masaüstü uygulamasında kullanılabilir.", "AImece is available in the desktop app.")} }
        }
        if let Some(text) = wrong() { p { class: "error", role: "alert", "{text}" } }
    }
}
#[component]
fn Flows() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut items = use_signal(String::new);
    let mut note = move |title: String, content: String| {
        screen.editor.set(Some(Open::NewNote {
            title,
            content,
            folder: String::new(),
            tags: vec![],
        }))
    };
    let day = move |_| {
        let client = account.client();
        let soon = |d: &reminote_client::Doc| due(d).is_some_and(|d| d.date_naive() <= today());
        let tasks = client
            .records("notes")
            .into_iter()
            .filter(|n| is_todo(n) && !on(n, "is_done") && soon(n))
            .map(|n| title_of(&n));
        let cards = client
            .records("plans")
            .into_iter()
            .filter(|c| words(c, "type") == "card" && !on(c, "done") && soon(c))
            .map(|c| words(&c, "title").to_owned());
        let lines: Vec<String> = tasks.chain(cards).map(|l| format!("- [ ] {l}")).collect();
        if lines.is_empty() {
            account.say(t("tasks.ajanda_bos"));
        } else {
            note(language::plain_day(today()), lines.join("\n"));
        }
    };
    let report = move |_| {
        let plans = account.client().records("plans");
        let of = |board: &reminote_client::Doc| {
            let cards = plans.iter().filter(|c| {
                words(c, "type") == "card" && words(c, "board_id") == words(board, "id")
            });
            let lines: Vec<String> = cards
                .map(|c| {
                    format!(
                        "- [{}] {}",
                        if on(c, "done") { "x" } else { " " },
                        words(c, "title")
                    )
                })
                .collect();
            format!("## {}\n\n{}", words(board, "title"), lines.join("\n"))
        };
        let text: Vec<String> = plans
            .iter()
            .filter(|b| words(b, "type") == "board")
            .map(of)
            .collect();
        if text.is_empty() {
            account.say(t("home.liste_bos"));
        } else {
            note(either("Proje raporu", "Project report"), text.join("\n\n"));
        }
    };
    let shop = move |_| {
        let list = split(&items());
        let n = list
            .iter()
            .filter(|i| add_to_shopping(account, i, None, None))
            .count();
        if n > 0 {
            account.say(language::with(
                "recipes.malzeme_alisveris_listesine_eklendi",
                n,
            ));
            items.set(String::new());
        }
    };
    rsx! {
        p { {either("Tek tıkla kayıtlarından bir not hazırla veya satırları alışveriş listene ekle.", "Make a note from your records, or add lines to your shopping list.")} }
        div { class: "row",
            button { class: "btn primary", onclick: day, {either("Günlük plan", "Daily plan")} }
            button { class: "btn", onclick: report, {either("Proje raporu", "Project report")} }
        }
        textarea { rows: "5", value: "{items}", aria_label: t("shopping.urunler"), placeholder: either("Her satıra bir ürün", "One item per line"), oninput: move |e| items.set(e.value()) }
        div { button { class: "btn", disabled: items().trim().is_empty(), onclick: shop, {either("Alışverişe aktar", "Send to shopping")} } }
    }
}
const CHANGES: [&str; 6] = ["JSON", "JSON min", "Base64 ↑", "Base64 ↓", "URL ↑", "URL ↓"];
fn change(how: usize, text: &str) -> Result<String, String> {
    let wrong = |e: &dyn std::fmt::Display| e.to_string();
    let json = || serde_json::from_str::<Value>(text).map_err(|e| wrong(&e));
    match how {
        0 => serde_json::to_string_pretty(&json()?).map_err(|e| wrong(&e)),
        1 => serde_json::to_string(&json()?).map_err(|e| wrong(&e)),
        2 => Ok(BASE64_STANDARD.encode(text)),
        3 => String::from_utf8(
            BASE64_STANDARD
                .decode(text.split_whitespace().collect::<String>())
                .map_err(|e| wrong(&e))?,
        )
        .map_err(|e| wrong(&e)),
        4 => Ok(url::form_urlencoded::byte_serialize(text.as_bytes())
            .collect::<String>()
            .replace('+', "%20")),
        _ => {
            // A plus sign stays one, as in an address; only %xx is read.
            let pairs = format!("x={}", text.replace('+', "%2B").replace('&', "%26"));
            Ok(url::form_urlencoded::parse(pairs.as_bytes())
                .next()
                .map(|p| p.1.into_owned())
                .unwrap_or_default())
        }
    }
}
#[component]
fn Code() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut raw = use_signal(String::new);
    let mut result = use_signal(String::new);
    let mut wrong = use_signal(|| None::<String>);
    rsx! {
        textarea { rows: "7", value: "{raw}", aria_label: "JSON · Base64 · URL", placeholder: "JSON · Base64 · URL", oninput: move |e| raw.set(e.value()) }
        div { class: "row wrap",
            for (i, name) in CHANGES.into_iter().enumerate() {
                button { key: "{i}", class: "btn", onclick: move |_| match change(i, &raw()) { Ok(text) => { result.set(text); wrong.set(None) } Err(e) => wrong.set(Some(e)) }, "{name}" }
            }
        }
        if let Some(text) = wrong() { p { class: "error", role: "alert", "{text}" } }
        textarea { rows: "6", value: "{result}", aria_label: either("Sonuç", "Result"), oninput: move |e| result.set(e.value()) }
        div { class: "row",
            button { class: "btn", disabled: result().is_empty(), onclick: move |_| if platform::copy(&result()) { account.say(t("notes.panoya_kopyalandi")) }, Icon { d: icon::COPY } {either("Kopyala", "Copy")} }
            button { class: "btn", disabled: result().is_empty(), onclick: move |_| screen.editor.set(Some(Open::NewNote { title: either("Geliştirici araçları", "Developer tools"), content: format!("```\n{}\n```", result()), folder: String::new(), tags: vec![] })), {t("shortcuts.yeni_not")} }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changes() {
        assert_eq!(
            change(1, "{\"b\": 1, \"a\": [1, 2]}").unwrap(),
            "{\"b\":1,\"a\":[1,2]}"
        );
        assert!(change(0, "{").is_err() && change(3, "###").is_err());
        let text = "ğ a+b&c=1/?\n";
        assert_eq!(change(3, &change(2, text).unwrap()).unwrap(), text);
        assert_eq!(change(4, text).unwrap(), "%C4%9F%20a%2Bb%26c%3D1%2F%3F%0A");
        assert_eq!(change(5, &change(4, text).unwrap()).unwrap(), text);
        assert_eq!(change(5, "a+b%20c").unwrap(), "a+b c");
    }
}
