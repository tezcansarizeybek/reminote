//! Against the real server; tests/live.mts starts it and prepares an account. Without that nothing happens.
use reminote_client::{
    Client, Config, Doc, Error, Place, Protection, SignIn, account::Migration, events::Event,
    store::Sqlite,
};
use serde_json::{Value, json};
use std::{env::var, time::Duration};

fn device() -> Option<Client> {
    with(
        Sqlite::in_memory().unwrap(),
        &var("REMINOTE_TEST_SITE").ok()?,
    )
}
fn with(store: Sqlite, site: &str) -> Option<Client> {
    let config = Config {
        site: site.into(),
        api_key: "demo-key".into(),
        emulator: Some("http://127.0.0.1:9099".into()),
    };
    Some(Client::new(config, Box::new(store)).unwrap())
}
fn web() -> SignIn<'static> {
    let of = |name: &str| &*Box::leak(var(name).unwrap().into_boxed_str());
    SignIn::Password {
        email: of("WEB_EMAIL"),
        password: of("WEB_PASSWORD"),
    }
}
async fn start(c: &Client, how: SignIn<'_>) -> Protection {
    c.sign_in(how).await.unwrap();
    while let Migration::Running(_) = c.migration().await.unwrap() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    c.open_encryption().await.unwrap()
}
fn doc(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}
fn edit(c: &Client, coll: &str, id: &str, fields: Value) {
    let mut d = c.record(coll, id).unwrap();
    d.extend(doc(fields));
    let place = d["_space"]
        .as_str()
        .map_or(Place::Private, |s| Place::Space(s.into()));
    c.save(coll, d, &place).unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn a_new_account_on_two_devices() {
    let Some(a) = device() else { return };
    let email = format!("rust-{}@Example.test", reminote_client::new_id().unwrap());
    let register = || SignIn::Register {
        email: &email,
        password: "secret-1",
    };
    assert_eq!(start(&a, register()).await, Protection::Unlocked);
    a.pull().await.unwrap();
    assert!(a.is_ready() && a.records("notes").is_empty());
    let id = a
        .save(
            "notes",
            doc(json!({"title": "Çöp", "kind": "todo", "content": ""})),
            &Place::Private,
        )
        .unwrap();
    assert_eq!((a.unsent().unwrap(), a.records("notes").len()), (1, 1));
    a.pull().await.unwrap();
    assert_eq!(a.unsent().unwrap(), 0);

    let b = device().unwrap();
    assert_eq!(
        b.sign_in(register()).await,
        Err(Error::SignIn("EMAIL_EXISTS".into()))
    );
    let wrong = b
        .sign_in(SignIn::Password {
            email: &email,
            password: "wrong",
        })
        .await;
    assert!(matches!(wrong, Err(Error::SignIn(_))), "{wrong:?}");
    assert_eq!(
        start(
            &b,
            SignIn::Password {
                email: &email,
                password: "secret-1"
            }
        )
        .await,
        Protection::Unlocked
    );
    assert_eq!(a.recovery_key(), b.recovery_key());
    b.pull().await.unwrap();
    assert_eq!(b.record("notes", &id).unwrap()["title"], "Çöp");

    // Told at once about what another device sends
    let mut events = a.events().await.unwrap();
    assert_eq!(events.next().await, Ok(Event::Hello));

    // Removed there, in the trash here; put back, and out of the trash.
    b.remove("notes", &id).unwrap();
    b.pull().await.unwrap();
    assert_eq!(events.next().await, Ok(Event::Records));
    a.pull().await.unwrap();
    assert!(a.record("notes", &id).is_none());
    let kept = a.record("trash", &format!("notes-{id}")).unwrap();
    assert_eq!(
        (&kept["title"], &kept["document"]["kind"]),
        (&json!("Çöp"), &json!("todo"))
    );
    a.save("notes", doc(kept["document"].clone()), &Place::Private)
        .unwrap();
    a.pull().await.unwrap();
    assert!(a.records("trash").is_empty() && a.record("notes", &id).is_some());

    // The key typed by hand
    assert!(!b.unlock(&"A".repeat(43)).await.unwrap());
    assert!(
        b.unlock(&format!(" {} ", a.recovery_key().unwrap()))
            .await
            .unwrap()
    );
    b.sign_out().unwrap();
    assert!(
        !b.signed_in() && b.records("notes").is_empty() && b.pull().await == Err(Error::SignedOut)
    );
}

#[tokio::test(flavor = "current_thread")]
async fn records_of_the_web_client() {
    let (Some(a), Some(b)) = (device(), device()) else {
        return;
    };
    for c in [&a, &b] {
        assert_eq!(start(c, web()).await, Protection::Unlocked);
        assert_eq!(c.recovery_key(), var("WEB_KEY").ok());
        c.refresh_spaces().await.unwrap();
        c.pull().await.unwrap();
    }
    assert_eq!(
        a.record("notes", "todo1").unwrap()["title"],
        "Su faturasını öde"
    );
    assert_eq!(a.record("plans", "plan1").unwrap()["title"], "Taşınma");
    assert_eq!(a.spaces()[0].name, "Ev");
    edit(&a, "shopping", "milk", json!({"checked": true}));

    // Both change the task before either hears of the other.
    edit(
        &a,
        "notes",
        "todo1",
        json!({"is_done": true, "content": "ilk\nikinci\nüçüncü"}),
    );
    edit(
        &b,
        "notes",
        "todo1",
        json!({"tags": ["ev", "para"], "content": "sıfır\nilk\nikinci"}),
    );
    edit(&b, "notes", "todo1", json!({"color": "red"}));
    a.pull().await.unwrap();
    assert_eq!(b.pull().await.unwrap(), 0);
    a.pull().await.unwrap();
    for c in [&a, &b] {
        let n = c.record("notes", "todo1").unwrap();
        assert_eq!(n["content"], "sıfır\nilk\nikinci\nüçüncü");
        assert_eq!(
            (&n["is_done"], &n["tags"], &n["color"]),
            (&json!(true), &json!(["ev", "para"]), &json!("red"))
        );
        assert_eq!(c.unsent().unwrap(), 0);
    }
    assert_eq!(b.record("shopping", "milk").unwrap()["checked"], true);

    // Into the space and back
    let id = a
        .save("shopping", doc(json!({"name": "Ekmek"})), &Place::Private)
        .unwrap();
    a.save(
        "shopping",
        a.record("shopping", &id).unwrap(),
        &Place::Space("family1".into()),
    )
    .unwrap();
    a.pull().await.unwrap();
    b.pull().await.unwrap();
    assert_eq!(b.record("shopping", &id).unwrap()["_space"], "family1");
    assert_eq!(b.records("shopping").len(), 2);
    b.remove("shopping", &id).unwrap();
    b.pull().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn one_refusal_costs_only_itself() {
    let Some(a) = device() else { return };
    start(&a, web()).await;
    a.pull().await.unwrap();
    let big = a
        .save(
            "captures",
            doc(json!({"text": "x".repeat(1_400_000)})),
            &Place::Private,
        )
        .unwrap();
    let small = a
        .save("captures", doc(json!({"text": "y"})), &Place::Private)
        .unwrap();
    assert_eq!(a.pull().await.unwrap(), 1);
    assert_eq!(a.unsent().unwrap(), 0);
    assert!(a.record("captures", &small).is_some());
    let b = device().unwrap();
    start(&b, web()).await;
    b.pull().await.unwrap();
    assert!(b.record("captures", &small).is_some() && b.record("captures", &big).is_none());
    b.remove("captures", &small).unwrap();
    b.pull().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn without_a_connection() {
    let Ok(site) = var("REMINOTE_TEST_SITE") else {
        return;
    };
    let dir = std::env::temp_dir().join(format!(
        "reminote-client-{}",
        reminote_client::new_id().unwrap()
    ));
    let open = |site: &str| with(Sqlite::open(&dir.join("records.db")).unwrap(), site).unwrap();
    let a = open(&site);
    start(&a, web()).await;
    a.refresh_spaces().await.unwrap();
    a.pull().await.unwrap();
    drop(a);

    // The server is away: everything is here, and a change waits over a restart.
    let a = open("http://127.0.0.1:9");
    assert!(a.signed_in());
    assert_eq!(a.migration().await, Ok(Migration::Done));
    assert_eq!(a.open_encryption().await, Ok(Protection::Unlocked));
    a.refresh_spaces().await.unwrap();
    assert!(
        a.is_ready()
            && a.record("plans", "plan1").is_some()
            && a.record("shopping", "milk").is_some()
    );
    edit(&a, "plans", "plan1", json!({"title": "Taşındık"}));
    assert_eq!(a.pull().await, Err(Error::Offline));
    drop(a);
    let a = open(&site);
    a.open_encryption().await.unwrap();
    assert_eq!(
        (
            a.unsent().unwrap(),
            &a.record("plans", "plan1").unwrap()["title"]
        ),
        (1, &json!("Taşındık"))
    );
    a.pull().await.unwrap();
    assert_eq!(a.unsent().unwrap(), 0);

    // Another account on the same device sees none of it.
    let id_token =
        r#"{"sub": "google-1", "email": "google-1@example.test", "email_verified": true}"#;
    assert_eq!(
        start(&a, SignIn::Google { id_token }).await,
        Protection::Unlocked
    );
    a.pull().await.unwrap();
    assert!(a.records("plans").is_empty());
    let b = device().unwrap();
    assert_eq!(
        start(&b, SignIn::Google { id_token }).await,
        Protection::Unlocked
    );
    assert_eq!(a.recovery_key(), b.recovery_key());
    drop(a);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn a_space_of_three() {
    let (Some(a), Some(b), Some(c)) = (device(), device(), device()) else {
        return;
    };
    let mut mail = vec![];
    for who in [&a, &b, &c] {
        mail.push(format!(
            "three-{}@example.test",
            reminote_client::new_id().unwrap()
        ));
        let email = mail.last().unwrap();
        start(
            who,
            SignIn::Register {
                email,
                password: "secret-1",
            },
        )
        .await;
        who.refresh_spaces().await.unwrap();
        who.pull().await.unwrap();
    }
    let id = a
        .create_space(" Ev ", &["notes", "shopping"])
        .await
        .unwrap();
    assert_eq!(
        (a.listed().0[0].name.as_str(), a.listed().0[0].ready),
        ("Ev", true)
    );
    let home = Place::Space(id.clone());
    // Larger than one piece
    let picture: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
    let own = a
        .upload("a.png", "image/png", &picture, &Place::Private)
        .await
        .unwrap();
    let text = format!("![a](att:{own})");
    let note = a
        .save(
            "notes",
            doc(json!({"title": "Bir", "content": text})),
            &home,
        )
        .unwrap();
    a.pull().await.unwrap();
    a.share_attachments().await.unwrap();

    for who in [(&b, &mail[1]), (&c, &mail[2])] {
        a.invite(&id, who.1, "view").await.unwrap();
        who.0.refresh_spaces().await.unwrap();
        assert_eq!(who.0.listed().1[0].id, id);
        who.0.answer_invitation(&id, true).await.unwrap();
        a.refresh_spaces().await.unwrap();
        a.hand_out_keys().await.unwrap();
        who.0.refresh_spaces().await.unwrap();
        who.0.pull().await.unwrap();
        assert_eq!(who.0.record("notes", &note).unwrap()["title"], "Bir");
        let file = who.0.download(&own, &home).await.unwrap().unwrap();
        assert!(file.bytes == picture && file.meta.name == "a.png");
    }
    edit(&b, "notes", &note, json!({"title": "İki"}));
    b.pull().await.unwrap();
    a.pull().await.unwrap();
    let (versions, more) = a.versions("notes", &note, Some(&id), None).await.unwrap();
    assert!(more.is_none());
    assert!(
        versions.iter().any(|v| v.doc["title"] == "Bir"),
        "{versions:?}"
    );

    // One leaves against their will: the other two go on with a new key, also with what was there before.
    let gone = a.listed().0[0]
        .people()
        .find(|p| p.1 == mail[2])
        .unwrap()
        .0
        .to_owned();
    a.remove_member(&id, &gone).await.unwrap();
    c.refresh_spaces().await.unwrap();
    assert!(c.spaces().is_empty() && c.listed().0.is_empty());
    let late = device().unwrap();
    start(
        &late,
        SignIn::Password {
            email: &mail[1],
            password: "secret-1",
        },
    )
    .await;
    late.refresh_spaces().await.unwrap();
    late.pull().await.unwrap();
    assert_eq!(late.record("notes", &note).unwrap()["title"], "İki");
    assert!(late.download(&own, &home).await.unwrap().is_some());
    edit(&late, "notes", &note, json!({"title": "Üç"}));
    late.pull().await.unwrap();
    a.pull().await.unwrap();
    assert_eq!(a.record("notes", &note).unwrap()["title"], "Üç");

    late.leave_space(&id).await.unwrap();
    assert!(late.spaces().is_empty());
    a.share_modules(&id, &["shopping"]).await.unwrap();
    a.rename_space(&id, "Aile").await.unwrap();
    assert!(a.spaces()[0].name == "Aile" && !a.spaces()[0].takes("notes"));
    a.delete_space(&id).await.unwrap();
    assert!(a.listed().0.is_empty());

    // Files have roles: one who comments reads them and changes nothing.
    let id = a.create_file_space().await.unwrap();
    let files = Place::Space(id.clone());
    let file = a
        .save(
            "docs",
            doc(json!({"path": "a.md", "content": "Bir"})),
            &files,
        )
        .unwrap();
    a.pull().await.unwrap();
    a.invite(&id, &mail[1], "comment").await.unwrap();
    late.refresh_spaces().await.unwrap();
    // Not before the link in their mail was opened
    assert!(late.listed().1.is_empty() && !late.verified_now().await.unwrap());
    late.send_verification().await.unwrap();
    let sent = "http://127.0.0.1:9099/emulator/v1/projects/demo-reminote/oobCodes";
    let sent: Value = reqwest::get(sent).await.unwrap().json().await.unwrap();
    let link = sent["oobCodes"].as_array().unwrap().iter();
    let link = link.rev().find(|c| c["email"] == mail[1].as_str()).unwrap();
    reqwest::get(link["oobLink"].as_str().unwrap())
        .await
        .unwrap();
    assert!(late.verified_now().await.unwrap());
    late.answer_invitation(&id, true).await.unwrap();
    a.refresh_spaces().await.unwrap();
    a.hand_out_keys().await.unwrap();
    late.refresh_spaces().await.unwrap();
    late.pull().await.unwrap();
    assert_eq!(late.record("docs", &file).unwrap()["content"], "Bir");
    assert!(
        late.save("docs", doc(json!({"path": "b.md"})), &files)
            .is_err()
    );
    let said = json!({"on": "docs", "record_id": file, "text": "Güzel"});
    let said = late.save("comments", doc(said), &files).unwrap();
    late.pull().await.unwrap();
    a.pull().await.unwrap();
    assert_eq!(a.record("comments", &said).unwrap()["text"], "Güzel");

    // One window at a time edits what cannot be merged.
    let hold = |holder: &'static str, release| a.hold_file(Some(&id), &file, holder, release);
    assert_eq!(hold("window-1", false).await.unwrap(), (true, None));
    assert!(!hold("window-2", false).await.unwrap().0);
    hold("window-1", true).await.unwrap();
    assert!(hold("window-2", false).await.unwrap().0);
    a.delete_space(&id).await.unwrap();
}
