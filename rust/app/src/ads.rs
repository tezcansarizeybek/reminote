//! The trial place for ads, on the website only, and the way out of it. There is no ad network behind it yet
//! (web/src/ads.ts). It is seen only once the server has said that this very account is not free of ads: loading,
//! offline and unknown all mean none.
use crate::{
    amounts,
    home::{Screen, Tab},
    language::{t, with},
    platform,
    session::Account,
    ui::{Icon, icon},
};
use dioxus::prelude::*;
use reminote_client::{Error, me::Me};

fn shown(account: Account) -> bool {
    (platform::ON_SITE)() && (account.me)().is_some_and(|me| me.ad_free == Some(false))
}
fn price(me: &Me) -> Option<String> {
    let (amount, currency) = me.price.as_ref()?;
    // These have no smaller part.
    let whole = ["JPY", "KRW", "CLP", "VND"].contains(&currency.as_str());
    let amount = if whole { *amount } else { amount / 100. };
    Some(amounts::money(amount, currency))
}
/// What the settings say about ads, in every app the same.
pub fn status(me: Option<&Me>) -> &'static str {
    match me {
        Some(me) if me.ad_free.is_some() => match me.reason.as_deref() {
            Some("admin") => "ads.durum_yonetici",
            Some("purchase") => "ads.durum_odeme",
            Some("refunded") => "ads.durum_iade",
            _ => "ads.durum_ucretsiz",
        },
        _ => "ads.durum_bilinmiyor",
    }
}
/// Under the screen.
#[component]
pub fn AdSlot() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let tab = (screen.tab)();
    // The files fill the window and leave no place under them.
    if !shown(account) || tab == Tab::Files {
        return rsx! {};
    }
    rsx! {
        aside { id: "adSlot", aria_label: t("ads.reklam"),
            strong { {t("ads.reklam")} } span { {t("ads.deneme")} }
            if tab != Tab::Settings { button { class: "link", r#type: "button", onclick: move |_| screen.tab.set(Tab::Settings), {t("ads.kaldir")} } }
        }
    }
}
/// The home screen's way to the offer.
#[component]
pub fn OfferLink() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    if !shown(account) {
        return rsx! {};
    }
    let cost = (account.me)().as_ref().and_then(price);
    rsx! {
        button { class: "offer-link", r#type: "button", onclick: move |_| screen.tab.set(Tab::Settings), Icon { d: icon::EYE_OFF }
            span { b { {t("ads.kaldir")} } small { {cost.map_or_else(|| t("ads.kisa"), |p| with("ads.kisa_fiyat", p))} } }
            Icon { d: icon::CHEVRON }
        }
    }
}
/// The only offer there is, in the settings.
#[component]
pub fn Offer() -> Element {
    let account = use_context::<Account>();
    let mut busy = use_signal(|| false);
    if !shown(account) {
        return rsx! {};
    }
    let cost = (account.me)().as_ref().and_then(price);
    let buy = move |_| async move {
        busy.set(true);
        match account.client().checkout().await {
            Ok(address) if !address.is_empty() => platform::leave_for(&address),
            // Free already, by a payment or the list on another device
            Err(Error::Server(409, _)) => account.ask_about_me().await,
            _ => account.say(t("ads.odeme_acilamadi")),
        }
        busy.set(false);
    };
    rsx! {
        section { class: "offer", span { class: "set-icon", Icon { d: icon::EYE_OFF } }
            div { h2 { {t("ads.kaldir")} } p { {t("ads.tek_sefer")} }
                if let Some(cost) = cost {
                    button { class: "btn primary", r#type: "button", disabled: busy(), onclick: buy, {with("ads.satin_al", cost)} }
                    p { class: "offer-state", Icon { d: icon::HOURGLASS } span { {t("ads.deneme_odeme")} } }
                } else { p { class: "offer-state", Icon { d: icon::HOURGLASS } span { {t("ads.henuz_degil")} } } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_said() {
        let me = |free, reason: Option<&str>| Me {
            ad_free: free,
            reason: reason.map(str::to_owned),
            ..Me::default()
        };
        assert_eq!(status(None), "ads.durum_bilinmiyor");
        assert_eq!(status(Some(&me(None, None))), "ads.durum_bilinmiyor");
        assert_eq!(status(Some(&me(Some(false), None))), "ads.durum_ucretsiz");
        assert_eq!(
            status(Some(&me(Some(true), Some("purchase")))),
            "ads.durum_odeme"
        );
    }
}
