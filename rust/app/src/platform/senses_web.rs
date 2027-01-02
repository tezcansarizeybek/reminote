//! The microphone and the camera of a browser, and the models in a worker of its own (web/worker.js).
use crate::language::either;
use image::GrayImage;
use js_sys::{Float32Array, Object, Promise, Reflect, Uint8Array};
use std::time::Duration;
use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(module = "/web/senses.js")]
extern "C" {
    fn ask(what: &str, data: &JsValue, more: &str) -> Promise;
    fn progress() -> f64;
    fn stop();
    #[wasm_bindgen(js_name = inShell)]
    pub(super) fn in_shell() -> bool;
    #[wasm_bindgen(js_name = tellInShell)]
    pub(super) fn tell_in_shell(title: &str, body: &str);
    #[wasm_bindgen(js_name = planInShell)]
    pub(super) fn plan_in_shell(list: &str);
    #[wasm_bindgen(js_name = signInShell)]
    pub(super) fn sign_in_shell(scopes: &str) -> Promise;
    #[wasm_bindgen(js_name = saveInShell)]
    pub(super) fn save_in_shell(name: &str, mime: &str, bytes: &Uint8Array) -> Promise;
    #[wasm_bindgen(js_name = openMicrophone)]
    fn open_microphone() -> Promise;
    #[wasm_bindgen(js_name = openCamera)]
    fn open_camera() -> Promise;
    #[wasm_bindgen(js_name = batteryNow)]
    fn battery_now() -> Promise;
    #[wasm_bindgen(js_name = takePhoto)]
    fn photo_from(camera: bool) -> Promise;
    #[wasm_bindgen(js_name = findProducts)]
    fn products_in(photo: &JsValue, tell: &Closure<dyn FnMut(i32)>) -> Promise;
    #[wasm_bindgen(js_name = stopFinding)]
    pub fn stop_finding();
    type Device;
    #[wasm_bindgen(method)]
    fn take(this: &Device) -> JsValue;
    #[wasm_bindgen(method)]
    fn close(this: &Device);
}
const KEPT: [&str; 2] = ["reminote-picture", "reminote-speech"];

