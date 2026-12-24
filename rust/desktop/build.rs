// The site's address comes from REMINOTE_SITE, else from VITE_SITE_URL in web/.env.production.
fn main() {
    let env = "../../web/.env.production";
    println!("cargo:rerun-if-env-changed=REMINOTE_SITE");
    println!("cargo:rerun-if-changed={env}");
    let site = std::env::var("REMINOTE_SITE").ok().or_else(|| {
        let text = std::fs::read_to_string(env).ok()?;
        let line = text
            .lines()
            .find_map(|l| l.strip_prefix("VITE_SITE_URL="))?;
        Some(line.trim().trim_end_matches('/').to_owned())
    });
    match site.filter(|s| !s.is_empty()) {
        Some(site) => println!("cargo:rustc-env=REMINOTE_SITE={site}"),
        None if std::env::var("PROFILE").as_deref() == Ok("release") => {
            panic!("Set VITE_SITE_URL in web/.env.production or REMINOTE_SITE")
        }
        None => {}
    }
    // An emulator build of the web app can only sign in to a server on this computer.
    let page = "../../web/dist/index.html";
    println!("cargo:rerun-if-changed={page}");
    let emulator = std::fs::read_to_string(page).is_ok_and(|p| p.contains("reminote-emulator"));
    let local = std::env::var("REMINOTE_SITE").is_ok_and(|s| s.starts_with("http://127.0.0.1"));
    if emulator && !local && std::env::var("PROFILE").as_deref() == Ok("release") {
        panic!("web/dist is an emulator build: run `npx vite build` in web/ first")
    }
    tauri_build::build()
}
