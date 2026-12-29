//! Ajanın kullandığı gerçek tarayıcı penceresi. Kendi profilinde açılır, sahibin asıl tarayıcısına dokunmaz.
//! Sahip pencereyi görür, girişi kendisi yapar ve istediği an devralabilir.
use crate::{
    hands::{Told, look},
    memory::Result,
    providers,
    run::installed_browser,
};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{net::TcpStream, sync::Mutex, time::Instant};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::Message};

/// Sayfadaki görünür yazı ve kullanılabilir öğeler. Öğeler numarayla anılır.
const LOOK: &str = r#"(() => {
  const list = [], seen = new Set();
  const wanted = 'a[href],button,input,textarea,select,summary,[role=button],[role=link],[role=tab],[role=menuitem],[role=menuitemradio],[role=checkbox],[role=radio],[role=switch],[role=option],[role=textbox],[role=combobox],[role=searchbox],[contenteditable=""],[contenteditable=true],[onclick]';
  const shown = el => { const r = el.getBoundingClientRect(), s = getComputedStyle(el);
    return r.width > 1 && r.height > 1 && s.visibility !== 'hidden' && s.display !== 'none' && s.opacity !== '0'; };
  const walk = root => { for (const el of root.querySelectorAll('*')) {
    if (el.shadowRoot) walk(el.shadowRoot);
    if (el.matches(wanted) && !seen.has(el) && el.type !== 'hidden' && shown(el)) { seen.add(el); list.push(el); } } };
  walk(document);
  window.__ofis = list;
  const tidy = (t, n) => (t || '').replace(/\s+/g, ' ').trim().slice(0, n);
  const secret = el => el.type === 'password' || /^cc-|one-time-code/.test(el.autocomplete || '');
  const lines = list.slice(0, 160).map((el, i) => {
    const tag = el.tagName.toLowerCase(), role = el.getAttribute('role');
    const kind = role || (tag === 'a' ? 'link' : tag === 'input' ? (el.type || 'text') + ' field' : tag === 'textarea' ? 'text field' : tag);
    const label = el.getAttribute('aria-label') || (el.labels && el.labels[0] && el.labels[0].innerText) || el.innerText || el.placeholder || el.title || el.alt || el.name || '';
    const r = el.getBoundingClientRect(), out = r.bottom < 0 || r.top > innerHeight;
    let line = `[${i}] ${kind} "${tidy(label, 90)}"`;
    if (el.type === 'checkbox' || el.type === 'radio' || el.ariaChecked) line += (el.checked || el.ariaChecked === 'true') ? ' checked' : ' not checked';
    else if ('value' in el && /^(input|textarea|select)$/.test(tag) && el.value) line += secret(el) ? ' value hidden' : ` value="${tidy(tag === 'select' ? el.selectedOptions[0]?.text : el.value, 80)}"`;
    if (tag === 'select') line += ' options: ' + tidy([...el.options].slice(0, 25).map(o => o.text).join(' | '), 300);
    if (el.disabled) line += ' disabled';
    return line + (out ? ' (outside the view)' : ''); });
  return JSON.stringify({ title: document.title, url: location.href, text: tidy2(document.body ? document.body.innerText : ''), lines, more: Math.max(0, list.length - 160), at: Math.round(scrollY), high: Math.round(document.documentElement.scrollHeight), view: innerHeight });
  function tidy2(t) { return t.replace(/[ \t]+/g, ' ').replace(/\n\s*\n+/g, '\n').trim().slice(0, 12000); }
})()"#;
/// Öğeyi görünür yere kaydırıp ortasını döndürür.
const POINT: &str = r#"(n => { const el = (window.__ofis || [])[n]; if (!el || !el.isConnected) return 'null';
  el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' }); const r = el.getBoundingClientRect();
  return JSON.stringify({ x: r.left + r.width / 2, y: r.top + r.height / 2, secret: el.type === 'password' || /^cc-|one-time-code/.test(el.autocomplete || ''), file: el.type === 'file', disabled: !!el.disabled }); })"#;

