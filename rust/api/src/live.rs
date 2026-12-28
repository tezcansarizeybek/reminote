use super::*;
use axum::response::sse::{Event, KeepAlive, Sse};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use tokio::sync::mpsc::{Sender, channel};
use tokio_stream::wrappers::ReceiverStream;
type Tx = Sender<std::result::Result<Event, std::convert::Infallible>>;
#[derive(Default)]
pub struct Live {
    tickets: HashMap<String, (User, Instant)>,
    clients: Vec<(User, Tx)>,
    buckets: HashMap<String, (Instant, f64)>,
    pushes: HashMap<String, (Instant, usize)>,
    pub imports: HashMap<String, u32>,
    /// Files open for editing: who has them, in which window, and when that window last said so.
    locks: HashMap<String, (User, String, Instant)>,
}
const LOCK_SECONDS: u64 = 60;
impl Live {
    pub fn ticket(&mut self, u: &User) -> String {
        let ticket = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 24]>());
        self.tickets
            .insert(ticket.clone(), (u.clone(), Instant::now()));
        ticket
    }
    pub fn subscribe(&mut self, t: &str) -> Result<Response> {
        let (u, _) = self
            .tickets
            .remove(t)
            .filter(|(_, at)| at.elapsed().as_secs() < 60)
            .ok_or_else(|| bad(401, "invalid ticket"))?;
        self.clients.retain(|(_, tx)| !tx.is_closed());
        if self.clients.iter().filter(|(c, _)| c.uid == u.uid).count() >= 6
            && let Some(i) = self.clients.iter().position(|(c, _)| c.uid == u.uid)
        {
            self.clients.remove(i);
        }
        let (tx, rx) = channel(64);
        tx.try_send(Ok(Event::default()
            .event("hello")
            .retry(Duration::from_secs(5))
            .data("{}")))
            .ok();
        self.clients.push((u, tx));
        Ok((
            [("cache-control", "no-store"), ("x-accel-buffering", "no")],
            Sse::new(ReceiverStream::new(rx))
                .keep_alive(KeepAlive::new().interval(Duration::from_secs(25))),
        )
            .into_response())
    }
    pub fn send(&mut self, uids: &[String], emails: &[String], event: &str) {
        self.clients.retain(|(c, tx)| {
            if uids.contains(&c.uid) || c.email.as_ref().is_some_and(|e| emails.contains(e)) {
                tx.try_send(Ok(Event::default().event(event).data("{}")))
                    .is_ok()
            } else {
                !tx.is_closed()
            }
        })
    }
    pub fn charge(&mut self, uid: &str, cost: f64) -> bool {
        let (at, tokens) = self
            .buckets
            .entry(uid.into())
            .or_insert((Instant::now(), 600.));
        *tokens = (*tokens + at.elapsed().as_secs_f64() * 20.).min(600.);
        *at = Instant::now();
        if *tokens < cost {
            return false;
        }
        *tokens -= cost;
        true
    }
    pub fn notify(&mut self, uid: &str, n: usize) -> Result<()> {
        let entry = self.pushes.entry(uid.into()).or_insert((Instant::now(), 0));
        if entry.0.elapsed().as_secs() >= 60 {
            *entry = (Instant::now(), 0)
        }
        ensure!(entry.1 + n <= 30, bad(429, "slow down"));
        entry.1 += n;
        Ok(())
    }
    /// Takes, renews or gives up a file; tells whether this window has it, or else who does.
    pub fn lock(&mut self, key: String, u: &User, holder: &str, release: bool) -> Value {
        if let Some((by, window, at)) = self.locks.get(&key)
            && at.elapsed().as_secs() < LOCK_SECONDS
            && (by.uid != u.uid || window != holder)
        {
            let by = by.email.as_ref().filter(|_| by.uid != u.uid);
            return json!({"mine":false,"by":by});
        }
        if release {
            self.locks.remove(&key);
        } else {
            self.locks
                .insert(key, (u.clone(), holder.into(), Instant::now()));
        }
        json!({"mine":!release,"by":null})
    }
    pub fn clean(&mut self) {
        self.locks
            .retain(|_, (_, _, at)| at.elapsed().as_secs() < LOCK_SECONDS);
        self.buckets
            .retain(|_, (at, _)| at.elapsed().as_secs() < 120);
        self.pushes.retain(|_, (at, _)| at.elapsed().as_secs() < 60);
        self.tickets
            .retain(|_, (_, at)| at.elapsed().as_secs() < 60);
        self.clients.retain(|(_, tx)| !tx.is_closed());
    }
}