/// Megabytes the browser fetches before the first use.
pub fn missing(speech: bool) -> u64 {
    match super::kept(KEPT[usize::from(speech)]) {
        Some(_) => 0,
        None if speech => 161,
        None => 13,
    }
}
async fn asked(
    what: &str,
    data: JsValue,
    more: &str,
    tell: impl Fn(f64),
) -> Result<JsValue, String> {
    use futures_util::future::{Either, select};
    let mut answer = JsFuture::from(ask(what, &data, more));
    loop {
        match select(answer, Box::pin(super::sleep(Duration::from_millis(200)))).await {
            Either::Left((Ok(v), _)) => return Ok(v),
            Either::Left((Err(_), _)) => {
                return Err(either(
                    "Model çalışmadı. Bağlantını kontrol et.",
                    "The model did not run. Check your connection.",
                ));
            }
            Either::Right(((), rest)) => {
                tell(progress());
                answer = rest;
            }
        }
    }
}
pub async fn read_picture(bytes: Vec<u8>, tell: impl Fn(f64)) -> Result<String, String> {
    let data = Uint8Array::from(bytes.as_slice()).into();
    let text = asked("read", data, "", tell).await?;
    super::keep(KEPT[0], "1");
    Ok(text.as_string().unwrap_or_default())
}
pub async fn sound_of(bytes: Vec<u8>, ending: String) -> Result<Vec<f32>, String> {
    let data = Uint8Array::from(bytes.as_slice()).into();
    let sound = asked("sound", data, &ending, |_| {}).await?;
    Ok(Float32Array::from(sound).to_vec())
}
pub async fn write_down(
    sound: Vec<f32>,
    language: String,
    tell: impl Fn(f64),
) -> Result<String, String> {
    let data = Float32Array::from(sound.as_slice()).into();
    let text = asked("write", data, &language, tell).await?;
    super::keep(KEPT[1], "1");
    Ok(text.as_string().unwrap_or_default())
}
pub fn forget_listener() {
    stop();
}
pub struct Microphone(Device);
impl Microphone {
    pub async fn start() -> Result<Self, String> {
        match JsFuture::from(open_microphone()).await {
            Ok(device) => Ok(Self(device.unchecked_into())),
            Err(_) => Err(either(
                "Mikrofon açılamadı. Tarayıcının mikrofon iznini kontrol et.",
                "The microphone could not be opened. Check the browser’s permission.",
            )),
        }
    }
    pub fn take(&mut self) -> Vec<f32> {
        Float32Array::from(self.0.take()).to_vec()
    }
}
impl Drop for Microphone {
    fn drop(&mut self) {
        self.0.close();
    }
}
pub type Seen = (GrayImage, String);
pub struct Camera(Device);
impl Camera {
    pub async fn start() -> Result<Self, String> {
        match JsFuture::from(open_camera()).await {
            Ok(device) => Ok(Self(device.unchecked_into())),
            Err(_) => Err(either(
                "Kamera açılamadı. Tarayıcının kamera iznini kontrol et.",
                "The camera could not be opened. Check the browser’s permission.",
            )),
        }
    }
    pub fn look(&mut self) -> Option<Seen> {
        let seen: Object = self.0.take().dyn_into().ok()?;
        let get = |name: &str| Reflect::get(&seen, &name.into()).unwrap_or_default();
        let size = |name: &str| get(name).as_f64().unwrap_or_default() as u32;
        let gray = Uint8Array::from(get("gray")).to_vec();
        let picture = GrayImage::from_raw(size("width"), size("height"), gray)?;
        Some((picture, get("shown").as_string()?))
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        self.0.close();
    }
}
/// Only some browsers tell. How full it is from 0 to 1, whether it is charging, and the seconds left.
pub async fn battery() -> Option<(f64, bool, Option<u64>)> {
    let now = JsFuture::from(battery_now()).await.ok()?;
    let get = |i: u32| Reflect::get_u32(&now, i).ok()?.as_f64();
    Some((
        get(0)?,
        get(1)? > 0.,
        get(2).filter(|s| s.is_finite()).map(|s| s as u64),
    ))
}
/// The phone's camera app. The shell around the page brings photos that were taken already.
pub const HAS_CAMERA_APP: fn() -> bool = || !in_shell();
/// A photo on the page, in its own points.
#[derive(Clone, PartialEq)]
pub struct Photo {
    pub address: String,
    pub width: f64,
    pub height: f64,
    whole: JsValue,
}
/// None when the user thought better of it, an error when it is no picture.
pub async fn take_photo(camera: bool) -> Result<Option<Photo>, ()> {
    let whole = JsFuture::from(photo_from(camera)).await.map_err(|_| ())?;
    if whole.is_null() {
        return Ok(None);
    }
    let get = |name: &str| Reflect::get(&whole, &name.into()).unwrap_or_default();
    Ok(Some(Photo {
        address: get("address").as_string().unwrap_or_default(),
        width: get("width").as_f64().unwrap_or_default(),
        height: get("height").as_f64().unwrap_or_default(),
        whole: whole.clone(),
    }))
}
/// The products in it as the model tells them (house/detect.rs).
pub async fn find_products(photo: &Photo, tell: impl FnMut(i32) + 'static) -> Result<String, ()> {
    let runtime = dioxus::core::Runtime::current();
    let scope = dioxus::core::current_scope_id();
    let mut tell = tell;
    let told = Closure::new(move |share| runtime.clone().in_scope(scope, || tell(share)));
    let seen = JsFuture::from(products_in(&photo.whole, &told)).await;
    seen.map_err(|_| ())
        .map(|s| s.as_string().unwrap_or_default())
}