type Wire = WebSocketStream<MaybeTlsStream<TcpStream>>;
struct Session {
    wire: Wire,
    next: u64,
    /// Kullanılan sekme ve ona bağlı oturum.
    target: String,
    id: String,
    /// Kendiliğinden kapatılan uyarı pencerelerinin metinleri.
    alerts: Vec<String>,
    _child: tokio::process::Child,
    #[cfg(windows)]
    _job: std::os::windows::io::OwnedHandle,
}
impl Session {
    async fn open(profile: PathBuf, hidden: bool) -> Result<Self> {
        let exe = installed_browser()
            .ok_or("Chrome, Edge or Chromium is not installed on this computer")?;
        std::fs::create_dir_all(&profile)?;
        let door = profile.join("DevToolsActivePort");
        let _ = std::fs::remove_file(&door);
        let mut cmd = providers::command(&exe, &profile);
        crate::run::hide_secrets(&mut cmd);
        cmd.arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", profile.display()))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-sync",
            ])
            .args(["--window-size=1280,900", "about:blank"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if hidden {
            cmd.arg("--headless=new");
        }
        let child = cmd.spawn()?;
        #[cfg(windows)]
        let job = providers::process_job(&child)?;
        let start = Instant::now();
        let address = loop {
            if let Ok(text) = std::fs::read_to_string(&door)
                && let Some((port, path)) = text.trim().split_once('\n')
            {
                break format!("ws://127.0.0.1:{}{}", port.trim(), path.trim());
            }
            if start.elapsed() > Duration::from_secs(25) {
                return Err("The browser did not open".into());
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        };
        let (wire, _) = tokio_tungstenite::connect_async(address).await?;
        let mut session = Self {
            wire,
            next: 0,
            target: String::new(),
            id: String::new(),
            alerts: Vec::new(),
            _child: child,
            #[cfg(windows)]
            _job: job,
        };
        let deny = json!({"behavior":"deny"});
        let _ = session.ask("Browser.setDownloadBehavior", deny).await;
        let first = session.tabs().await?.into_iter().next();
        let first = first.ok_or("The browser has no page")?.0;
        session.enter(&first).await?;
        Ok(session)
    }
    /// Komut gönderir ve yanıtını bekler. Bu sırada açılan uyarı pencereleri kapatılır.
    async fn ask(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next += 1;
        let wanted = self.next;
        let mut message = json!({"id":wanted,"method":method,"params":params});
        if !self.id.is_empty() && !method.starts_with("Target.") && !method.starts_with("Browser.")
        {
            message["sessionId"] = self.id.clone().into();
        }
        self.wire.send(Message::text(message.to_string())).await?;
        let limit = Instant::now() + Duration::from_secs(40);
        loop {
            let next = tokio::time::timeout_at(limit, self.wire.next()).await;
            let next = next.map_err(|_| "The page did not answer in time")?;
            let Message::Text(text) = next.ok_or("The browser window was closed")?? else {
                continue;
            };
            let value: Value = serde_json::from_str(&text)?;
            if value["method"] == "Page.javascriptDialogOpening" {
                let said = value["params"]["message"].as_str().unwrap_or("");
                self.alerts.push(said.chars().take(400).collect());
                self.next += 1;
                let close = json!({"id":self.next,"method":"Page.handleJavaScriptDialog",
                    "params":{"accept":false},"sessionId":value["sessionId"]});
                self.wire.send(Message::text(close.to_string())).await?;
            }
            if value["id"] != wanted {
                continue;
            }
            if let Some(error) = value["error"]["message"].as_str() {
                return Err(error.to_owned().into());
            }
            return Ok(value["result"].clone());
        }
    }
    /// Açık sekmeler: numara, başlık ve adres.
    async fn tabs(&mut self) -> Result<Vec<(String, String, String)>> {
        let all = self.ask("Target.getTargets", json!({})).await?;
        let word = |value: &Value| value.as_str().unwrap_or("").to_owned();
        let list = all["targetInfos"].as_array().into_iter().flatten();
        Ok(list
            .filter(|one| one["type"] == "page")
            .filter(|one| !word(&one["url"]).starts_with("devtools:"))
            .map(|one| {
                (
                    word(&one["targetId"]),
                    word(&one["title"]),
                    word(&one["url"]),
                )
            })
            .collect())
    }
    async fn enter(&mut self, target: &str) -> Result<()> {
        let params = json!({"targetId":target,"flatten":true});
        let joined = self.ask("Target.attachToTarget", params).await?;
        self.id = joined["sessionId"]
            .as_str()
            .ok_or("The tab cannot be used")?
            .into();
        self.target = target.to_owned();
        self.ask("Page.enable", json!({})).await?;
        let _ = self
            .ask("Target.activateTarget", json!({"targetId":target}))
            .await;
        Ok(())
    }
    async fn script(&mut self, code: &str) -> Result<Value> {
        let params =
            json!({"expression":code,"returnByValue":true,"awaitPromise":true,"userGesture":true});
        let done = self.ask("Runtime.evaluate", params).await?;
        if let Some(problem) = done["exceptionDetails"].as_object() {
            let text = problem["exception"]["description"].as_str();
            let text = text.or(problem["text"].as_str()).unwrap_or("error");
            return Err(format!(
                "Script error: {}",
                text.chars().take(500).collect::<String>()
            )
            .into());
        }
        Ok(done["result"]["value"].clone())
    }
    /// Sayfa yüklenip durulana kadar bekler.
    async fn settle(&mut self) {
        let start = Instant::now();
        let (mut calm, mut last) = (0, String::new());
        while start.elapsed() < Duration::from_secs(12) && calm < 3 {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let code =
                "document.readyState+location.href+document.getElementsByTagName('*').length";
            let now = self
                .script(code)
                .await
                .map_or_else(|_| String::new(), |v| v.to_string());
            calm = if now == last && now.starts_with("\"complete") {
                calm + 1
            } else {
                0
            };
            last = now;
        }
    }
    async fn point(&mut self, element: u64) -> Result<Value> {
        let found = self.script(&format!("({POINT})({element})")).await?;
        let spot: Value = serde_json::from_str(found.as_str().unwrap_or("null"))?;
        if !spot.is_object() {
            return Err(format!(
                "There is no element [{element}] any more, look at the page again"
            )
            .into());
        }
        if spot["disabled"] == true {
            return Err(format!("Element [{element}] is disabled").into());
        }
        Ok(spot)
    }
    async fn click(&mut self, x: f64, y: f64) -> Result<()> {
        for (kind, held) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
            let button = if kind == "mouseMoved" { "none" } else { "left" };
            let params =
                json!({"type":kind,"x":x,"y":y,"button":button,"buttons":held,"clickCount":1});
            self.ask("Input.dispatchMouseEvent", params).await?;
        }
        Ok(())
    }
    async fn press(&mut self, name: &str) -> Result<()> {
        let (key, code, text) = match name.trim().to_lowercase().as_str() {
            "enter" | "return" => ("Enter", 13, "\r"),
            "tab" => ("Tab", 9, ""),
            "escape" | "esc" => ("Escape", 27, ""),
            "backspace" => ("Backspace", 8, ""),
            "delete" => ("Delete", 46, ""),
            "space" => (" ", 32, " "),
            "arrowup" | "up" => ("ArrowUp", 38, ""),
            "arrowdown" | "down" => ("ArrowDown", 40, ""),
            "arrowleft" | "left" => ("ArrowLeft", 37, ""),
            "arrowright" | "right" => ("ArrowRight", 39, ""),
            "pageup" => ("PageUp", 33, ""),
            "pagedown" => ("PageDown", 34, ""),
            "home" => ("Home", 36, ""),
            "end" => ("End", 35, ""),
            _ => return Err("Unknown key. Use Enter, Tab, Escape, Backspace, Delete, Space, arrow keys, PageUp, PageDown, Home or End".into()),
        };
        for kind in ["keyDown", "keyUp"] {
            let mut params = json!({"type":kind,"key":key,"code":key,"windowsVirtualKeyCode":code});
            if kind == "keyDown" && !text.is_empty() {
                params["text"] = text.into();
            }
            self.ask("Input.dispatchKeyEvent", params).await?;
        }
        Ok(())
    }
    async fn address(&mut self) -> String {
        let here = self.script("location.href").await;
        here.ok()
            .and_then(|url| url.as_str().map(str::to_owned))
            .unwrap_or_default()
    }
    async fn told(&mut self, picture: bool) -> Result<Told> {
        let page = self.script(LOOK).await?;
        let page: Value = serde_json::from_str(page.as_str().unwrap_or("{}"))?;
        let word = |key: &str| page[key].as_str().unwrap_or("").to_owned();
        let lines: Vec<&str> = page["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut text = format!("Page \"{}\"\n{}\n", word("title"), word("url"));
        for alert in std::mem::take(&mut self.alerts) {
            text.push_str(&format!(
                "The page showed a message box and it was closed: {alert}\n"
            ));
        }
        let (at, high, view) = (&page["at"], &page["high"], &page["view"]);
        text.push_str(&format!(
            "Scrolled to {at} of {high} pixels, window height {view}\n\nElements:\n{}",
            lines.join("\n")
        ));
        if page["more"].as_u64().unwrap_or(0) > 0 {
            text.push_str(&format!("\n[{} more elements]", page["more"]));
        }
        text.push_str(&format!("\n\nText:\n{}", word("text")));
        if !picture {
            return Ok(text.into());
        }
        let shot = self
            .ask("Page.captureScreenshot", json!({"format":"png"}))
            .await?;
        let data = base64::engine::general_purpose::STANDARD
            .decode(shot["data"].as_str().unwrap_or(""))?;
        let mut told = look(&data, "of the page")?;
        told.text = format!("{text}\n\n{}", told.text);
        Ok(told)
    }
}

