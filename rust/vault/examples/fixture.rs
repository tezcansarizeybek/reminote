//! Writes tests/from-rust.json, which web/src/vault.test.ts opens: `cargo run -p reminote-vault --example fixture`.
use reminote_vault::*;
use serde_json::json;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (key, space_key, identity) = (
        generate_recovery_key()?,
        generate_recovery_key()?,
        generate_identity()?,
    );
    let (path, email, password, uid) = (
        "users/ü\"1/notes/a\\b",
        "  İrem@Örnek.com ",
        "şifre 🔑",
        "uid-1",
    );
    let record = json!({"title": "Çay, ğüşıöç 🫖", "n": 1.5, "list": [null, true]});
    let cipher = Cipher::from_recovery_key(&key)?;
    let member = Member {
        space: "s1",
        uid,
        version: 3,
    };
    let out = json!({
        "key": key, "path": path, "email": email, "password": password, "uid": uid, "record": record,
        "sealed": cipher.seal(&record, path)?, "verifier": cipher.verifier(path)?,
        "password_wrap": wrap_with_password(&key, email, password, uid)?,
        "identity": identity, "space": "s1", "version": 3, "space_key": space_key,
        "space_wrap": wrap_space_key(&space_key, &identity.public, &member)?,
    });
    let to = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/from-rust.json");
    std::fs::write(to, serde_json::to_string_pretty(&out)? + "\n")?;
    Ok(())
}
