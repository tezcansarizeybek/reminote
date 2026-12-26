use anyhow::{Result, ensure};
use reminote_api::{Api, auth::Verifier, push::Sender};
use std::{env, path::PathBuf};
fn main() -> Result<()> {
    // The service may start 64 threads (TasksMax); requests take turns on the database anyway.
    tokio::runtime::Builder::new_multi_thread()
        .max_blocking_threads(16)
        .enable_all()
        .build()?
        .block_on(run())
}
async fn run() -> Result<()> {
    let data = PathBuf::from(env::var("REMINOTE_DATA").unwrap_or("data".into()));
    if env::args().nth(1).as_deref() == Some("backup") {
        let conn = rusqlite::Connection::open_with_flags(
            data.join("reminote.db"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let stamp: String = conn.query_row("SELECT date('now')", [], |r| r.get(0))?;
        let dir = data.join("backup");
        std::fs::create_dir_all(&dir)?;
        conn.backup(
            rusqlite::MAIN_DB,
            dir.join(format!("reminote-{stamp}.db")),
            None,
        )?;
        let mut names: Vec<_> = dir
            .read_dir()?
            .flatten()
            .filter(|f| {
                f.file_name().to_str().is_some_and(|s| {
                    s.len() == 22
                        && s.starts_with("reminote-")
                        && s.ends_with(".db")
                        && s[9..19].bytes().all(|b| b.is_ascii_digit() || b == b'-')
                })
            })
            .map(|f| f.path())
            .collect();
        names.sort();
        for p in names.iter().rev().skip(7) {
            std::fs::remove_file(p)?
        }
        return Ok(());
    }
    let host = env::var("HOST").unwrap_or("127.0.0.1".into());
    let port = env::var("PORT").unwrap_or("8787".into());
    let project = env::var("FIREBASE_PROJECT")?;
    let emulator = env::var("AUTH_EMULATOR").as_deref() == Ok("1");
    ensure!(
        !emulator
            || host == "127.0.0.1"
                && project.starts_with("demo-")
                && env::var_os("FCM_CREDENTIALS").is_none(),
        "emulator requires a loopback demo project without FCM"
    );
    let push = env::var("FCM_CREDENTIALS")
        .ok()
        .filter(|s| !s.is_empty())
        .and_then(|path| {
            // Notifications are optional: the API runs without them.
            Sender::load(path)
                .inspect_err(|e| eprintln!("Push notifications are off: {e}"))
                .ok()
        });
    let listener = tokio::net::TcpListener::bind(format!("{host}:{port}")).await?;
    let app = Api::router(&data, Verifier::new(project, emulator), push)?;
    println!("Reminote Rust API {}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}