/// Ajanın istediği tek adım.
#[derive(Clone, Debug, Default)]
pub struct Step {
    pub action: String,
    pub address: String,
    pub element: Option<u64>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub text: String,
    pub enter: bool,
}
/// Uygulama boyunca tek pencere. Kapatılırsa sonraki istekte yenisi açılır.
#[derive(Clone, Default)]
pub struct Browser(Arc<Mutex<Option<Session>>>);
impl Browser {
    pub async fn close(&self) {
        *self.0.lock().await = None;
    }
    /// O an açık sayfanın adresi. Pencere yoksa boştur.
    pub async fn address(&self) -> String {
        match self.0.lock().await.as_mut() {
            Some(session) => session.address().await,
            None => String::new(),
        }
    }
    /// İzin verilmeyen siteden çıkar.
    pub async fn leave(&self) {
        if let Some(session) = self.0.lock().await.as_mut() {
            let _ = session
                .ask("Page.navigate", json!({"url":"about:blank"}))
                .await;
        }
    }
    pub async fn act(&self, profile: PathBuf, step: &Step) -> Result<()> {
        let mut slot = self.0.lock().await;
        // Sahip pencereyi kapattıysa bağlantı ölüdür.
        if let Some(session) = slot.as_mut()
            && session.ask("Target.getTargets", json!({})).await.is_err()
        {
            *slot = None;
        }
        if slot.is_none() {
            if step.action != "open" {
                return Err(
                    "The browser is not open. Start with action open and an address".into(),
                );
            }
            *slot = Some(Session::open(profile, cfg!(test)).await?);
        }
        let session = slot.as_mut().ok_or("The browser is not open")?;
        let before = session.tabs().await?;
        if !before.iter().any(|tab| tab.0 == session.target) {
            let other = before.first().ok_or("The browser has no page")?.0.clone();
            session.enter(&other).await?;
        }
        Self::perform(session, step).await?;
        tokio::time::sleep(Duration::from_millis(120)).await;
        // Tıklama yeni sekme açtıysa oradan sürdürülür.
        let new = session.tabs().await?;
        let new = new
            .into_iter()
            .find(|tab| !before.iter().any(|old| old.0 == tab.0));
        if let Some(tab) = new {
            session.enter(&tab.0).await?;
        }
        session.settle().await;
        Ok(())
    }
    async fn perform(session: &mut Session, step: &Step) -> Result<()> {
        let need = || {
            step.element
                .ok_or("element is missing. Give the number from the list")
        };
        match step.action.as_str() {
            "open" => {
                let done = session
                    .ask("Page.navigate", json!({"url":step.address}))
                    .await?;
                if let Some(error) = done["errorText"].as_str().filter(|e| !e.is_empty()) {
                    return Err(format!("The page could not be opened: {error}").into());
                }
            }
            "look" => {}
            "click" => match (step.element, step.x, step.y) {
                (Some(element), ..) => {
                    let spot = session.point(element).await?;
                    if spot["file"] == true {
                        return Err("Files are chosen by the user in the browser window".into());
                    }
                    let at = |key: &str| spot[key].as_f64().unwrap_or(0.0);
                    session.click(at("x"), at("y")).await?;
                }
                (None, Some(x), Some(y)) => session.click(x, y).await?,
                _ => return Err("Give element, or x and y from the picture".into()),
            },
            "type" => {
                let spot = session.point(need()?).await?;
                if spot["secret"] == true {
                    return Err("Passwords, codes and card details are typed only by the user. Ask them to fill this field in the browser window and to tell you when it is done".into());
                }
                let at = |key: &str| spot[key].as_f64().unwrap_or(0.0);
                session.click(at("x"), at("y")).await?;
                let clear = "(() => { const el = document.activeElement; if (el && el.select) el.select(); else if (el && el.isContentEditable) document.execCommand('selectAll'); })()";
                session.script(clear).await?;
                session
                    .ask("Input.insertText", json!({"text":step.text}))
                    .await?;
                if step.enter {
                    session.press("Enter").await?;
                }
            }
            "press" => session.press(&step.text).await?,
            "select" => {
                let code = format!(
                    "((n, wanted) => {{ const el = (window.__ofis || [])[n]; if (!el || !el.options) return 'none'; const low = wanted.toLowerCase().trim(); const all = [...el.options]; const one = all.find(o => o.text.toLowerCase().trim() === low) || all.find(o => o.text.toLowerCase().includes(low)); if (!one) return 'missing'; el.value = one.value; el.dispatchEvent(new Event('input', {{bubbles: true}})); el.dispatchEvent(new Event('change', {{bubbles: true}})); return 'done'; }})({}, {})",
                    need()?,
                    json!(step.text)
                );
                match session.script(&code).await?.as_str() {
                    Some("done") => {}
                    Some("missing") => return Err("There is no such option".into()),
                    _ => return Err("This element has no options, click it instead".into()),
                }
            }
            "scroll" => {
                let down = !matches!(step.text.trim(), "up" | "yukarı");
                let part = if down { "0.8" } else { "-0.8" };
                session
                    .script(&format!("window.scrollBy(0, innerHeight * {part})"))
                    .await?;
            }
            "back" => {
                session.script("history.back()").await?;
            }
            "tab" => {
                let tabs = session.tabs().await?;
                let at = step.element.unwrap_or(0) as usize;
                let tab = tabs.get(at).ok_or("There is no such tab")?;
                session.enter(&tab.0.clone()).await?;
            }
            _ => return Err("Unknown action".into()),
        }
        Ok(())
    }
    /// Sayfanın son hâli ve açık sekmeler.
    pub async fn told(&self, picture: bool) -> Result<Told> {
        let mut slot = self.0.lock().await;
        let session = slot.as_mut().ok_or("The browser is not open")?;
        let mut told = session.told(picture).await?;
        let tabs = session.tabs().await?;
        if tabs.len() > 1 {
            let list: Vec<String> = tabs
                .iter()
                .enumerate()
                .map(|(at, tab)| {
                    let mark = if tab.0 == session.target {
                        " (current)"
                    } else {
                        ""
                    };
                    format!(
                        "tab {at}: {}{mark}",
                        tab.1.chars().take(80).collect::<String>()
                    )
                })
                .collect();
            told.text = format!("{}\n\n{}", list.join("\n"), told.text);
        }
        Ok(told)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kurulu tarayıcı gerekir.
    #[tokio::test]
    #[ignore = "needs a browser"]
    async fn a_form_is_filled_in_a_real_browser() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let page = folder.path().join("a.html");
        std::fs::write(
            &page,
            r#"<title>Deneme</title><label>Ad <input id=a></label><input type=password aria-label=Parola>
            <select id=s aria-label=Renk><option>Mavi<option>Sarı</select><a href="b.html" target=_blank>Yeni</a>
            <button onclick="alert('selam');document.getElementById('o').textContent=a.value+' '+s.value">Gönder</button><p id=o></p>"#,
        )?;
        std::fs::write(
            folder.path().join("b.html"),
            "<title>İkinci</title>ikinci sayfa",
        )?;
        let address = reqwest::Url::from_file_path(&page).unwrap().to_string();
        let browser = Browser::default();
        let profile = folder.path().join("profil");
        let step = |action: &str, element: Option<u64>, text: &str| Step {
            action: action.into(),
            element,
            text: text.into(),
            ..Step::default()
        };
        let go = async |step: Step| browser.act(profile.clone(), &step).await;
        assert!(go(step("look", None, "")).await.is_err());
        go(Step {
            address,
            ..step("open", None, "")
        })
        .await?;
        let told = browser.told(true).await?;
        println!("{}", told.text);
        assert!(told.text.contains("[0] text field \"Ad\"") && told.pictures.len() == 1);
        go(step("type", Some(0), "Ayşe")).await?;
        assert!(
            go(step("type", Some(1), "x")).await.is_err(),
            "parola yazılmaz"
        );
        go(step("select", Some(2), "sarı")).await?;
        go(step("click", Some(4), "")).await?;
        let told = browser.told(false).await?.text;
        assert!(
            told.contains("Ayşe Sarı") && told.contains("selam"),
            "{told}"
        );
        go(step("click", Some(3), "")).await?;
        let told = browser.told(false).await?.text;
        assert!(
            told.contains("ikinci sayfa") && told.contains("tab 0"),
            "{told}"
        );
        assert!(browser.address().await.ends_with("b.html"));
        browser.close().await;
        Ok(())
    }
}
