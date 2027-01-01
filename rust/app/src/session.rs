//! What the window shows, and the work behind it: opening the account and keeping its records in step.
use crate::{
    language::t,
    platform::{sleep, within},
};
use dioxus::{core::spawn_forever, prelude::*};
use reminote_client::{Client, Error, Protection, account::Migration, events::Event};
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
        self.show(Screen::Home);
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
    /// Sends and fetches what changed.
    pub async fn sync(mut self, spaces: bool) {
        let client = self.client();
        let looked = if spaces {
            client.refresh_spaces().await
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
    }
    /// After a change here.
    pub fn send(self) {
        spawn_forever(async move { self.sync(false).await });
    }
    pub fn sign_out(mut self) {
        *self.turn.write() += 1;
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
