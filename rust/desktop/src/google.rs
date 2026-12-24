// Google refuses to sign in inside an embedded web view, so the system browser does it: our site's
// desktop-signin.html asks Google and posts the answer to a one-time address on this computer.
use super::{Result, err};
use serde_json::{Map, Value};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};
#[cfg(not(feature = "smoke-test"))]
use tauri::Manager;
use tauri::WebviewWindow;

const LIMIT: usize = 32 * 1024;
static ATTEMPT: AtomicU32 = AtomicU32::new(0);

/// The form fields of a POST to `/`, or None for anything else.
fn form(stream: &mut impl Read) -> Option<Map<String, Value>> {
    let mut data = Vec::new();
    let mut part = [0; 4096];
    let (head, length) = loop {
        let n = stream.read(&mut part).ok().filter(|n| *n > 0)?;
        data.extend_from_slice(&part[..n]);
        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&data[..end]).to_ascii_lowercase();
            if !head.starts_with("post / ") {
                return None;
            }
            let length: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))?
                .trim()
                .parse()
                .ok()?;
            break (end + 4, length);
        }
        if data.len() > LIMIT {
            return None;
        }
    };
    if length > LIMIT {
        return None;
    }
    while data.len() < head + length {
        let n = stream.read(&mut part).ok().filter(|n| *n > 0)?;
        data.extend_from_slice(&part[..n]);
    }
    Some(
        url::form_urlencoded::parse(&data[head..head + length])
            .map(|(k, v)| (k.into_owned(), Value::String(v.into_owned())))
            .collect(),
    )
}

fn reply(stream: &mut TcpStream, ok: bool) {
    let (status, text) = match (ok, super::turkish()) {
        (true, true) => (
            "200 OK",
            "Tamam. Bu sekmeyi kapatıp Reminote’a dönebilirsin.",
        ),
        (true, false) => (
            "200 OK",
            "Done. You can close this tab and return to Reminote.",
        ),
        _ => ("400 Bad Request", "Reminote"),
    };
    let body = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Reminote</title><p style=\"font:18px system-ui;margin:20vh auto;text-align:center\">{text}</p>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn wait(listener: TcpListener, state: &str, attempt: u32) -> Result<Value> {
    listener.set_nonblocking(true).map_err(err)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) && ATTEMPT.load(Ordering::SeqCst) == attempt {
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let answer = form(&mut stream).filter(|f| f.get("state").is_some_and(|s| s == state));
        reply(&mut stream, answer.is_some());
        if let Some(mut fields) = answer {
            fields.remove("state");
            return Ok(Value::Object(fields));
        }
    }
    Err("cancelled".into())
}

/// Opens the sign-in page and waits for its answer. A second call ends the first one.
#[tauri::command]
pub async fn google(window: WebviewWindow, scopes: Vec<String>) -> Result<Value> {
    let attempt = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
    let mut random = [0; 24];
    getrandom::fill(&mut random).map_err(err)?;
    let state: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(err)?;
    let port = listener.local_addr().map_err(err)?.port();
    let mut page = tauri::Url::parse(super::SITE.ok_or("REMINOTE_SITE missing")?)
        .and_then(|u| u.join("/desktop-signin.html"))
        .map_err(err)?;
    let answer = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("port", &port.to_string())
        .append_pair("state", &state)
        .append_pair("scopes", &scopes.join(" "))
        .finish();
    page.set_fragment(Some(&answer));
    #[cfg(feature = "smoke-test")]
    eprintln!("signin {page}");
    #[cfg(not(feature = "smoke-test"))]
    super::external(window.app_handle(), page.as_str())?;
    let result = tauri::async_runtime::spawn_blocking(move || wait(listener, &state, attempt))
        .await
        .map_err(err)??;
    let _ = window.show();
    let _ = window.set_focus();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn send(port: u16, request: &str) -> String {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }
    #[test]
    fn only_the_right_state_is_accepted() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let attempt = ATTEMPT.load(Ordering::SeqCst);
        let waiting = std::thread::spawn(move || wait(listener, "right", attempt));
        let post = |body: &str| {
            format!(
                "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
        };
        assert!(send(port, "GET /?state=right HTTP/1.1\r\n\r\n").contains("400"));
        assert!(send(port, &post("state=wrong&id_token=x")).contains("400"));
        assert!(send(port, &post("state=right&id_token=a%2Bb")).contains("200"));
        let fields = waiting.join().unwrap().unwrap();
        assert_eq!(fields["id_token"], "a+b");
        assert!(fields.get("state").is_none());
    }
}
