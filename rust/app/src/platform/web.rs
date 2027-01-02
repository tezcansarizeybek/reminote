use super::senses_web::{in_shell, plan_in_shell, save_in_shell, sign_in_shell, tell_in_shell};
use dioxus::prelude::*;
pub use gloo_timers::future::sleep;
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use reminote_client::{
    Config,
    store::{Row, Rows, Store},
};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, sync::Arc, time::Duration};
use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Blob, BlobPropertyBag, HtmlAnchorElement, HtmlInputElement, IdbDatabase,
    IdbObjectStoreParameters, IdbOpenDbRequest, IdbRequest, IdbTransactionMode, MessageEvent,
    Notification, NotificationOptions, NotificationPermission, Storage, Url,
};

pub fn has_google() -> bool {
    true
}
const DATABASE: &str = "reminote.app";
const ROWS: &str = "rows";

fn window() -> web_sys::Window {
    web_sys::window().expect("no window")
}
pub fn config() -> Config {
    Config {
        site: window().location().origin().unwrap_or_default(),
        api_key: option_env!("VITE_FIREBASE_API_KEY")
            .unwrap_or("demo-key")
            .into(),
        emulator: option_env!("REMINOTE_AUTH_EMULATOR").map(str::to_owned),
    }
}
fn settings() -> Option<Storage> {
    window().local_storage().ok()?
}
/// Small things this browser remembers.
pub fn kept(name: &str) -> Option<String> {
    settings()?.get_item(&format!("reminote.app.{name}")).ok()?
}
pub fn keep(name: &str, text: &str) {
    if let Some(s) = settings() {
        let _ = s.set_item(&format!("reminote.app.{name}"), text);
    }
}
pub fn forget(name: &str) {
    if let Some(s) = settings() {
        let _ = s.remove_item(&format!("reminote.app.{name}"));
    }
}
/// The website itself, not the phone's shell around it.
pub const ON_SITE: fn() -> bool = || !in_shell();
/// Another page takes the place of this one.
pub fn leave_for(address: &str) {
    let _ = window().location().assign(address);
}
/// "/" goes to the search at the top, unless one is writing.
pub fn search_by_key() {
    let hear = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(|e: web_sys::KeyboardEvent| {
        let Some(page) = window().document() else {
            return;
        };
        let writing = page.active_element().is_some_and(|a| {
            a.matches("input, textarea, [contenteditable]")
                .unwrap_or(false)
        });
        if e.key() != "/" || writing || e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        // Not under a dialog
        if page.query_selector(".sheet-back").ok().flatten().is_some() {
            return;
        }
        let find = page.query_selector(".top-search input, button.top-search");
        let Some(found) = find
            .ok()
            .flatten()
            .and_then(|f| f.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            return;
        };
        e.prevent_default();
        if found.tag_name() == "BUTTON" {
            found.click();
        } else {
            let _ = found.focus();
        }
    });
    let _ = window().add_event_listener_with_callback("keydown", hear.as_ref().unchecked_ref());
    hear.forget();
}
/// Another tab or another app is in front.
pub fn hidden() -> bool {
    window().document().is_some_and(|d| d.hidden())
}
/// Files the user picks, with their names. Endings without a dot; none for any file.
pub async fn pick(endings: &[&str], many: bool) -> Vec<(String, Vec<u8>)> {
    let accept: Vec<String> = endings.iter().map(|e| format!(".{e}")).collect();
    let input = window()
        .document()
        .and_then(|d| d.create_element("input").ok());
    let Some(input) = input.and_then(|i| i.dyn_into::<HtmlInputElement>().ok()) else {
        return vec![];
    };
    input.set_type("file");
    input.set_accept(&accept.join(","));
    input.set_multiple(many);
    let answered = Promise::new(&mut |resolve: Function, _| {
        input.set_onchange(Some(&resolve));
        let _ = input.add_event_listener_with_callback("cancel", &resolve);
        input.click();
    });
    let _ = JsFuture::from(answered).await;
    let mut files = vec![];
    let list = input.files();
    for file in (0..list.as_ref().map_or(0, |l| l.length())).filter_map(|i| list.as_ref()?.get(i)) {
        let bytes = match JsFuture::from(file.array_buffer()).await {
            Ok(b) => Uint8Array::new(&b).to_vec(),
            Err(_) => vec![],
        };
        files.push((file.name(), bytes));
    }
    files
}
/// The address under which this page can show some bytes.
pub fn address(bytes: &[u8], mime: &str) -> Option<String> {
    let options = BlobPropertyBag::new();
    options.set_type(mime);
    let parts = Array::of1(&Uint8Array::from(bytes));
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
    Url::create_object_url_with_blob(&blob).ok()
}
pub fn forget_address(address: &str) {
    let _ = Url::revoke_object_url(address);
}
/// The browser draws it itself.
pub async fn pdf_page(_file: Arc<Vec<u8>>, _n: usize) -> Option<(String, usize)> {
    None
}
/// Downloads it.
pub async fn offer(name: &str, mime: &str, bytes: Vec<u8>) -> Result<bool, String> {
    if in_shell() {
        let saved = save_in_shell(name, mime, &Uint8Array::from(bytes.as_slice()));
        let saved = JsFuture::from(saved).await;
        return saved.map(|s| s.is_truthy()).map_err(|e| format!("{e:?}"));
    }
    let made = || -> Result<(), JsValue> {
        let options = BlobPropertyBag::new();
        options.set_type(mime);
        let parts = Array::of1(&Uint8Array::from(bytes.as_slice()));
        let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
        let url = Url::create_object_url_with_blob(&blob)?;
        let document = window().document().ok_or("no document")?;
        let link: HtmlAnchorElement = document.create_element("a")?.dyn_into()?;
        link.set_href(&url);
        link.set_download(name);
        link.click();
        // The browser has taken it over by then.
        gloo_timers::callback::Timeout::new(30_000, move || drop(Url::revoke_object_url(&url)))
            .forget();
        Ok(())
    };
    made().map(|()| true).map_err(|e| format!("{e:?}"))
}
/// The browser may still refuse; that is not waited for.
pub fn copy(text: &str) -> bool {
    let clipboard = Reflect::get(&window().navigator(), &"clipboard".into()).unwrap_or_default();
    let write = Reflect::get(&clipboard, &"writeText".into())
        .ok()
        .and_then(|w| w.dyn_into::<Function>().ok());
    write.is_some_and(|w| w.call1(&clipboard, &text.into()).is_ok())
}
pub fn may_ask_to_notify() -> bool {
    Reflect::has(&window(), &"Notification".into()).unwrap_or(false)
        && Notification::permission() == NotificationPermission::Default
}
pub async fn ask_to_notify() {
    if let Ok(asked) = Notification::request_permission() {
        let _ = JsFuture::from(asked).await;
    }
}
/// The phone's shell rings these by itself, whether the app is open or not.
pub const RINGS_AHEAD: bool = true;
/// `[{"at": milliseconds, "title", "body"}]`, in place of what was told before.
pub fn ring_ahead(list: &str) {
    if in_shell() {
        plan_in_shell(list);
    }
}
/// Some phones only notify through a service worker: the card in the corner has to do there.
pub fn notify(title: &str, body: &str) {
    if in_shell() {
        return tell_in_shell(title, body);
    }
    if Reflect::has(&window(), &"Notification".into()).unwrap_or(false)
        && Notification::permission() == NotificationPermission::Granted
    {
        let options = NotificationOptions::new();
        options.set_body(body);
        options.set_icon("/icon.png");
        let _ = Notification::new_with_options(title, &options);
    }
}
/// The site's sign-in page asks Google in a window of its own and hands the answer to this one; None when it was
/// closed without one.
/// With `scopes` it is the leave to read those at Google.
pub async fn google_token(scopes: &str) -> Option<String> {
    // Google lets nobody sign in inside a web view: the phone's own browser does it.
    if in_shell() {
        return JsFuture::from(sign_in_shell(scopes))
            .await
            .ok()?
            .as_string();
    }
    let state = reminote_client::new_id().ok()? + &reminote_client::new_id().ok()?;
    let page = format!(
        "/desktop-signin.html#port=opener&state={state}&scopes={}",
        scopes.replace(' ', "%20")
    );
    let popup = window()
        .open_with_url_and_target_and_features(&page, "_blank", "popup,width=480,height=680")
        .ok()??;
    let name_of_token = if scopes.is_empty() {
        "id_token"
    } else {
        "access_token"
    };
    let answer = Rc::new(RefCell::new(None));
    let heard = answer.clone();
    let hear = Closure::<dyn Fn(MessageEvent)>::new(move |e: MessageEvent| {
        let field = |name: &str| Reflect::get(&e.data(), &name.into()).ok()?.as_string();
        if e.origin() == window().location().origin().unwrap_or_default()
            && field("state").as_ref() == Some(&state)
        {
            *heard.borrow_mut() = field(name_of_token);
        }
    });
    let hear = hear.as_ref().unchecked_ref();
    window()
        .add_event_listener_with_callback("message", hear)
        .ok()?;
    let mut closed = false;
    while answer.borrow().is_none() && !closed {
        // Its last words can still be on their way when it is gone.
        closed = popup.closed().unwrap_or(true);
        sleep(Duration::from_millis(300)).await;
    }
    let _ = window().remove_event_listener_with_callback("message", hear);
    answer.take()
}
pub fn launch(app: fn() -> Element) {
    dioxus::launch(app);
}
#[wasm_bindgen(start)]
fn start() {
    crate::run();
}
async fn done(request: &IdbRequest) -> Result<JsValue, JsValue> {
    let promise = Promise::new(&mut |resolve: Function, reject: Function| {
        request.set_onsuccess(Some(&resolve));
        request.set_onerror(Some(&reject));
    });
    JsFuture::from(promise).await?;
    request.result()
}
async fn database() -> Result<IdbDatabase, JsValue> {
    let factory = window().indexed_db()?.ok_or("no indexedDB")?;
    let request: IdbOpenDbRequest = factory.open_with_u32(DATABASE, 1)?;
    let fresh = request.clone();
    let make = Closure::once(move || {
        if let Ok(db) = fresh.result() {
            let _ = db
                .unchecked_into::<IdbDatabase>()
                .create_object_store_with_optional_parameters(
                    ROWS,
                    &IdbObjectStoreParameters::new(),
                );
        }
    });
    request.set_onupgradeneeded(Some(make.as_ref().unchecked_ref()));
    Ok(done(&request).await?.unchecked_into())
}
async fn read(db: &IdbDatabase) -> Result<BTreeMap<String, String>, JsValue> {
    let store = db.transaction_with_str(ROWS)?.object_store(ROWS)?;
    let (keys, values) = (store.get_all_keys()?, store.get_all()?);
    let keys: Array = done(&keys).await?.unchecked_into();
    let values: Array = done(&values).await?.unchecked_into();
    Ok(keys
        .iter()
        .zip(values.iter())
        .filter_map(|(k, v)| Some((k.as_string()?, v.as_string()?)))
        .collect())
}
fn write(db: &IdbDatabase, changes: &[Row]) -> Result<(), JsValue> {
    let store = db
        .transaction_with_str_and_mode(ROWS, IdbTransactionMode::Readwrite)?
        .object_store(ROWS)?;
    for (key, value) in changes {
        match value {
            Some(v) => store.put_with_key(&v.into(), &key.into())?,
            None => store.delete(&key.into())?,
        };
    }
    Ok(())
}
fn empty(db: &IdbDatabase) -> Result<(), JsValue> {
    let store = db
        .transaction_with_str_and_mode(ROWS, IdbTransactionMode::Readwrite)?
        .object_store(ROWS)?;
    store.clear().map(drop)
}
/// True when no other tab has the records open. The browser gives the lock back when this one closes.
async fn alone() -> bool {
    let take = || -> Result<Promise, JsValue> {
        let locks = Reflect::get(&window().navigator(), &"locks".into())?;
        let request: Function = Reflect::get(&locks, &"request".into())?.dyn_into()?;
        let options = Object::new();
        Reflect::set(&options, &"ifAvailable".into(), &true.into())?;
        Ok(Promise::new(&mut |resolve, _| {
            let held = Closure::once_into_js(move |lock: JsValue| {
                let _ = resolve.call1(&JsValue::NULL, &(!lock.is_null()).into());
                // Held until this answers, and it never does.
                if lock.is_null() {
                    JsValue::NULL
                } else {
                    Promise::new(&mut |_, _| {}).into()
                }
            });
            let _ = request.call3(&locks, &DATABASE.into(), &options, &held);
        }))
    };
    match take() {
        Ok(asked) => JsFuture::from(asked).await.is_ok_and(|v| v == true),
        Err(_) => false,
    }
}
/// A second tab works on its own copy: both writing the same outbox would send and drop each other's changes.
pub async fn open_store() -> Result<Box<dyn Store>, String> {
    let owner = alone().await;
    let opened = async {
        let db = database().await?;
        let rows = read(&db).await?;
        Ok::<_, JsValue>((db, rows))
    };
    let (db, mut rows) = opened.await.map_err(|e| format!("{e:?}"))?;
    if !owner {
        rows.retain(|k, _| !k.starts_with('o'));
    }
    Ok(Box::new(Rows::new(rows, move |changes: &[Row]| {
        // Signing out empties everything, whichever tab does it.
        let leaving = changes.iter().any(|(k, v)| k == "s\u{1}uid" && v.is_none());
        let kept = match (leaving, owner) {
            (true, _) => empty(&db),
            (_, true) => write(&db, changes),
            _ => Ok(()),
        };
        if let Err(e) = kept {
            web_sys::console::warn_2(&"Not kept".into(), &e);
        }
    })))
}
