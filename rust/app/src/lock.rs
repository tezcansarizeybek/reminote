//! A PIN in front of the app on this device. It keeps people who hold the device out of the screen; it encrypts
//! nothing, the records are protected by the account's key as before (web/src/lock.ts).
use crate::{
    language::{t, with},
    platform::{self, hidden, sleep},
    session::Account,
    sign_in::Logo,
    ui::{Ask, Choice, Sheet},
};
use dioxus::{html::NamedKey, prelude::*};
use reminote_client::{new_id, pin_hash};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Minutes away or idle before it locks; 0: as soon as the app is left.
const AFTER: [i64; 5] = [0, 1, 5, 15, 60];
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    salt: String,
    hash: String,
    after: i64,
    #[serde(default)]
    wrong: u32,
    /// No try counts before this moment.
    #[serde(default)]
    until: i64,
}
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
fn kept() -> Option<Kept> {
    serde_json::from_str(&platform::kept("lock")?).ok()
}
fn keep(lock: &Kept) {
    platform::keep("lock", &serde_json::to_string(lock).unwrap_or_default());
}
fn is_pin(pin: &str) -> bool {
    (4..=12).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}
fn must_lock(after: i64, seen: i64, now: i64) -> bool {
    after == 0 || seen <= 0 || seen > now || now - seen > after * 60_000
}
/// Five tries are free; then half a minute, doubling up to an hour.
fn wait_after(wrong: u32) -> i64 {
    if wrong < 5 {
        0
    } else {
        (30_i64 << (wrong - 5).min(7)).min(3600) * 1000
    }
}
/// None when it is the PIN; otherwise what to say about it.
fn refused(pin: &str) -> Option<String> {
    let mut lock = kept()?;
    let left = (lock.until - now()).min(3_600_000);
    let wait = if left > 0 {
        left
    } else {
        let fits = pin_hash(pin, &lock.salt) == lock.hash;
        lock.wrong = if fits { 0 } else { lock.wrong + 1 };
        let wait = wait_after(lock.wrong);
        lock.until = if wait > 0 { now() + wait } else { 0 };
        keep(&lock);
        if fits {
            return None;
        }
        wait
    };
    Some(if wait > 0 {
        with("lock.bekleyin", (wait + 999) / 1000)
    } else {
        t("lock.yanlis")
    })
}
/// Signing out takes the lock along: there is nothing left to hide, and the next account sets its own.
pub fn forget() {
    platform::forget("lock");
    platform::forget("seen");
}
#[derive(Clone, Copy)]
pub struct Lock {
    pub closed: Signal<bool>,
    /// When the app was last used.
    used: CopyValue<i64>,
}
impl Lock {
    pub fn new() -> Self {
        let seen = platform::kept("seen")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let closed = kept().is_some_and(|l| must_lock(l.after, seen, now()));
        Self {
            closed: Signal::new(closed),
            used: CopyValue::new(now()),
        }
    }
    pub fn touch(mut self) {
        self.used.set(now());
    }
    pub async fn watch(mut self) {
        let mut ticks = 0;
        let mut left = None;
        loop {
            sleep(Duration::from_secs(1)).await;
            ticks += 1;
            let away = hidden();
            if *self.closed.peek() || (!away && left.is_none() && ticks % 15 != 0) {
                continue;
            }
            let Some(lock) = kept() else {
                left = None;
                continue;
            };
            let since = if away {
                *left.get_or_insert_with(now)
            } else {
                left.take().unwrap_or(*self.used.read())
            };
            if (away || lock.after > 0) && must_lock(lock.after, since, now()) {
                self.closed.set(true);
                platform::forget("seen");
            } else if !away {
                platform::keep("seen", &now().to_string());
            }
        }
    }
    fn open(mut self) {
        self.closed.set(false);
        self.touch();
        platform::keep("seen", &now().to_string());
    }
}
#[component]
fn Pin(
    label: String,
    value: Signal<String>,
    #[props(default)] onenter: EventHandler<()>,
) -> Element {
    rsx! {
        label { class: "field", "{label}"
            input { r#type: "password", autocomplete: "off", maxlength: "12", value: "{value}", oninput: move |e| value.set(e.value()),
                onkeydown: move |e| if e.key() == Key::Named(NamedKey::Enter) { e.prevent_default(); onenter(()) } }
        }
    }
}
/// In front of everything else.
#[component]
pub fn Locked() -> Element {
    let account = use_context::<Account>();
    let lock = use_context::<Lock>();
    let mut pin = use_signal(String::new);
    let mut wrong = use_signal(String::new);
    let mut asked = use_signal(|| false);
    let mut unlock = move |()| match refused(&pin.take()) {
        None => lock.open(),
        Some(text) => wrong.set(text),
    };
    rsx! {
        div { class: "center", div { class: "panel", role: "dialog", aria_label: t("lock.kilitli"),
            Logo {}
            h1 { {t("lock.kilitli")} }
            Pin { label: "PIN", value: pin, onenter: unlock }
            div { class: "error", role: "alert", "{wrong}" }
            button { class: "btn primary wide", onclick: move |_| unlock(()), {t("main.kilidi_ac")} }
            button { class: "link", onclick: move |_| asked.set(true), {t("lock.unuttum")} }
        } }
        if asked() { Ask { text: t("lock.unuttum_aciklama"), yes: t("main.cikis_yap"), onanswer: move |yes| { asked.set(false); if yes { account.sign_out() } } } }
    }
}
#[component]
pub fn LockSettings(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let lock = use_context::<Lock>();
    let is_set = use_hook(|| kept().is_some());
    let (old, next, again) = (
        use_signal(String::new),
        use_signal(String::new),
        use_signal(String::new),
    );
    let mut after = use_signal(|| kept().map_or(5, |l| l.after).to_string());
    let mut wrong = use_signal(String::new);
    // The PIN in use has to be known to change anything.
    let mut known = move || match is_set.then(|| refused(&old())).flatten() {
        Some(text) => {
            wrong.set(text);
            false
        }
        None => true,
    };
    let save = move |_| {
        let pin = next();
        let changes = !is_set || !pin.is_empty();
        if changes && !is_pin(&pin) {
            return wrong.set(t("lock.pin_kurali"));
        }
        if changes && pin != again() {
            return wrong.set(t("lock.ayni_degil"));
        }
        if !known() {
            return;
        }
        let made = if changes {
            new_id().ok().map(|salt| Kept {
                hash: pin_hash(&pin, &salt),
                salt,
                after: 5,
                wrong: 0,
                until: 0,
            })
        } else {
            kept()
        };
        if let Some(made) = made {
            keep(&Kept {
                after: after().parse().unwrap_or(5),
                ..made
            });
            lock.open();
            account.say(t("lock.acildi"));
        }
        onclose(());
    };
    let off = move |_| {
        if known() {
            forget();
            account.say(t("lock.kapandi"));
            onclose(());
        }
    };
    let spans = AFTER.map(|m| {
        let text = match m {
            0 => t("lock.hemen"),
            60 => with("tasks.sa", 1),
            m => with("tasks.dk", m),
        };
        (m.to_string(), text)
    });
    rsx! {
        Sheet { title: t("lock.baslik"), onclose,
            p { class: "hint", {t("lock.aciklama")} }
            if is_set { Pin { label: t("lock.simdiki"), value: old } }
            Pin { label: t(if is_set { "lock.yeni_istege_bagli" } else { "lock.yeni" }), value: next }
            Pin { label: t("lock.tekrar"), value: again }
            Choice { label: t("lock.ne_zaman"), options: spans.to_vec(), value: after(), onchoose: move |v| after.set(v) }
            div { class: "error", role: "alert", "{wrong}" }
            div { class: "row foot",
                if is_set { button { class: "btn danger", onclick: off, {t("lock.kapat")} } }
                span { class: "spacer" }
                button { class: "btn", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                button { class: "btn primary", onclick: save, {t("ai.kaydet")} }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        assert!(is_pin("1234") && !is_pin("123") && !is_pin("12a4") && !is_pin("1234567890123"));
        assert_eq!(
            [4, 5, 6, 11, 12, 40].map(wait_after),
            [0, 30_000, 60_000, 1_920_000, 3_600_000, 3_600_000]
        );
        let day = 86_400_000;
        assert!(must_lock(0, day, day) && must_lock(5, 0, day) && must_lock(5, day + 1, day));
        assert!(!must_lock(5, day - 300_000, day) && must_lock(5, day - 300_001, day));
    }
}
