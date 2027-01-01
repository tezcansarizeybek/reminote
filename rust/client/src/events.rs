//! The server tells when something changed elsewhere (server-sent events).
use crate::{Client, Error, Result};
use futures_util::{StreamExt, stream::LocalBoxStream};
use reqwest::Method;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Connected. What changed before that is not told: everything is to be looked at.
    Hello,
    Records,
    Spaces,
    /// Nothing new; the server says this every 25 seconds, so a longer silence is a dead connection.
    Alive,
}
pub struct Events {
    answer: LocalBoxStream<'static, Option<Vec<u8>>>,
    line: Vec<u8>,
    found: VecDeque<Event>,
}
impl Events {
    /// Waits for the next one; an error means the connection is gone.
    pub async fn next(&mut self) -> Result<Event> {
        loop {
            if let Some(event) = self.found.pop_front() {
                return Ok(event);
            }
            let part = self.answer.next().await.flatten().ok_or(Error::Offline)?;
            for byte in part {
                if byte != b'\n' {
                    self.line.push(byte);
                    continue;
                }
                self.found.extend(event(&self.line));
                self.line.clear();
            }
        }
    }
}
fn event(line: &[u8]) -> Option<Event> {
    if line.starts_with(b":") {
        return Some(Event::Alive);
    }
    match line.strip_prefix(b"event:")?.trim_ascii() {
        b"hello" => Some(Event::Hello),
        b"records" => Some(Event::Records),
        b"spaces" => Some(Event::Spaces),
        _ => None,
    }
}
impl Client {
    pub async fn events(&self) -> Result<Events> {
        let (session, run) = self.session()?;
        // A ticket works once: an address ends up in logs, a token must not.
        let ticket = self
            .api
            .call(&session, Method::POST, "/api/events/ticket", None)
            .await?;
        self.still(run)?;
        let answer = self
            .api
            .events(ticket["ticket"].as_str().unwrap_or_default())
            .await?;
        let answer = answer
            .bytes_stream()
            .map(|part| part.ok().map(Vec::from))
            .boxed_local();
        Ok(Events {
            answer,
            line: vec![],
            found: VecDeque::new(),
        })
    }
}
