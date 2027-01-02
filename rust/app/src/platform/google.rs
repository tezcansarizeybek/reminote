//! Google lets nobody sign in inside an app's own window, so the system browser does it: our site's
//! desktop-signin.html asks Google and posts the answer to a one-time address on this computer.
use crate::language;
use std::{collections::HashMap, io, net::Ipv4Addr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};

const LIMIT: usize = 32 * 1024;

/// Opens the sign-in page and waits for Google's ID token, or with `scopes` for the leave to read those; None when
/// nothing came in five minutes.
pub async fn token(site: &str, scopes: &str) -> Option<String> {
    let turkish = language::current() == "tr";
    let mut random = [0; 24];
    getrandom::fill(&mut random).ok()?;
    let state: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.ok()?;
    let fields = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("port", &listener.local_addr().ok()?.port().to_string())
        .append_pair("state", &state)
        .append_pair("scopes", scopes)
        .finish();
    webbrowser::open(&format!("{site}/desktop-signin.html#{fields}")).ok()?;
    let mut answer = timeout(Duration::from_secs(300), wait(&listener, &state, turkish))
        .await
        .ok()?;
    answer.remove(if scopes.is_empty() {
        "id_token"
    } else {
        "access_token"
    })
}
async fn wait(listener: &TcpListener, state: &str, turkish: bool) -> HashMap<String, String> {
    loop {
        let Ok((mut stream, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(150)).await;
            continue;
        };
        let fields = timeout(Duration::from_secs(3), form(&mut stream))
            .await
            .ok()
            .flatten();
        let fields = fields.filter(|f| f.get("state").is_some_and(|s| s == state));
        let _ = reply(&mut stream, fields.is_some(), turkish).await;
        if let Some(fields) = fields {
            return fields;
        }
    }
}
/// The form fields of a POST to `/`, or None for anything else.
async fn form(stream: &mut TcpStream) -> Option<HashMap<String, String>> {
    let mut data = vec![];
    let mut wanted = None;
    loop {
        if wanted.is_none()
            && let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let head = String::from_utf8_lossy(&data[..end]).to_ascii_lowercase();
            let length: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))?
                .trim()
                .parse()
                .ok()?;
            if !head.starts_with("post / ") || length > LIMIT {
                return None;
            }
            wanted = Some((end + 4, end + 4 + length));
        }
        if let Some((start, end)) = wanted
            && data.len() >= end
        {
            return Some(
                url::form_urlencoded::parse(&data[start..end])
                    .into_owned()
                    .collect(),
            );
        }
        if data.len() > 2 * LIMIT || stream.read_buf(&mut data).await.ok()? == 0 {
            return None;
        }
    }
}
async fn reply(stream: &mut TcpStream, ok: bool, turkish: bool) -> io::Result<()> {
    let (status, text) = match (ok, turkish) {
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
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all((head + &body).as_bytes()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn send(port: u16, request: String) -> String {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        s.write_all(request.as_bytes()).await.unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out).await;
        out
    }
    #[tokio::test]
    async fn only_the_right_state_is_accepted() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let post = |body: &str| {
            format!(
                "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
        };
        let asked = async {
            assert!(
                send(port, "GET /?state=right HTTP/1.1\r\n\r\n".into())
                    .await
                    .contains("400")
            );
            assert!(
                send(port, post("state=wrong&id_token=x"))
                    .await
                    .contains("400")
            );
            assert!(
                send(
                    port,
                    "POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n".into()
                )
                .await
                .contains("400")
            );
            assert!(
                send(port, post("state=right&id_token=a%2Bb"))
                    .await
                    .contains("200")
            );
        };
        let (fields, ()) = tokio::join!(wait(&listener, "right", true), asked);
        assert_eq!(fields["id_token"], "a+b");
    }
}
