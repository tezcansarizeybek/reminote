//! Products by barcode. A code says nothing about the product by itself: its name is asked the first time and
//! remembered in the account, so nothing is looked up on the internet, and a picture stays here
//! (web/src/barcode-scan.ts).
use super::food::guess_aisle;
use crate::{
    language::{either, t},
    pictures::PICTURES,
    plan::items::words,
    platform,
    session::Account,
    ui::{Field, Icon, Line, Sheet, icon},
};
use dioxus::prelude::*;
use reminote_client::Doc;
use rxing::{BarcodeFormat, DecodeHints, helpers::detect_in_luma_slice_with_hints};
use serde_json::json;
use std::collections::HashSet;

/// Larger pictures are made smaller first: the bars stay wide enough, and it takes no longer than it has to.
const WIDEST: u32 = 1600;

/// The 13 digits of an EAN-13, EAN-8 or UPC-A code, when it can be one.
pub fn product_code(raw: &str) -> Option<String> {
    let digits: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    if !matches!(digits.len(), 8 | 12 | 13) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // The last digit follows from the others, weighted 3 and 1 from the right.
    let sum: u32 = digits
        .bytes()
        .rev()
        .enumerate()
        .map(|(i, b)| u32::from(b - b'0') * if i % 2 == 1 { 3 } else { 1 })
        .sum();
    sum.is_multiple_of(10).then(|| format!("{digits:0>13}"))
}
/// The code in a picture, whichever way up it is.
fn in_picture(bytes: &[u8]) -> Option<String> {
    in_image(image::load_from_memory(bytes).ok()?)
}
fn in_image(picture: image::DynamicImage) -> Option<String> {
    let picture = if picture.width().max(picture.height()) > WIDEST {
        picture.thumbnail(WIDEST, WIDEST)
    } else {
        picture
    };
    let gray = picture.into_luma8();
    let kinds = HashSet::from([
        BarcodeFormat::EAN_13,
        BarcodeFormat::EAN_8,
        BarcodeFormat::UPC_A,
    ]);
    [gray.clone(), image::imageops::rotate90(&gray)]
        .iter()
        .find_map(|p| {
            let mut hints = DecodeHints {
                PossibleFormats: Some(kinds.clone()),
                TryHarder: Some(true),
                ..DecodeHints::default()
            };
            let found = detect_in_luma_slice_with_hints(
                p.as_raw(),
                p.width(),
                p.height(),
                None,
                &mut hints,
            )
            .ok()?;
            product_code(found.getText())
        })
}
fn remember(account: Account, code: &str, name: &str) {
    let mut product = account
        .client()
        .record("products", code)
        .unwrap_or_else(|| json!({"id": code}).as_object().cloned().unwrap_or_default());
    product.insert("name".into(), name.into());
    product.insert("category".into(), guess_aisle(name).into());
    account.put("products", product);
}
/// Gives the name and the aisle of one product after the other.
#[component]
pub fn Barcode(onfound: EventHandler<(String, String)>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut code = use_signal(String::new);
    let mut name = use_signal(String::new);
    // The code whose name is asked.
    let mut asking = use_signal(|| None::<String>);
    let mut said = use_signal(String::new);
    let mut give = move |label: String, aisle: String| {
        said.set(format!("✓ {label}"));
        asking.set(None);
        code.set(String::new());
        name.set(String::new());
        onfound((label, aisle));
    };
    let mut take = move |found: String| {
        let known: Option<Doc> = account.client().record("products", &found);
        match known {
            Some(p) => give(words(&p, "name").into(), words(&p, "category").into()),
            None => {
                said.set(String::new());
                code.set(found.clone());
                asking.set(Some(found));
            }
        }
    };
    let mut enter = move |()| {
        if let Some(asked) = asking() {
            let label = name().trim().to_owned();
            if !label.is_empty() {
                remember(account, &asked, &label);
                let aisle = guess_aisle(&label).to_owned();
                give(label, aisle);
            }
            return;
        }
        // Hand-held readers type the digits and press Enter.
        let typed = code.peek().clone();
        match product_code(&typed) {
            Some(c) => take(c),
            None => said.set(t("barcode.gecersiz")),
        }
    };
    let photo = move |_| async move {
        let Some((_, bytes)) = platform::pick(&PICTURES, false).await.pop() else {
            return;
        };
        said.set(t("admin.yukleniyor"));
        platform::sleep(std::time::Duration::from_millis(50)).await;
        match in_picture(&bytes) {
            Some(c) => take(c),
            None => said.set(t("barcode.bulunamadi")),
        }
    };
    let mut shown = use_signal(|| None::<String>);
    let mut looking = use_signal(|| false);
    let film = move |_| async move {
        if looking() {
            return looking.set(false);
        }
        let mut camera = match platform::Camera::start().await {
            Ok(camera) => camera,
            Err(e) => return said.set(e),
        };
        looking.set(true);
        // The same one is not taken again for as long as it is held there.
        let (mut last, mut gone) = (None, 0);
        while looking() {
            platform::sleep(std::time::Duration::from_millis(300)).await;
            let Some((picture, small)) = camera.look() else {
                continue;
            };
            shown.set(Some(small));
            if asking.peek().is_some() {
                continue;
            }
            match in_image(picture.into()) {
                Some(code) if last.as_ref() != Some(&code) => {
                    last = Some(code.clone());
                    gone = 0;
                    take(code);
                }
                Some(_) => gone = 0,
                None => {
                    gone += 1;
                    if gone > 5 {
                        last = None;
                    }
                }
            }
        }
        shown.set(None);
    };
    rsx! {
        Sheet { title: t("barcode.baslik"), onclose,
            div { class: "invite-row",
                Line { value: code(), hint: format!("{} (869…)", t("barcode.numara")), first: true, oninput: move |v: String| { if asking().is_some() && product_code(&v) != asking() { asking.set(None) } code.set(v) }, onenter: enter }
                button { class: "btn", onclick: photo, Icon { d: icon::IMAGE } {t("barcode.fotograftan")} }
                button { class: "btn", onclick: film, aria_pressed: looking(), Icon { d: icon::CAMERA } {if looking() { either("Kamerayı kapat", "Close the camera") } else { either("Kamera", "Camera") }} }
            }
            if let Some(small) = shown() { img { class: "camera", src: "{small}", alt: either("Kameranın gördüğü", "What the camera sees") } }
            if asking().is_some() {
                p { {t("barcode.yeni_urun")} }
                Field { label: t("fridge.urun"), value: name }
            }
            p { class: "hint", role: "status", "{said}" }
            div { class: "row foot", span { class: "spacer" }
                button { class: "btn", onclick: move |_| onclose(()), {t("create.kapat")} }
                button { class: "btn primary", onclick: move |_| enter(()), {t("admin.ekle")} }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, GrayImage, ImageFormat, Luma};
    use std::io::Cursor;
    /// Draws an EAN-13 the way a printer does.
    fn drawn(code: &str) -> GrayImage {
        const LEFT: [&str; 10] = [
            "0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011",
            "0110111", "0001011",
        ];
        const FIRST: [&str; 10] = [
            "LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG",
            "LGLGGL", "LGGLGL",
        ];
        let d: Vec<usize> = code.bytes().map(|b| usize::from(b - b'0')).collect();
        let flip = |s: &str| {
            s.chars()
                .map(|c| if c == '0' { '1' } else { '0' })
                .collect::<String>()
        };
        let mut bars = "101".to_owned();
        for (i, kind) in FIRST[d[0]].chars().enumerate() {
            let l = LEFT[d[i + 1]];
            bars += &if kind == 'L' {
                l.to_owned()
            } else {
                flip(l).chars().rev().collect()
            };
        }
        bars += "01010";
        for n in &d[7..] {
            bars += &flip(LEFT[*n]);
        }
        bars += "101";
        let bars = bars.as_bytes();
        GrayImage::from_fn(460, 200, |x, y| {
            let at = (x as usize / 4).checked_sub(10).and_then(|i| bars.get(i));
            Luma([if at == Some(&b'1') && (20..180).contains(&y) {
                20
            } else {
                235
            }])
        })
    }
    fn png(p: GrayImage) -> Vec<u8> {
        let mut out = Cursor::new(vec![]);
        DynamicImage::from(p)
            .write_to(&mut out, ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }
    #[test]
    fn codes() {
        assert_eq!(
            product_code(" 8690504-000013 ").as_deref(),
            Some("8690504000013")
        );
        assert_eq!(
            product_code("4006381333931").as_deref(),
            Some("4006381333931")
        );
        assert_eq!(product_code("73513537").as_deref(), Some("0000073513537"));
        assert!(product_code("4006381333932").is_none() && product_code("1234").is_none());
    }
    #[test]
    fn pictures() {
        // Crooked, blurred, half in the shade
        let photo = include_bytes!("../../tests/barcode.jpg");
        assert_eq!(in_picture(photo).as_deref(), Some("4006381333931"));
        let p = drawn("4006381333931");
        assert_eq!(
            in_picture(&png(p.clone())).as_deref(),
            Some("4006381333931")
        );
        assert_eq!(
            in_picture(&png(image::imageops::rotate90(&p))).as_deref(),
            Some("4006381333931")
        );
        assert!(
            in_picture(&png(GrayImage::from_pixel(200, 200, Luma([200])))).is_none()
                && in_picture(b"x").is_none()
        );
    }
}
