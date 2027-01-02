//! What the window shows, and the work behind it: opening the account and keeping its records in step.
use crate::{
    language::{self, t},
    lock, pictures,
    plan::{
        calendar::moved,
        items::{Item, complete, plan_done},
    },
    platform::{self, sleep, within},
    sharing::{is_household, places},
};
use chrono::NaiveDate;
use dioxus::{core::spawn_forever, prelude::*};
use reminote_client::{
    Client, Doc, Error, Place, Protection, account::Migration, events::Event, me::Me,
};
use serde_json::Value;
use std::{rc::Rc, time::Duration};

#[derive(Clone, PartialEq)]
pub enum Screen {
    Opening,
    /// The first version's records are moving to the server; how much of it is done.
    Moving(u32),
    /// The key of the text that says why.
    Failed(&'static str),
    SignIn,
    Key,
    Home,
}
/// The account and what is drawn from it. Copied around freely: it only holds handles.
#[derive(Clone, Copy)]
pub struct Account {
    client: CopyValue<Rc<Client>>,
    pub screen: Signal<Screen>,
    /// Grows with every change of the records; what reads them draws again.
    revision: Signal<u64>,
    /// Counts openings and closings of the account, so that work begun for an earlier one stops.
    turn: CopyValue<u64>,
    /// The server could not be reached last time.
    pub offline: Signal<bool>,
    /// How many changes the server refused for good, until the user has seen it.
    pub refused: Signal<usize>,
    /// The last change could not be kept on this device.
    pub failed: Signal<bool>,
    /// Said for a few seconds.
    pub note: Signal<Option<String>>,
    /// What the server said about this account last.
    pub me: Signal<Option<Me>>,
    /// Whose notes are on the screen, while they are; a new one goes there.
    pub viewing: Signal<Option<Option<String>>>,
}
impl PartialEq for Account {
    fn eq(&self, other: &Self) -> bool {
        self.client == other.client
    }
}
impl Account {
    pub fn new(client: Rc<Client>) -> Self {
        Self {
            client: CopyValue::new(client),
            screen: Signal::new(Screen::Opening),
            revision: Signal::new(0),
            turn: CopyValue::new(0),
            offline: Signal::new(false),
            refused: Signal::new(0),
            failed: Signal::new(false),
            note: Signal::new(None),
            me: Signal::new(None),
            viewing: Signal::new(None),
        }
    }
    pub fn client(&self) -> Rc<Client> {
        self.client.read().clone()
    }
    /// The client, for drawing its records: that is done again when they change.
    pub fn records(&self) -> Rc<Client> {
        (self.revision)();
        self.client()
    }
    fn show(mut self, screen: Screen) {
        self.screen.set(screen);
    }
    /// Runs for as long as the window is there.
    pub async fn run(mut self) {
        let mut news = self.client().news();
        spawn(async move { self.open().await });
        while news.changed().await.is_ok() {
            self.revision.set(*news.borrow_and_update());
        }
    }
    /// From a sign-in (now or an earlier one) to the records.
    pub async fn open(self) {
        let client = self.client();
        if !client.signed_in() {
            return self.show(Screen::SignIn);
        }
        self.show(Screen::Opening);
        match self.opened(&client).await {
            Ok(Protection::Unlocked) => self.enter(),
            Ok(Protection::KeyRequired) => self.show(Screen::Key),
            Err(Error::SignedOut) => self.show(Screen::SignIn),
            Err(_) => self.show(Screen::Failed(
                "main.hesabiniza_ulasilamadi_baglantinizi_kontrol_edip_say",
            )),
        }
    }
    async fn opened(self, client: &Client) -> Result<Protection, Error> {
        loop {
            match client.migration().await? {
                Migration::Done => return client.open_encryption().await,
                Migration::Running(percent) => self.show(Screen::Moving(percent)),
                Migration::Failed => return Err(Error::Server(500, "migration".into())),
            }
            sleep(Duration::from_secs(2)).await;
        }
    }
    /// The encryption is open: shows the records and keeps them in step until the account is left.
    pub fn enter(mut self) {
        *self.turn.write() += 1;
        self.me.set(None);
        self.show(Screen::Home);
        spawn_forever(self.ask_about_me());
        spawn_forever(async move { self.follow().await });
    }
    async fn follow(self) {
        let client = self.client();
        let turn = *self.turn.read();
        let here = || *self.turn.read() == turn;
        let mut wait = 2;
        while here() {
            if let Ok(mut events) = client.events().await {
                loop {
                    match within(Duration::from_secs(60), events.next()).await {
                        None | Some(Err(_)) => break,
                        Some(Ok(Event::Records)) => self.sync(false).await,
                        Some(Ok(Event::Hello | Event::Spaces)) => {
                            wait = 2;
                            self.sync(true).await;
                        }
                        // A change that did not get through the last time
                        Some(Ok(Event::Alive)) if client.unsent().is_ok_and(|n| n > 0) => {
                            self.sync(false).await
                        }
                        Some(Ok(Event::Alive)) => {}
                    }
                    if !here() {
                        return;
                    }
                }
            } else {
                // Only tells whether the sign-in still counts, and that there is no connection.
                self.sync(true).await;
            }
            sleep(Duration::from_secs(wait)).await;
            wait = (wait * 2).min(60);
        }
    }
    /// Offline the last answer stays; one about an earlier account does not count.
    pub async fn ask_about_me(mut self) {
        let turn = *self.turn.read();
        let client = self.client();
        if let Ok(me) = client.me().await
            && *self.turn.read() == turn
        {
            self.me.set(Some(me));
        }
    }
    /// Sends and fetches what changed.
    pub async fn sync(mut self, spaces: bool) {
        let client = self.client();
        let looked = if spaces {
            let looked = client.refresh_spaces().await;
            // Whoever holds a space's key hands it to those who came without.
            let _ = client.hand_out_keys().await;
            looked
        } else {
            Ok(())
        };
        let sent = client.pull().await;
        self.offline.set(matches!(sent, Err(ref e) if e.passes()));
        match (looked, sent) {
            (Err(Error::SignedOut), _) | (_, Err(Error::SignedOut)) => {
                if client.signed_in() {
                    // The password was changed: this device's records stay for the next sign-in.
                    *self.turn.write() += 1;
                    self.show(Screen::SignIn);
                }
            }
            (_, Ok(lost)) if lost > 0 => *self.refused.write() += lost,
            _ => {}
        }
        // Tried again with the next change when the connection fails.
        let _ = client.share_attachments().await;
    }
    // Changes made here

