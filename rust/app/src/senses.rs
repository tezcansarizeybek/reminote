//! Text from photos and from speech, both made on this device (rust/local). The models are fetched the first time.
use crate::{
    house::statement::text_of,
    language::{self, either, t},
    pictures::{PICTURES, ending},
    platform,
    ui::{Icon, icon},
};
use dioxus::prelude::*;
use reminote_local::cuts::{RATE, pieces};
use std::time::Duration;

pub const SOUNDS: [&str; 9] = [
    "mp3", "m4a", "mp4", "aac", "wav", "flac", "ogg", "mkv", "mov",
];
/// Tells how far the fetching of a model is, and what comes after it.
fn telling(said: Signal<String>, then: String) -> impl Fn(f64) {
    move |share| {
        // A copy of the same signal: this is called from where nothing may be changed.
        let mut said = said;
        said.set(if share > 0. && share < 1. {
            format!(
                "{} {}",
                either("Model indiriliyor", "Fetching the model"),
                crate::amounts::percent((share * 100.) as i64)
            )
        } else {
            then.clone()
        })
    }
}
/// What a document says: its own text, or what can be read in the picture it is.
pub async fn document(
    name: &str,
    bytes: Vec<u8>,
    mut said: Signal<String>,
) -> Result<String, String> {
    said.set(t("expense-import.belge_okunuyor"));
    // Shown before the work begins
    platform::sleep(Duration::from_millis(50)).await;
    let is_picture = PICTURES.contains(&ending(name).as_str());
    let found = if is_picture {
        Err("")
    } else {
        text_of(name, &bytes)
    };
    let scanned = matches!(
        &found,
        Err("expense-import.belgede_okunabilir_metin_bulunamadi")
    ) && ending(name) == "pdf";
    if !is_picture && !scanned {
        said.set(String::new());
        return found.map_err(t);
    }
    let text =
        platform::read_picture(bytes, telling(said, t("expense-import.belge_okunuyor"))).await;
    said.set(String::new());
    let text = text?;
    if text.trim().is_empty() {
        return Err(t("expense-import.belgede_okunabilir_metin_bulunamadi"));
    }
    Ok(text)
}
/// The language spoken most likely: the one the app speaks.
fn spoken() -> String {
    language::current().chars().take(2).collect()
}
#[derive(Clone, Copy, PartialEq)]
enum Now {
    Nothing,
    Starting,
    Hearing,
    /// The rest is still being written down.
    Writing,
}
/// Writes down what is said, while it is said. Each piece comes with the second it began at.
#[component]
pub fn Record(
    ontext: EventHandler<(usize, String)>,
    /// Also takes sound files, and says more.
    #[props(default)]
    whole: bool,
) -> Element {
    let mut now = use_signal(|| Now::Nothing);
    let mut said = use_signal(String::new);
    let mut seconds = use_signal(|| 0);
    let mut stopping = use_signal(|| false);
    let writing = either("Yazıya dökülüyor…", "Writing it down…");
    use_drop(platform::forget_listener);
    let record = {
        let writing = writing.clone();
        move |_| {
            let writing = writing.clone();
            async move {
                if now() == Now::Hearing {
                    return stopping.set(true);
                }
                if now() != Now::Nothing {
                    return;
                }
                now.set(Now::Starting);
                stopping.set(false);
                seconds.set(0);
                // Fetched before anybody speaks: nothing said is lost while it loads.
                if platform::missing(true) > 0
                    && let Err(e) =
                        platform::write_down(vec![], spoken(), telling(said, writing.clone())).await
                {
                    said.set(e);
                    return now.set(Now::Nothing);
                }
                said.set(String::new());
                let mut microphone = match platform::Microphone::start().await {
                    Ok(m) => m,
                    Err(e) => {
                        said.set(e);
                        return now.set(Now::Nothing);
                    }
                };
                now.set(Now::Hearing);
                // Hearing goes on while an earlier piece is written down.
                let mut heard: Vec<f32> = vec![];
                let mut begins = 0;
                let mut queue = std::collections::VecDeque::new();
                let mut work = None;
                loop {
                    if now() == Now::Hearing {
                        heard.extend(microphone.take());
                        let all = begins + heard.len() / RATE;
                        if *seconds.peek() != all {
                            seconds.set(all);
                        }
                        let last = stopping();
                        while heard.len() > 29 * RATE || (last && !heard.is_empty()) {
                            let size = pieces(&heard).first().map_or(heard.len(), |p| p.1.len());
                            let rest = heard.split_off(size);
                            queue.push_back((begins, std::mem::replace(&mut heard, rest)));
                            begins = all - heard.len() / RATE;
                        }
                        if last {
                            now.set(Now::Writing);
                            said.set(writing.clone());
                        }
                    }
                    if work.is_none()
                        && let Some((at, piece)) = queue.pop_front()
                    {
                        work = Some((at, Box::pin(platform::write_down(piece, spoken(), |_| {}))));
                    }
                    let wait = Duration::from_millis(250);
                    match &mut work {
                        Some((at, doing)) => {
                            if let Some(done) = platform::within(wait, doing).await {
                                match done {
                                    Ok(text) if !text.is_empty() => ontext((*at, text)),
                                    Ok(_) => {}
                                    Err(e) => said.set(e),
                                }
                                work = None;
                            }
                        }
                        None if now() == Now::Writing => break,
                        None => platform::sleep(wait).await,
                    }
                }
                drop(microphone);
                if said() == writing {
                    said.set(String::new());
                }
                now.set(Now::Nothing);
            }
        }
    };
    let pick = {
        let writing = writing.clone();
        move |_| {
            let writing = writing.clone();
            async move {
                let Some((name, bytes)) = platform::pick(&SOUNDS, false).await.pop() else {
                    return;
                };
                now.set(Now::Writing);
                said.set(writing.clone());
                match platform::sound_of(bytes, ending(&name)).await {
                    Ok(sound) => {
                        let all = pieces(&sound);
                        for (i, (at, piece)) in all.iter().enumerate() {
                            let step = format!("{writing} {}/{}", i + 1, all.len());
                            said.set(step.clone());
                            let tell = telling(said, step);
                            match platform::write_down(piece.to_vec(), spoken(), tell).await {
                                Ok(text) if !text.is_empty() => ontext((*at, text)),
                                Ok(_) => {}
                                Err(e) => {
                                    said.set(e);
                                    return now.set(Now::Nothing);
                                }
                            }
                        }
                        said.set(String::new());
                    }
                    Err(_) => said.set(either(
                        "Bu dosyanın sesi okunamadı.",
                        "The sound of this file could not be read.",
                    )),
                }
                now.set(Now::Nothing);
            }
        }
    };
    let size = platform::missing(true);
    let hearing = now() == Now::Hearing;
    let clock = format!("{}:{:02}", seconds() / 60, seconds() % 60);
    rsx! {
        button { class: format!("btn{}{}", if whole { "" } else { " small" }, if hearing { " on recording" } else { "" }), r#type: "button", disabled: matches!(now(), Now::Starting | Now::Writing), title: either("Konuşmayı yazıya dök", "Write down speech"), onclick: record,
            Icon { d: if hearing { icon::STOP } else { icon::MICROPHONE } }
            if hearing { "{clock}" } else if whole { {either("Kaydet ve yazıya dök", "Record and write down")} }
        }
        if whole { button { class: "btn", r#type: "button", disabled: now() != Now::Nothing, onclick: pick, Icon { d: icon::UPLOAD } {either("Ses dosyası", "Sound file")} } }
        if !said().is_empty() { span { class: "hint", role: "status", "{said}" } }
        else if whole && size > 0 { span { class: "hint", {either(&format!("İlk kullanımda {size} MB’lık model indirilir. Ses bu cihazdan çıkmaz ve saklanmaz."), &format!("The first time a model of {size} MB is fetched. The sound stays on this device and is not kept."))} } }
    }
}
