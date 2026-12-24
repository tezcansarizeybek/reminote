// Spawned only by the HTTP contract suite. It never contacts Google or sends a notification.
use reminote_api::{Api, auth::Verifier, push::Sender};
use std::{env, fs, path::PathBuf, sync::Mutex};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let data = PathBuf::from(env::args_os().nth(1).unwrap());
    let key = jsonwebtoken::DecodingKey::from_rsa_pem(&fs::read(data.join("public.pem"))?)?;
    let push = Sender::Fixture(Mutex::new(fs::File::create(data.join("sent.jsonl"))?));
    let router = Api::router(
        &data,
        Verifier::fixture("test-project".into(), key),
        Some(push),
    )?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    println!("http://{}", listener.local_addr()?);
    axum::serve(listener, router).await?;
    Ok(())
}