    fn done(mut self, result: Result<(), Error>) -> bool {
        self.failed.set(result.is_err());
        if result.is_ok() {
            spawn_forever(async move { self.sync(false).await });
        }
        result.is_ok()
    }
    /// False when it could not be kept.
    pub fn save(self, coll: &str, record: Doc, to: &Place) -> bool {
        self.done(self.client().save(coll, record, to).map(drop))
    }
    /// The same, and the record's id.
    pub fn save_as(self, coll: &str, record: Doc, to: &Place) -> Option<String> {
        let saved = self.client().save(coll, record, to);
        let id = saved.as_ref().ok().cloned();
        self.done(saved.map(drop));
        id
    }
    /// Their phones hear of it. Without a connection they see it when they open the app.
    pub fn tell(self, kind: &'static str, space: &str, people: Vec<String>) {
        let space = space.to_owned();
        if !space.is_empty() && !people.is_empty() {
            spawn_forever(async move {
                let _ = self.client().tell(kind, &space, &people).await;
            });
        }
    }
    /// Where a new record goes unless this device was told otherwise: what a household has goes to the first space
    /// that shares it, the rest stays mine.
    pub fn place(self, coll: &str) -> Option<String> {
        if coll == "notes"
            && let Some(here) = self.viewing.peek().clone()
        {
            return here;
        }
        let mut open = self
            .client()
            .spaces()
            .into_iter()
            .filter(|s| s.takes(coll))
            .map(|s| s.id);
        match places().get(coll).and_then(Value::as_str) {
            Some("personal") => None,
            Some(chosen) if open.clone().any(|s| s == chosen) => Some(chosen.into()),
            _ => open.next().filter(|_| is_household(coll)),
        }
    }
    /// Saves a record where it was read.
    pub fn put(self, coll: &str, record: Doc) -> bool {
        let space = record
            .get("_space")
            .and_then(Value::as_str)
            .map(str::to_owned);
        self.put_in(coll, record, space)
    }
    /// Saves a record in a space, or as mine alone. It goes from where it was read.
    pub fn put_in(self, coll: &str, record: Doc, space: Option<String>) -> bool {
        self.save(coll, record, &space.into())
    }
    /// Changes nobody asked for: one that cannot be saved (in a space that is only to be read) stays as it is.
    pub fn move_on(self, notes: Vec<Doc>) {
        let client = self.client();
        let saved = notes.into_iter().filter(|n| {
            let place = n
                .get("_space")
                .and_then(Value::as_str)
                .map_or(Place::Private, |s| Place::Space(s.into()));
            client.save("notes", n.clone(), &place).is_ok()
        });
        if saved.count() > 0 {
            spawn_forever(async move { self.sync(false).await });
        }
    }
    pub fn remove(self, coll: &str, id: &str) {
        self.done(self.client().remove(coll, id));
    }
    pub fn tick(self, coll: &str, record: &Doc, done: bool) {
        if coll != "notes" {
            self.put(coll, plan_done(record.clone(), done));
            return;
        }
        let (record, moved) = complete(record.clone(), done);
        if self.put(coll, record)
            && let Some(at) = moved
        {
            self.say(language::with(
                "tasks.sonraki_tekrar",
                language::plain_day(at.date_naive()),
            ));
        }
    }
    pub fn tick_item(self, item: &Item, done: bool) {
        if let Some(record) = self.client().record(item.coll, &item.id) {
            self.tick(item.coll, &record, done);
        }
    }
    pub fn move_item(self, item: &Item, day: NaiveDate) {
        let (Some(at), Some(mut record)) =
            (moved(item, day), self.client().record(item.coll, &item.id))
        else {
            return;
        };
        record.insert("due_at".into(), at.into());
        if self.put(item.coll, record) {
            self.say(language::with("calendar.tasindi", language::short_day(day)));
        }
    }
    /// Something the server has to do now. Says so when it could not.
    pub fn attempt(self, work: impl Future<Output = Result<(), Error>> + 'static) {
        spawn_forever(async move {
            if work.await.is_err() {
                self.say(t("ui.kaydedilemedi_baglantinizi_kontrol_edin"));
            }
        });
    }
    pub fn say(mut self, text: String) {
        self.note.set(Some(text.clone()));
        spawn_forever(async move {
            sleep(Duration::from_secs(4)).await;
            if self.note.peek().as_ref() == Some(&text) {
                self.note.set(None);
            }
        });
    }
    pub fn sign_out(mut self) {
        *self.turn.write() += 1;
        platform::forget_aimece();
        platform::ring_ahead("[]");
        platform::forget("places");
        lock::forget();
        pictures::forget();
        crate::shelf::forget();
        // Records that cannot be deleted are sealed, but the key lies beside them: that has to be said.
        match self.client().sign_out() {
            Ok(()) => self.show(Screen::SignIn),
            Err(_) => self.show(Screen::Failed("main.bir_seyler_ters_gitti_tekrar_deneyin")),
        }
    }
}
/// What went wrong with a sign-in, in words.
pub fn reason(e: &Error) -> String {
    let Error::SignIn(name) = e else {
        return t(if e.passes() {
            "main.baglanti_yok"
        } else {
            "main.bir_seyler_ters_gitti_tekrar_deneyin"
        });
    };
    t(match name.as_str() {
        "INVALID_EMAIL" | "MISSING_EMAIL" => "main.gecersiz_e_posta_adresi",
        "USER_DISABLED" => "main.bu_hesap_devre_disi_birakilmis",
        "EMAIL_NOT_FOUND"
        | "INVALID_PASSWORD"
        | "MISSING_PASSWORD"
        | "INVALID_LOGIN_CREDENTIALS" => "main.e_posta_veya_sifre_hatali",
        "EMAIL_EXISTS" => "main.bu_e_posta_zaten_kayitli",
        "WEAK_PASSWORD" => "main.sifre_en_az_6_karakter_olmali",
        "TOO_MANY_ATTEMPTS_TRY_LATER" => "main.cok_fazla_deneme_biraz_sonra_tekrar",
        _ => "main.bir_seyler_ters_gitti_tekrar_deneyin",
    })
}
