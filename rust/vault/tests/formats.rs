use reminote_vault::*;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

#[derive(Deserialize)]
struct Fixture {
    key: String,
    path: String,
    email: String,
    password: String,
    uid: String,
    record: Value,
    sealed: Envelope,
    verifier: Envelope,
    password_wrap: PasswordWrap,
    identity: Identity,
    space: String,
    version: u32,
    space_key: String,
    space_wrap: SpaceWrap,
}
fn read<T: DeserializeOwned>(text: &str) -> T {
    serde_json::from_str(text).unwrap()
}
fn check(f: &Fixture) {
    let cipher = Cipher::from_recovery_key(&f.key).unwrap();
    assert_eq!(cipher.open::<Value>(&f.sealed, &f.path).unwrap(), f.record);
    assert_eq!(
        cipher.open::<Value>(&f.sealed, "elsewhere"),
        Err(Error::Mismatch)
    );
    assert!(cipher.verify(&f.verifier, &f.path) && !cipher.verify(&f.sealed, &f.path));
    let unwrap = |email: &str, password: &str, uid: &str| {
        unwrap_with_password(&f.password_wrap, email, password, uid).unwrap()
    };
    assert_eq!(unwrap(&f.email, &f.password, &f.uid).as_ref(), Some(&f.key));
    assert_eq!(unwrap(&f.email, "wrong", &f.uid), None);
    assert_eq!(unwrap(&f.email, &f.password, "other"), None);
    let member = |version| Member {
        space: &f.space,
        uid: &f.uid,
        version,
    };
    assert_eq!(
        unwrap_space_key(&f.space_wrap, &f.identity, &member(f.version)).as_ref(),
        Some(&f.space_key)
    );
    assert_eq!(
        unwrap_space_key(&f.space_wrap, &f.identity, &member(f.version + 1)),
        None
    );
    assert_eq!(
        unwrap_space_key(
            &f.space_wrap,
            &generate_identity().unwrap(),
            &member(f.version)
        ),
        None
    );
}
#[test]
fn opens_what_the_web_client_wrote() {
    check(&read(include_str!("from-web.json")));
}
#[test]
fn opens_its_own() {
    check(&read(include_str!("from-rust.json")));
}
#[test]
fn refuses_changed_and_broken_records() {
    let cipher = Cipher::from_recovery_key(&generate_recovery_key().unwrap()).unwrap();
    let good = cipher.seal(&1, "p").unwrap();
    let changed = Envelope {
        tag: cipher.seal(&1, "p").unwrap().tag,
        ..good.clone()
    };
    assert_eq!(cipher.open::<Value>(&changed, "p"), Err(Error::Mismatch));
    assert_eq!(
        cipher.open::<Value>(
            &Envelope {
                v: 2,
                ..good.clone()
            },
            "p"
        ),
        Err(Error::Version)
    );
    assert_eq!(
        cipher.open::<Value>(
            &Envelope {
                nonce: "x".into(),
                ..good
            },
            "p"
        ),
        Err(Error::Record)
    );
    assert!(Cipher::from_recovery_key("short").is_err());
    let low = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    assert!(
        wrap_space_key(
            &generate_recovery_key().unwrap(),
            low,
            &Member {
                space: "s",
                uid: "u",
                version: 1
            }
        )
        .is_err()
    );
}
