//! What a note shows beside its text: pictures and sound, kept as files of the account.
use crate::{
    language::t,
    platform,
    session::Account,
    ui::{Icon, icon},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use dioxus::{core::spawn_forever, prelude::*};
use reminote_client::{Client, Error, Place, files::File};
use std::{collections::VecDeque, rc::Rc};

pub const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "avif"];
const SOUNDS: [&str; 7] = ["mp3", "m4a", "ogg", "opus", "wav", "webm", "aac"];
/// A file, and as the address of a picture.
#[derive(Clone)]
struct Fetched(Rc<(File, String)>);
impl Fetched {
    fn new(file: File) -> Self {
        let address = format!(
            "data:{};base64,{}",
            file.meta.mime,
            BASE64_STANDARD.encode(&file.bytes)
        );
        Self(Rc::new((file, address)))
    }
}
impl PartialEq for Fetched {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
/// As many as a long note shows; the oldest go first.
const KEPT: usize = 24;
/// Fetched ones, so that drawing a note again does not fetch them again. None: nowhere to be found.
static FETCHED: GlobalSignal<VecDeque<(String, Option<Fetched>)>> = Signal::global(VecDeque::new);

pub fn forget() {
    FETCHED.write().clear();
}
pub fn ending(name: &str) -> String {
    name.rsplit_once('.')
        .map_or(String::new(), |n| n.1.to_lowercase())
}
pub fn mime(name: &str) -> &'static str {
    match ending(name).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "webm" => "audio/webm",
        "pdf" => "application/pdf",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}
/// Why a file could not be stored, in words.
pub fn upload_failed(e: &Error) -> String {
    t(match e {
        Error::Server(413, _) => "attachments.ekler_en_fazla_50_mb_olabilir",
        _ => "editor.ek_yuklenemedi_baglantinizi_kontrol_edin",
    })
}
/// Stores a picture or a sound, and gives the line that shows it in a note.
pub async fn keep(
    client: &Client,
    name: &str,
    bytes: &[u8],
    place: &Place,
) -> Result<Option<String>, Error> {
    let mime = mime(name);
    if !mime.starts_with("image/") && !mime.starts_with("audio/") {
        return Ok(None);
    }
    let id = client.upload(name, mime, bytes, place).await?;
    let label = name
        .replace(['[', ']', '\\'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let sound = if mime.starts_with("audio/") {
        " \"audio\""
    } else {
        ""
    };
    Ok(Some(format!("![{label}](att:{id}{sound})")))
}
/// A file as an address the page can show, and its kind.
#[cfg(target_arch = "wasm32")]
pub async fn shown(client: &Client, id: &str) -> Option<(String, String)> {
    let found = client.download(id, &Place::Private).await.ok()??;
    let address = platform::address(&found.bytes, &found.meta.mime)?;
    Some((address, found.meta.mime))
}
/// Lets the user pick pictures and sounds, stores them, and gives the lines that show them in a note.
pub async fn attach(account: Account, place: Place) -> Vec<String> {
    let endings: Vec<&str> = PICTURES.into_iter().chain(SOUNDS).collect();
    let mut lines = vec![];
    for (name, bytes) in platform::pick(&endings, true).await {
        match keep(&account.client(), &name, &bytes, &place).await {
            Ok(line) => lines.extend(line),
            Err(e) => account.say(upload_failed(&e)),
        }
    }
    lines
}
#[component]
pub fn Picture(id: String, name: String) -> Element {
    let account = use_context::<Account>();
    let mut failed = use_signal(|| false);
    let found = FETCHED
        .read()
        .iter()
        .find(|f| f.0 == id)
        .map(|f| f.1.clone());
    let fetch = use_callback(move |id: String| {
        failed.set(false);
        // Not tied to this drawing of it, which typing in the note replaces.
        spawn_forever(async move {
            match account.client().download(&id, &Place::Private).await {
                Ok(file) => {
                    let mut kept = FETCHED.write();
                    kept.retain(|f| f.0 != id);
                    if kept.len() >= KEPT {
                        kept.pop_front();
                    }
                    kept.push_back((id, file.map(Fetched::new)));
                }
                Err(_) => failed.set(true),
            }
        });
    });
    use_effect(use_reactive!(|id| {
        if !FETCHED.peek().iter().any(|f| f.0 == id) {
            fetch(id);
        }
    }));
    match found {
        Some(Some(file)) => rsx! { Shown { file, name } },
        Some(None) => {
            rsx! { span { class: "pill", "{name} · " {t("attachments.ek_acilamadi_henuz_telefondan_yuklenmemis_olabilir")} } }
        }
        None if failed() => {
            rsx! { button { class: "pill", r#type: "button", onclick: move |e| { e.stop_propagation(); fetch(id.clone()) }, "📎 {name} · " {t("notes.yeniden_dene")} } }
        }
        None => rsx! { span { class: "pill", "📎 {name}…" } },
    }
}
#[component]
fn Shown(file: Fetched, name: String) -> Element {
    let account = use_context::<Account>();
    let mime = file.0.0.meta.mime.clone();
    if mime.starts_with("image/") {
        return rsx! { img { src: "{file.0.1}", alt: "{name}" } };
    }
    // The renderer plays nothing: a sound is saved there and opened with what the computer has for it.
    let browser = cfg!(target_arch = "wasm32") && mime.starts_with("audio/");
    let whole = file.clone();
    let save = move |e: MouseEvent| {
        e.stop_propagation();
        let file = whole.clone();
        spawn(async move {
            let file = &file.0.0;
            let name = if file.meta.name.is_empty() {
                file.meta.id.clone()
            } else {
                file.meta.name.clone()
            };
            if let Ok(true) = platform::offer(&name, &file.meta.mime, file.bytes.clone()).await {
                account.say(t("trash.dosya_kaydedildi"));
            }
        });
    };
    rsx! {
        if browser { audio { controls: true, src: "{file.0.1}", aria_label: "{name}" } }
        button { class: "pill attached", r#type: "button", onclick: save, Icon { d: icon::DOWNLOAD } " {name}" }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds() {
        assert_eq!(
            ["a.PNG", "b.tar.ogg", "c", "ç.pdf"].map(mime),
            [
                "image/png",
                "audio/ogg",
                "application/octet-stream",
                "application/pdf"
            ]
        );
    }
}
